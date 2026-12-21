//! Native firmware installer: NXP SDP boot ROM → flashloader → NOR write.
//!
//! Everything runs over plain USB HID through `hidapi`, so no Python, WSL,
//! usbipd or WinUSB/libusb driver replacement is needed: the boot ROM
//! (`1fc9:0135`) and the flashloader (`15a2:0073`) both enumerate as HID
//! devices bound to the operating system's own HID driver. The protocol is a
//! port of `firmware/tools/stadiatool` (SDP + flashloader command set).

use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};

use crate::i18n::{t, tf};

/// Installer progress, rendered in the UI language by [`Progress::text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    WaitingForUpdateMode,
    UnlockedController,
    LockedOfficialImage,
    LoadingFlashloader,
    FlashloaderReady,
    Target(&'static str, u32, usize),
    DetectingMcu,
    DetectingFlash,
    WritingBootloader,
    Erasing(u32, u32),
    Writing(u32, u32),
    Restarting,
}

impl Progress {
    pub fn text(&self) -> String {
        match self {
            Self::WaitingForUpdateMode => t("Waiting for the controller in update mode…"),
            Self::UnlockedController => t("Update mode: unlocked controller (FR Blank)."),
            Self::LockedOfficialImage => {
                t("Update mode: locked controller, official image · no unlock needed.")
            }
            Self::LoadingFlashloader => t("Loading the flashloader…"),
            Self::FlashloaderReady => t("Flashloader ready."),
            Self::Target(partition, offset, bytes) => tf(
                "Target {} at {} · {} bytes",
                &[partition, &format!("0x{offset:08x}"), bytes],
            ),
            Self::DetectingMcu => t("Detecting the processor…"),
            Self::DetectingFlash => t("Detecting the flash chip…"),
            Self::WritingBootloader => t("Writing the bootloader region…"),
            Self::Erasing(done, total) => tf("Erased {} of {} bytes", &[done, total]),
            Self::Writing(done, total) => tf("Wrote {} of {} bytes", &[done, total]),
            Self::Restarting => t("Restarting the controller…"),
        }
    }
}

const SDP_ID: (u16, u16) = (0x1FC9, 0x0135);
const FLASHLOADER_ID: (u16, u16) = (0x15A2, 0x0073);
const STOCK_ID: (u16, u16) = (0x18D1, 0x9400);
const BOOTLOADER_ID: (u16, u16) = (0x18D1, 0x946B);

const FLASHLOADER_IMAGE: &[u8] =
    include_bytes!("../../firmware/tools/stadiatool/data/restricted_ivt_flashloader.bin");
const FCB_VENDOR_ID: &[u8] =
    include_bytes!("../../firmware/tools/stadiatool/data/flashloader_fcb_get_vendor_id.bin");
const FCB_W25Q128JW: &[u8] =
    include_bytes!("../../firmware/tools/stadiatool/data/flashloader_fcb_w25q128jw.bin");

/// Where the controller is in the update sequence, as the UI keys it.
pub fn probe_mode() -> &'static str {
    let _guard = crate::HID_ENUM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Ok(api) = HidApi::new() else {
        return "none";
    };
    let has = |id: (u16, u16)| {
        api.device_list()
            .any(|d| d.vendor_id() == id.0 && d.product_id() == id.1)
    };
    if has(FLASHLOADER_ID) {
        return "flashloader";
    }
    if let Some(sdp) = api
        .device_list()
        .find(|d| d.vendor_id() == SDP_ID.0 && d.product_id() == SDP_ID.1)
    {
        return if sdp_unlocked(sdp.product_string()) {
            "sdp_unlocked"
        } else {
            "sdp_locked"
        };
    }
    if has(STOCK_ID) {
        return "stock";
    }
    if has(BOOTLOADER_ID) {
        return "bootloader";
    }
    "none"
}

/// Only the FR (FIELD_RETURN) product string confirms a permanent unlock.
fn sdp_unlocked(product: Option<&str>) -> bool {
    let text = product.unwrap_or_default().to_ascii_lowercase();
    text.contains("fr blank") || text.contains("field return")
}

/// A byte pipe carrying whole HID reports (report id first).
pub trait Transport {
    fn write(&mut self, report: &[u8]) -> Result<(), String>;
    /// One report, or `None` on timeout.
    fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String>;
}

struct HidTransport {
    dev: HidDevice,
}

impl Transport for HidTransport {
    fn write(&mut self, report: &[u8]) -> Result<(), String> {
        let mut last = String::new();
        for attempt in 0..3 {
            match self.dev.write(report) {
                Ok(_) => return Ok(()),
                Err(err) => {
                    last = err.to_string();
                    if attempt < 2 {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        }
        Err(format!("HID write failed: {last}"))
    }

    fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        let attempts = if timeout >= Duration::from_secs(1) { 3 } else { 1 };
        let mut buffer = vec![0u8; 4096];
        for attempt in 0..attempts {
            match self
                .dev
                .read_timeout(&mut buffer, timeout.as_millis().max(1) as i32)
            {
                Ok(0) => return Ok(None),
                Ok(n) => return Ok(Some(buffer[..n].to_vec())),
                // Windows can surface a transient transfer failure as an
                // error; a real disconnect fails every attempt.
                Err(err) => {
                    if attempt + 1 == attempts {
                        return Err(format!("HID read failed: {err}"));
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        }
        Ok(None)
    }
}

fn open_hid(id: (u16, u16), wait: Duration) -> Result<HidTransport, String> {
    let deadline = Instant::now() + wait;
    let mut open_deadline: Option<Instant> = None;
    loop {
        let attempt = {
            let _guard = crate::HID_ENUM_LOCK
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let api = HidApi::new().map_err(|e| format!("hidapi: {e}"))?;
            let mut entries: Vec<_> = api
                .device_list()
                .filter(|d| d.vendor_id() == id.0 && d.product_id() == id.1)
                .collect();
            entries.sort_by_key(|d| d.usage_page() != 0xFF00);
            match entries.first() {
                None => None,
                Some(entry) => Some(api.open_path(entry.path())),
            }
        };
        match attempt {
            None => {
                if Instant::now() >= deadline {
                    return Err(format!("device {:04x}:{:04x} not found", id.0, id.1));
                }
            }
            Some(Ok(dev)) => return Ok(HidTransport { dev }),
            Some(Err(err)) => {
                // Right after a USB re-enumeration the OS can briefly reject
                // a path that enumeration already lists.
                let limit = *open_deadline.get_or_insert(Instant::now() + Duration::from_secs(5));
                if Instant::now() >= limit {
                    return Err(format!(
                        "could not open {:04x}:{:04x} after re-enumeration: {err}",
                        id.0, id.1
                    ));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn device_present(id: (u16, u16)) -> bool {
    let _guard = crate::HID_ENUM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    HidApi::new()
        .map(|api| {
            api.device_list()
                .any(|d| d.vendor_id() == id.0 && d.product_id() == id.1)
        })
        .unwrap_or(false)
}

fn sdp_product() -> Option<String> {
    let _guard = crate::HID_ENUM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let api = HidApi::new().ok()?;
    let product = api
        .device_list()
        .find(|d| d.vendor_id() == SDP_ID.0 && d.product_id() == SDP_ID.1)
        .map(|d| d.product_string().unwrap_or_default().to_owned());
    product
}

// ---- SDP (boot ROM) -------------------------------------------------------

fn sdp_command(
    transport: &mut dyn Transport,
    kind: u16,
    address: u32,
    count: u32,
) -> Result<(), String> {
    let mut report = Vec::with_capacity(17);
    report.push(1);
    report.extend_from_slice(&kind.to_be_bytes());
    report.extend_from_slice(&address.to_be_bytes());
    report.push(0);
    report.extend_from_slice(&count.to_be_bytes());
    report.extend_from_slice(&count.to_be_bytes());
    report.push(0);
    transport.write(&report)
}

/// Upload the flashloader into OCRAM and jump to it.
fn load_flashloader(transport: &mut dyn Transport, image: &[u8]) -> Result<(), String> {
    sdp_command(transport, 0x0404, 0x2000_0000, image.len() as u32)?;
    for chunk in image.chunks(1024) {
        let mut report = vec![0u8; 1025];
        report[0] = 2;
        report[1..1 + chunk.len()].copy_from_slice(chunk);
        transport.write(&report)?;
    }
    let result = loop {
        let report = transport
            .read(Duration::from_secs(1))?
            .ok_or("SDP write_file: no response")?;
        match report.first() {
            Some(3) => continue,
            Some(4) if report.len() >= 5 => {
                break u32::from_be_bytes(report[1..5].try_into().unwrap())
            }
            other => return Err(format!("SDP unexpected report id {other:?}")),
        }
    };
    if result != 0x8888_8888 {
        return Err(format!("SDP write failed with result 0x{result:08x}"));
    }
    sdp_command(transport, 0x0B0B, 0x2000_0400, 0)
}

// ---- Flashloader ----------------------------------------------------------

pub struct Flashloader<'a> {
    transport: &'a mut dyn Transport,
}

impl<'a> Flashloader<'a> {
    pub fn new(transport: &'a mut dyn Transport) -> Self {
        Self { transport }
    }

    fn send_frame(&mut self, report_id: u8, data: &[u8]) -> Result<(), String> {
        let mut report = Vec::with_capacity(4 + data.len());
        report.push(report_id);
        report.push(0);
        report.extend_from_slice(&(data.len() as u16).to_le_bytes());
        report.extend_from_slice(data);
        self.transport.write(&report)
    }

    fn receive_frame(&mut self) -> Result<(u8, Vec<u8>), String> {
        let report = self
            .transport
            .read(Duration::from_secs(15))?
            .ok_or("flashloader: timed out waiting for a report")?;
        if report.len() < 4 {
            return Err("flashloader: short report".into());
        }
        let size = u16::from_le_bytes([report[2], report[3]]) as usize;
        let end = (4 + size).min(report.len());
        Ok((report[0], report[4..end].to_vec()))
    }

    /// Returns whether another response frame follows.
    fn handle_response(response: &[u8]) -> Result<bool, String> {
        if response.len() < 4 {
            return Err("flashloader: short response".into());
        }
        let (tag, flags, count) = (response[0], response[1], response[3] as usize);
        let parameters: Vec<u32> = (0..count)
            .filter_map(|i| {
                response
                    .get(4 + i * 4..8 + i * 4)
                    .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            })
            .collect();
        let status = parameters.first().copied().unwrap_or(0);
        if tag == 0xA0 && status != 0 {
            return Err(format!(
                "Command 0x{:02x} failed with status 0x{status:x}",
                parameters.get(1).copied().unwrap_or(0)
            ));
        }
        if tag == 0xA3 && status != 0 {
            return Err(format!("ReadMemory failed with status 0x{status:x}"));
        }
        Ok(flags & 1 != 0)
    }

    fn receive_response(&mut self) -> Result<Vec<u8>, String> {
        let mut data = Vec::new();
        loop {
            let (id, payload) = self.receive_frame()?;
            match id {
                3 => {
                    if !Self::handle_response(&payload)? {
                        return Ok(data);
                    }
                }
                4 => data.extend_from_slice(&payload),
                other => return Err(format!("flashloader: unexpected report id {other:#x}")),
            }
        }
    }

    fn send_command(&mut self, tag: u8, flags: u8, parameters: &[u32]) -> Result<(), String> {
        let mut command = vec![tag, flags, 0, parameters.len() as u8];
        for parameter in parameters {
            command.extend_from_slice(&parameter.to_le_bytes());
        }
        self.send_frame(1, &command)
    }

    fn erase_region(
        &mut self,
        mut address: u32,
        size: u32,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), String> {
        let (mut remaining, mut done) = (size, 0u32);
        while remaining > 0 {
            let step = remaining.min(0x4000);
            self.send_command(0x02, 0, &[address, step, 0])?;
            self.receive_response()?;
            address += step;
            remaining -= step;
            done += step;
            if done == step || done >= size || done % (256 * 1024) == 0 {
                progress(Progress::Erasing(done, size));
            }
        }
        Ok(())
    }

    fn read_memory(&mut self, address: u32, size: u32) -> Result<Vec<u8>, String> {
        self.send_command(0x03, 0, &[address, size, 0])?;
        self.receive_response()
    }

    fn write_memory(
        &mut self,
        address: u32,
        data: &[u8],
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), String> {
        self.send_command(0x04, 1, &[address, data.len() as u32, 0])?;
        self.receive_response()?;
        let mut sent = 0usize;
        for chunk in data.chunks(512) {
            self.send_frame(2, chunk)?;
            sent += chunk.len();
            if sent % (64 * 1024) < 512 || sent >= data.len() {
                if data.len() > 4096 {
                    progress(Progress::Writing(sent as u32, data.len() as u32));
                }
            }
        }
        self.receive_response()?;
        Ok(())
    }

    fn fill_memory(&mut self, address: u32, size: u32, pattern: u32) -> Result<(), String> {
        self.send_command(0x05, 0, &[address, size, pattern])?;
        self.receive_response()?;
        Ok(())
    }

    fn reset(&mut self) -> Result<(), String> {
        self.send_command(0x0B, 0, &[])?;
        self.receive_response()?;
        Ok(())
    }

    fn configure_memory(&mut self, kind: u32, address: u32) -> Result<(), String> {
        self.send_command(0x11, 0, &[kind, address])?;
        self.receive_response()?;
        Ok(())
    }

    fn read32(&mut self, address: u32) -> Result<u32, String> {
        let data = self.read_memory(address, 4)?;
        let bytes: [u8; 4] = data
            .get(..4)
            .and_then(|b| b.try_into().ok())
            .ok_or("flashloader: short memory read")?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn set32(&mut self, address: u32, value: u32) -> Result<(), String> {
        self.fill_memory(address, 4, value)
    }

    /// Erase and write an application image, then reset the controller.
    pub fn flash(
        &mut self,
        image: &[u8],
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), String> {
        if image.len() < 0x500 {
            return Err("firmware image is too short".into());
        }
        let word = |offset: usize| u32::from_le_bytes(image[offset..offset + 4].try_into().unwrap());
        let bootable = u32::from_be_bytes(image[0..4].try_into().unwrap()) == 0xD100_2041;
        let info = 0x400 + if bootable { 0x1000 } else { 0 };
        if image.len() < info + 0x100 {
            return Err("firmware image is too short".into());
        }
        if word(info) != 0x7473_15A2 || word(info + 0xFC) != 0x4786_CD88 || word(info + 8) != 0x100
        {
            return Err("invalid build info block".into());
        }
        let reset_handler = word(4 + if bootable { 0x1000 } else { 0 });
        let (partition, offset, slot) = if (0x6004_0000..=0x6080_0000).contains(&reset_handler) {
            ("Application A", 0x6004_0000u32, 1u32)
        } else if (0x6084_0000..=0x6100_0000).contains(&reset_handler) {
            ("Application B", 0x6084_0000, 2)
        } else {
            return Err(format!(
                "cannot determine partition for reset handler {reset_handler:#x}"
            ));
        };
        progress(Progress::Target(partition, offset, image.len()));

        progress(Progress::DetectingMcu);
        let mcu = self.read32(0x400D_8260)?;
        if mcu != 0x6C_0000 && mcu != 0x6C_0001 {
            return Err(format!("unknown MCU type {mcu:#x}"));
        }

        progress(Progress::DetectingFlash);
        self.write_memory(0x2000, FCB_VENDOR_ID, &mut |_| {})?;
        self.configure_memory(9, 0x2000)?;
        let value = self.read32(0x402A_8080)?;
        self.set32(0x402A_8080, 0x8000_0000 | value)?;
        let value = self.read32(0x402A_8014)?;
        self.set32(0x402A_8014, 0x1E | value)?;
        self.set32(0x402A_80A0, 0)?;
        self.set32(0x402A_80B8, 1)?;
        self.set32(0x402A_80BC, 1)?;
        self.set32(0x402A_80A4, 2)?;
        self.set32(0x402A_80B0, 1)?;
        let flash_type = self.read32(0x402A_8100)?;
        match flash_type {
            0x17C8 => self.set32(0x2000, 0xC000_0206)?,
            0x17EF => self.write_memory(0x2000, FCB_W25Q128JW, &mut |_| {})?,
            other => return Err(format!("unknown flash type {other:#x}")),
        }
        self.configure_memory(9, 0x2000)?;

        self.set32(0x400F_8030, 0)?;
        self.set32(0x400F_8034, 0)?;
        self.set32(0x400F_8038, 0)?;

        if bootable {
            progress(Progress::WritingBootloader);
            self.erase_region(0x6000_1000, 0x1000, progress)?;
            self.write_memory(0x6000_1000, &image[..0x1000], progress)?;
        }

        self.erase_region(offset, image.len() as u32, progress)?;
        self.write_memory(offset, image, progress)?;
        self.set32(0x400F_8038, slot)?;
        progress(Progress::Restarting);
        self.reset()
    }
}

/// Run the whole sequence for a validated application image.
///
/// `official` marks a known Google-signed stock image, the only kind a locked
/// (SP/SE Blank) controller accepts without the one-time FIELD_RETURN unlock.
pub fn install(
    image: &[u8],
    official: bool,
    wait: Duration,
    progress: &mut dyn FnMut(Progress),
) -> Result<(), String> {
    if !device_present(FLASHLOADER_ID) {
        progress(Progress::WaitingForUpdateMode);
        let deadline = Instant::now() + wait;
        loop {
            if device_present(FLASHLOADER_ID) || device_present(SDP_ID) {
                break;
            }
            if Instant::now() >= deadline {
                return Err(t(
                    "The controller did not enter update mode. Keep it connected over USB and retry.",
                ));
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    if !device_present(FLASHLOADER_ID) {
        let unlocked = sdp_unlocked(sdp_product().as_deref());
        if !unlocked && !official {
            return Err(t("Controller is locked (SP/SE Blank). Unsigned or custom firmware needs the one-time, permanent FIELD_RETURN eFuse unlock first."));
        }
        progress(if unlocked {
            Progress::UnlockedController
        } else {
            Progress::LockedOfficialImage
        });
        progress(Progress::LoadingFlashloader);
        let mut sdp = open_hid(SDP_ID, Duration::from_secs(5))?;
        load_flashloader(&mut sdp, FLASHLOADER_IMAGE)?;
        drop(sdp);
        let deadline = Instant::now() + wait.max(Duration::from_secs(30));
        while !device_present(FLASHLOADER_ID) {
            if Instant::now() >= deadline {
                return Err(t("The flashloader did not appear after loading it."));
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        std::thread::sleep(Duration::from_millis(600));
    }
    progress(Progress::FlashloaderReady);
    let mut transport = open_hid(FLASHLOADER_ID, Duration::from_secs(30))?;
    Flashloader::new(&mut transport).flash(image, progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// A flashloader stand-in that acknowledges every command and records
    /// memory writes.
    #[derive(Default)]
    struct Fake {
        queue: VecDeque<Vec<u8>>,
        writes: Vec<(u32, Vec<u8>)>,
        pending: Option<(u32, usize, Vec<u8>)>,
        resets: u32,
        flash_id: u32,
    }

    fn response(tag: u8, flags: u8, parameters: &[u32]) -> Vec<u8> {
        let mut payload = vec![tag, flags, 0, parameters.len() as u8];
        for p in parameters {
            payload.extend_from_slice(&p.to_le_bytes());
        }
        let mut report = vec![3, 0];
        report.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        report.extend(payload);
        report
    }

    impl Transport for Fake {
        fn write(&mut self, report: &[u8]) -> Result<(), String> {
            let size = u16::from_le_bytes([report[2], report[3]]) as usize;
            let body = &report[4..4 + size];
            if report[0] == 2 {
                let pending = self.pending.as_mut().expect("data without write command");
                pending.2.extend_from_slice(body);
                if pending.2.len() >= pending.1 {
                    let (address, _, data) = self.pending.take().unwrap();
                    self.writes.push((address, data));
                    self.queue.push_back(response(0xA0, 0, &[0, 0x04]));
                }
                return Ok(());
            }
            let tag = body[0];
            let parameter = |i: usize| u32::from_le_bytes(body[4 + i * 4..8 + i * 4].try_into().unwrap());
            match tag {
                0x03 => {
                    let value = match parameter(0) {
                        0x400D_8260 => 0x6C_0001,
                        0x402A_8100 => self.flash_id,
                        _ => 0,
                    };
                    self.queue.push_back(response(0xA3, 1, &[0, 4]));
                    let mut data = vec![4, 0, 4, 0];
                    data.extend_from_slice(&value.to_le_bytes());
                    self.queue.push_back(data);
                    self.queue.push_back(response(0xA0, 0, &[0, 0x03]));
                }
                0x04 => {
                    self.pending = Some((parameter(0), parameter(1) as usize, Vec::new()));
                    self.queue.push_back(response(0xA0, 0, &[0, 0x04]));
                }
                0x0B => {
                    self.resets += 1;
                    self.queue.push_back(response(0xA0, 0, &[0, 0x0B]));
                }
                other => self.queue.push_back(response(0xA0, 0, &[0, other as u32])),
            }
            Ok(())
        }

        fn read(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(self.queue.pop_front())
        }
    }

    fn sample_image() -> Vec<u8> {
        let mut image = vec![0u8; 0x2000];
        image[4..8].copy_from_slice(&0x6004_0501u32.to_le_bytes());
        image[0x400..0x404].copy_from_slice(&0x7473_15A2u32.to_le_bytes());
        image[0x408..0x40C].copy_from_slice(&0x100u32.to_le_bytes());
        image[0x4FC..0x500].copy_from_slice(&0x4786_CD88u32.to_le_bytes());
        image
    }

    #[test]
    fn flashes_an_application_image_through_the_flashloader_protocol() {
        for flash_id in [0x17EF, 0x17C8] {
            let mut fake = Fake {
                flash_id,
                ..Default::default()
            };
            let image = sample_image();
            let mut steps = Vec::new();
            Flashloader::new(&mut fake)
                .flash(&image, &mut |step| steps.push(step))
                .unwrap();
            let written = fake
                .writes
                .iter()
                .find(|(address, _)| *address == 0x6004_0000)
                .expect("application image written");
            assert_eq!(written.1, image);
            assert_eq!(fake.resets, 1);
            assert!(steps.contains(&Progress::Target("Application A", 0x6004_0000, image.len())));
            assert!(steps.contains(&Progress::Restarting));
        }
    }

    #[test]
    fn rejects_unknown_flash_and_bad_images() {
        let mut fake = Fake {
            flash_id: 0x1234,
            ..Default::default()
        };
        assert!(Flashloader::new(&mut fake)
            .flash(&sample_image(), &mut |_| {})
            .unwrap_err()
            .contains("unknown flash type"));
        let mut bad = sample_image();
        bad[0x400] ^= 1;
        assert!(Flashloader::new(&mut Fake::default())
            .flash(&bad, &mut |_| {})
            .is_err());
    }

    #[test]
    fn sdp_load_sends_the_flashloader_then_jumps() {
        struct Sdp {
            writes: Vec<Vec<u8>>,
            replies: VecDeque<Vec<u8>>,
        }
        impl Transport for Sdp {
            fn write(&mut self, report: &[u8]) -> Result<(), String> {
                self.writes.push(report.to_vec());
                Ok(())
            }
            fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
                Ok(self.replies.pop_front())
            }
        }
        let mut sdp = Sdp {
            writes: Vec::new(),
            replies: VecDeque::from([
                vec![3, 0x56, 0x78, 0x78, 0x56],
                vec![4, 0x88, 0x88, 0x88, 0x88],
            ]),
        };
        load_flashloader(&mut sdp, &[7u8; 2500]).unwrap();
        assert_eq!(sdp.writes.len(), 1 + 3 + 1);
        assert_eq!(&sdp.writes[0][1..3], &[0x04, 0x04]);
        assert_eq!(sdp.writes[1].len(), 1025);
        assert_eq!(&sdp.writes[4][1..3], &[0x0B, 0x0B]);
        assert!(!FLASHLOADER_IMAGE.is_empty());
    }

    #[test]
    fn only_fr_blank_counts_as_unlocked() {
        assert!(sdp_unlocked(Some("SE Blank RT Family")) == false);
        assert!(sdp_unlocked(Some("FR Blank RT Family")));
        assert!(!sdp_unlocked(None));
    }
}

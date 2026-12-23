//! Shared NXP SDP boot ROM (`1fc9:0135`) -> flashloader (`15a2:0073`) ->
//! NOR write protocol and application image validator. Dependency-free so
//! both desktop and Android share the exact same logic.

use std::time::Duration;

use crate::i18n::{t, tf};
use crate::protocol::BuildStamp;

pub const FLASHLOADER_IMAGE: &[u8] =
    include_bytes!("../../../firmware/tools/stadiatool/data/restricted_ivt_flashloader.bin");
pub const FCB_VENDOR_ID: &[u8] =
    include_bytes!("../../../firmware/tools/stadiatool/data/flashloader_fcb_get_vendor_id.bin");
pub const FCB_W25Q128JW: &[u8] =
    include_bytes!("../../../firmware/tools/stadiatool/data/flashloader_fcb_w25q128jw.bin");

pub const IMAGE_SIZE: usize = 1_050_984;

/// Known Google-signed stock images (hashes from StadiaToolBox's firmware list).
pub const OFFICIAL_IMAGE_SHA256: [&str; 3] = [
    "466ddd2dbcd8d1a66e2826f25849a6e5e45d9bb7e696e3fe0d500af56a5507a3", // PVT Bruce
    "e0bbada02813b3bae8657261502bf36c6f93d1f46da3005b2bfae27a794bcaf0", // DVT stage
    "2ba45219a35403c43a1a65130b278823b04f05635efe1c4a5a6989a0c78b7245", // DVT dev
];

/// Standard FIPS 180-4 SHA-256 without external dependencies.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() + 8) % 64 != 0 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.chunks_exact(64) {
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    sha256(data).iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone)]
pub struct ValidatedImage {
    pub filename: String,
    pub size: usize,
    pub sha256: String,
    pub partition: &'static str,
    pub offset: u32,
    pub slot: u8,
    pub official: bool,
    pub build: Option<BuildStamp>,
}

impl ValidatedImage {
    pub fn report(&self) -> String {
        let label = if self.official {
            t("Official Google-signed stock image")
        } else {
            t("Custom firmware image")
        };
        let mut report = tf(
            "{}\n{} bytes\n{} ({})\nSHA-256: {}",
            &[
                &label,
                &self.size,
                &self.partition,
                &format!("0x{:08x}", self.offset),
                &self.sha256,
            ],
        );
        if let Some(build) = &self.build {
            report.push('\n');
            report.push_str(&tf(
                "Build {} · {} · {}",
                &[&build.version, &build.commit, &build.built],
            ));
        }
        report
    }
}

pub fn validate_image(bytes: &[u8], filename: String) -> Result<ValidatedImage, String> {
    if bytes.len() != IMAGE_SIZE {
        return Err(tf("Expected a {}-byte image", &[&IMAGE_SIZE]));
    }
    let bootable = u32::from_be_bytes(bytes[0..4].try_into().unwrap()) == 0xD100_2041;
    if bootable {
        return Err(t(
            "Bootloader images are not supported; choose an application image",
        ));
    }
    let build_info = &bytes[0x400..0x500];
    let header = u32::from_le_bytes(build_info[0..4].try_into().unwrap());
    let footer = u32::from_le_bytes(build_info[0xFC..0x100].try_into().unwrap());
    let build_size = u32::from_le_bytes(build_info[8..12].try_into().unwrap());
    if header != 0x7473_15A2 || footer != 0x4786_CD88 || build_size != 0x100 {
        return Err(t(
            "Not a Stadia Controller application image (invalid BuildInfo)",
        ));
    }
    let reset_handler = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let (partition, offset, slot) = match reset_handler {
        value if (0x6004_0000..=0x6080_0000).contains(&value) => ("Application A", 0x6004_0000, 1),
        value if (0x6084_0000..=0x6100_0000).contains(&value) => ("Application B", 0x6084_0000, 2),
        _ => {
            return Err(tf(
                "Cannot determine target partition for reset handler {}",
                &[&format!("0x{reset_handler:08x}")],
            ))
        }
    };
    let hash = sha256_hex(bytes);
    let official = OFFICIAL_IMAGE_SHA256.contains(&hash.as_str());
    Ok(ValidatedImage {
        filename,
        size: bytes.len(),
        sha256: hash,
        partition,
        offset,
        slot,
        official,
        build: BuildStamp::from_image(bytes),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    WaitingForUpdateMode,
    UnlockedController,
    LockedOfficialImage,
    UnknownStateOfficialImage,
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
            Self::UnlockedController => t("Update mode: unlocked controller (FR Blank)"),
            Self::LockedOfficialImage => {
                t("Update mode: locked controller, official image · no unlock needed")
            }
            Self::UnknownStateOfficialImage => {
                t("Update mode: lock state unknown, official image · no unlock needed")
            }
            Self::LoadingFlashloader => t("Loading the flashloader…"),
            Self::FlashloaderReady => t("Flashloader ready"),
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

    pub fn fraction(&self) -> Option<f32> {
        match self {
            Self::Erasing(done, total) if *total > 0 => Some((*done as f32 / *total as f32) * 0.4),
            Self::Writing(done, total) if *total > 0 => {
                Some(0.4 + (*done as f32 / *total as f32) * 0.55)
            }
            Self::Restarting => Some(1.0),
            _ => None,
        }
    }
}

/// A byte pipe carrying whole HID reports (report id first).
pub trait Transport {
    fn write(&mut self, report: &[u8]) -> Result<(), String>;
    /// One report, or `None` on timeout.
    fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String>;
}

pub fn sdp_command(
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
pub fn load_flashloader(transport: &mut dyn Transport, image: &[u8]) -> Result<(), String> {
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

    pub fn flash(
        &mut self,
        image: &[u8],
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), String> {
        if image.len() < 0x500 {
            return Err("firmware image is too short".into());
        }
        let word =
            |offset: usize| u32::from_le_bytes(image[offset..offset + 4].try_into().unwrap());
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    fn make_valid_image(reset_handler: u32) -> Vec<u8> {
        let mut image = vec![0u8; IMAGE_SIZE];
        image[4..8].copy_from_slice(&reset_handler.to_le_bytes());
        image[0x400..0x404].copy_from_slice(&0x7473_15A2u32.to_le_bytes());
        image[0x408..0x40C].copy_from_slice(&0x100u32.to_le_bytes());
        image[0x4FC..0x500].copy_from_slice(&0x4786_CD88u32.to_le_bytes());
        image
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn validate_image_accepts_a_and_b_and_rejects_bad_inputs() {
        let mut img_a = make_valid_image(0x6004_1234);
        let stamp = b"@STADIA-BUILD@0.1.0+1a2b3c4.20261223T1200Z\0";
        img_a[0x600..0x600 + stamp.len()].copy_from_slice(stamp);
        let parsed = validate_image(&img_a, "fw.bin".into()).expect("valid A image");
        assert_eq!(parsed.partition, "Application A");
        assert_eq!(parsed.offset, 0x6004_0000);
        assert_eq!(parsed.slot, 1);
        assert!(!parsed.official);
        assert_eq!(parsed.build.as_ref().unwrap().version, "0.1.0");

        let img_b = make_valid_image(0x6084_5678);
        let parsed_b = validate_image(&img_b, "b.bin".into()).expect("valid B image");
        assert_eq!(parsed_b.partition, "Application B");
        assert_eq!(parsed_b.slot, 2);

        assert!(validate_image(&vec![0u8; 100], "short.bin".into()).is_err());

        let mut bootable = make_valid_image(0x6004_1234);
        bootable[0..4].copy_from_slice(&0xD100_2041u32.to_be_bytes());
        assert!(validate_image(&bootable, "boot.bin".into()).is_err());

        let mut bad_info = make_valid_image(0x6004_1234);
        bad_info[0x400] = 0;
        assert!(validate_image(&bad_info, "bad.bin".into()).is_err());

        let bad_reset = make_valid_image(0x2000_0000);
        assert!(validate_image(&bad_reset, "badreset.bin".into()).is_err());
    }

    struct FakeTransport {
        sent: Vec<Vec<u8>>,
        replies: VecDeque<Vec<u8>>,
    }

    impl FakeTransport {
        fn reply_generic(&mut self, status: u32, tag: u8) {
            let mut r = vec![3, 0, 12, 0, 0xA0, 0, 0, 2];
            r.extend_from_slice(&status.to_le_bytes());
            r.extend_from_slice(&(tag as u32).to_le_bytes());
            self.replies.push_back(r);
        }

        fn reply_read(&mut self, word: u32) {
            let mut r = vec![3, 0, 12, 0, 0xA3, 1, 0, 2];
            r.extend_from_slice(&0u32.to_le_bytes());
            r.extend_from_slice(&4u32.to_le_bytes());
            self.replies.push_back(r);
            let mut d = vec![4, 0, 4, 0];
            d.extend_from_slice(&word.to_le_bytes());
            self.replies.push_back(d);
            self.reply_generic(0, 0x03);
        }
    }

    impl Transport for FakeTransport {
        fn write(&mut self, report: &[u8]) -> Result<(), String> {
            self.sent.push(report.to_vec());
            Ok(())
        }

        fn read(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(self.replies.pop_front())
        }
    }

    #[test]
    fn load_flashloader_sends_sdp_write_and_jump() {
        let mut t = FakeTransport {
            sent: Vec::new(),
            replies: VecDeque::from([
                vec![3, 0x12, 0x34, 0x56, 0x78],
                vec![4, 0x88, 0x88, 0x88, 0x88],
            ]),
        };
        load_flashloader(&mut t, &vec![0xAB; 1200]).expect("load succeeds");
        assert_eq!(t.sent.len(), 4);
        assert_eq!(&t.sent[0][0..3], &[1, 0x04, 0x04]);
        assert_eq!(t.sent[1].len(), 1025);
        assert_eq!(t.sent[2].len(), 1025);
        assert_eq!(&t.sent[3][0..3], &[1, 0x0B, 0x0B]);
    }

    #[test]
    fn flashloader_handles_w25q128jw_flash_sequence() {
        let mut t = FakeTransport {
            sent: Vec::new(),
            replies: VecDeque::new(),
        };
        t.reply_read(0x6C_0001); // MCU
        t.reply_generic(0, 0x04); // write FCB_VENDOR_ID init
        t.reply_generic(0, 0x04); // write FCB_VENDOR_ID done
        t.reply_generic(0, 0x11); // configure_memory
        t.reply_read(0); // read 0x402A_8080
        t.reply_generic(0, 0x05); // set32
        t.reply_read(0); // read 0x402A_8014
        t.reply_generic(0, 0x05); // set32
        for _ in 0..5 {
            t.reply_generic(0, 0x05); // flexspi ip setup
        }
        t.reply_read(0x17EF); // W25Q128JW
        t.reply_generic(0, 0x04); // write FCB_W25Q128JW init
        t.reply_generic(0, 0x04); // write FCB_W25Q128JW done
        t.reply_generic(0, 0x11); // configure_memory
        for _ in 0..3 {
            t.reply_generic(0, 0x05); // clear boot regs
        }
        let image = vec![0u8; 0x600];
        let mut valid = image;
        valid[4..8].copy_from_slice(&0x6004_1234u32.to_le_bytes());
        valid[0x400..0x404].copy_from_slice(&0x7473_15A2u32.to_le_bytes());
        valid[0x408..0x40C].copy_from_slice(&0x100u32.to_le_bytes());
        valid[0x4FC..0x500].copy_from_slice(&0x4786_CD88u32.to_le_bytes());
        t.reply_generic(0, 0x02); // erase
        t.reply_generic(0, 0x04); // write init
        t.reply_generic(0, 0x04); // write done
        t.reply_generic(0, 0x05); // set slot
        t.reply_generic(0, 0x0B); // reset

        let mut events = Vec::new();
        Flashloader::new(&mut t)
            .flash(&valid, &mut |p| events.push(p))
            .expect("flash succeeds");
        assert_eq!(events.last(), Some(&Progress::Restarting));
    }
}

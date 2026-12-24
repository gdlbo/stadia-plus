use super::*;
use std::collections::VecDeque;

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
        let parameter =
            |i: usize| u32::from_le_bytes(body[4 + i * 4..8 + i * 4].try_into().unwrap());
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
        let fcb_vendor = [0u8; 512];
        let fcb_w25q = [0u8; 512];
        let image = sample_image();
        let mut steps = Vec::new();
        Flashloader::new(&mut fake)
            .flash(&image, &fcb_vendor, &fcb_w25q, &mut |step| steps.push(step))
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
    let fcb_vendor = [0u8; 512];
    let fcb_w25q = [0u8; 512];
    assert!(Flashloader::new(&mut fake)
        .flash(&sample_image(), &fcb_vendor, &fcb_w25q, &mut |_| {})
        .unwrap_err()
        .contains("unknown flash type"));
    let mut bad = sample_image();
    bad[0x400] ^= 1;
    assert!(Flashloader::new(&mut Fake::default())
        .flash(&bad, &fcb_vendor, &fcb_w25q, &mut |_| {})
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
}

#[test]
fn only_fr_blank_counts_as_unlocked() {
    assert_eq!(
        unlock_state_from_product(Some("SE Blank RT Family")),
        UnlockState::Locked
    );
    assert_eq!(
        unlock_state_from_product(Some("SP Blank RT Family")),
        UnlockState::Locked
    );
    assert_eq!(
        unlock_state_from_product(Some("FR Blank RT Family")),
        UnlockState::Unlocked
    );
    // An unreadable product string is unknown, not silently locked.
    assert_eq!(unlock_state_from_product(None), UnlockState::Unknown);
    assert_eq!(
        unlock_state_from_product(Some("Stadia Controller")),
        UnlockState::Unknown
    );
}

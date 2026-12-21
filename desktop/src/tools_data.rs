//! Read-only firmware inventory and local input preview. No controller writes.
use crate::gamepad::PadState;
use crate::i18n::{t, tf};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

/// Applies tuning to a copy. Each map byte is the destination index for its
/// physical source index (A, B, X, Y, LB, RB, LS, RS, Start, Back, Guide,
/// Up, Down, Left, Right, Capture, Assistant); invalid destinations use identity.
/// Multiple sources assigned to one destination are ORed. Invalid trigger ranges
/// fall back to 0..100%; unknown curve values are linear. This is a local
/// visualization, not a claim about behavior of installed firmware.
pub fn preview(input: &PadState, tuning: &[u8; 25]) -> PadState {
    let mut out = input.clone();
    let axis = |v: f32| {
        let v = if v.is_finite() {
            v.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let dead = (tuning[1].min(40) as f32) / 100.0;
        let n = ((v.abs() - dead) / (1.0 - dead)).clamp(0.0, 1.0);
        let n = match tuning[2] {
            1 => n * n,
            2 => 1.0 - (1.0 - n) * (1.0 - n),
            _ => n,
        };
        n.copysign(v)
    };
    out.lx = axis(input.lx);
    out.ly = axis(input.ly);
    out.rx = axis(input.rx);
    out.ry = axis(input.ry);
    let (min, max) = if tuning[3] < tuning[4] && tuning[4] <= 100 {
        (tuning[3] as f32 / 100.0, tuning[4] as f32 / 100.0)
    } else {
        (0.0, 1.0)
    };
    let trigger = |v: f32| {
        if v.is_finite() {
            ((v - min) / (max - min)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    out.lt = trigger(input.lt);
    out.rt = trigger(input.rt);
    out.lt_digital = out.lt > 0.2;
    out.rt_digital = out.rt > 0.2;
    let src = [
        input.a,
        input.b,
        input.x,
        input.y,
        input.lb,
        input.rb,
        input.ls,
        input.rs,
        input.start,
        input.back,
        input.guide,
        input.up,
        input.down,
        input.left,
        input.right,
        input.capture,
        input.assistant,
    ];
    let mut dst = [false; 17];
    for (i, pressed) in src.iter().enumerate() {
        let target = tuning[8 + i] as usize;
        dst[if target < 17 { target } else { i }] |= *pressed;
    }
    out.a = dst[0];
    out.b = dst[1];
    out.x = dst[2];
    out.y = dst[3];
    out.lb = dst[4];
    out.rb = dst[5];
    out.ls = dst[6];
    out.rs = dst[7];
    out.start = dst[8];
    out.back = dst[9];
    out.guide = dst[10];
    out.up = dst[11];
    out.down = dst[12];
    out.left = dst[13];
    out.right = dst[14];
    out.capture = dst[15];
    out.assistant = dst[16];
    out
}

pub const DIAGNOSTIC_SAMPLES: usize = 256;
/// Rolling raw stick samples, oldest first. Center and drift are estimates over
/// the window, so the user should release the sticks before interpreting them.
#[derive(Clone, Debug, Default)]
pub struct Diagnostics {
    samples: VecDeque<[f32; 4]>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct DiagnosticSummary {
    pub samples: usize,
    pub min: [f32; 4],
    pub max: [f32; 4],
    pub center: [f32; 4],
    pub drift: [f32; 4],
}
impl Diagnostics {
    pub fn reset(&mut self) {
        self.samples.clear();
    }
    pub fn observe(&mut self, state: &PadState) {
        if !state.connected {
            return;
        }
        let mut sample = [state.lx, state.ly, state.rx, state.ry];
        for v in &mut sample {
            *v = if v.is_finite() {
                v.clamp(-1.0, 1.0)
            } else {
                0.0
            };
        }
        if self.samples.len() == DIAGNOSTIC_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }
    pub fn summary(&self) -> Option<DiagnosticSummary> {
        let first = *self.samples.front()?;
        let mut min = first;
        let mut max = first;
        let mut center = [0.0; 4];
        for sample in &self.samples {
            for i in 0..4 {
                min[i] = min[i].min(sample[i]);
                max[i] = max[i].max(sample[i]);
                center[i] += sample[i];
            }
        }
        for v in &mut center {
            *v /= self.samples.len() as f32;
        }
        Some(DiagnosticSummary {
            samples: self.samples.len(),
            min,
            max,
            center,
            drift: center.map(f32::abs),
        })
    }
}

impl DiagnosticSummary {
    /// Range and center are signed axis values; drift is absolute center offset.
    pub fn text(&self) -> String {
        let names = ["LX", "LY", "RX", "RY"];
        let axes = (0..4)
            .map(|i| {
                tf(
                    "{} [{}] center {} drift {}",
                    &[
                        &names[i],
                        &format!("{:+.2},{:+.2}", self.min[i], self.max[i]),
                        &format!("{:+.2}", self.center[i]),
                        &format!("{:.2}", self.drift[i]),
                    ],
                )
            })
            .collect::<Vec<_>>()
            .join(" | ");
        tf("{} samples: {}", &[&self.samples, &axes])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verification {
    Verified,
    Missing,
    Corrupt,
    Unknown,
}
#[derive(Clone, Debug)]
pub struct CatalogEntry {
    pub filename: &'static str,
    pub flavor: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub recommended: bool,
    pub path: Option<PathBuf>,
    pub verification: Verification,
}
const FILES: [(&str, &str, &str, bool); 3] = [
    (
        "stadia_profiles_a20_hidcfg_ble_prod_startfix2.bin",
        "Start button fix",
        "0e42bfc36086109271149163eceb285d0599e780bc4e22bab270f9808348dc88",
        true,
    ),
    (
        "stadia_profiles_a20_hidcfg_ble_prod.bin",
        "Previous release",
        "be15211a012a95b0ba50a3f596230d3de4016275d157306eabb217a1a713a8ff",
        false,
    ),
    (
        "stadia_profiles_a20_hidcfg_ble.bin",
        "Diagnostic release",
        "289a83d0dc56f33cf546caea4ede8fcf965e24bcfa6aa6b13aa2d9ea72acd1c1",
        false,
    ),
];
/// Catalog flavor for display. The stored flavor stays the English key.
pub fn flavor_text(flavor: &str) -> String {
    match flavor {
        "Start button fix" => t("Start button fix"),
        "Previous release" => t("Previous release"),
        "Diagnostic release" => t("Diagnostic release"),
        other => other.to_owned(),
    }
}

/// Known-image label for display (a catalog flavor or the stock label).
fn known_text(known: &str) -> String {
    match known {
        "Official Google-signed stock image: Bruce PVT A" => {
            t("Official Google-signed stock image: Bruce PVT A")
        }
        other => flavor_text(other),
    }
}

/// Target partition for display. The stored name stays the English key.
fn partition_text(partition: &str) -> String {
    match partition {
        "Application A" => t("Application A"),
        "Application B" => t("Application B"),
        other => other.to_owned(),
    }
}

pub const IMAGE_SIZE: u64 = 1_050_984;

/// Known Google-signed stock images (hashes from StadiaToolBox's firmware list).
pub const OFFICIAL_IMAGE_SHA256: [&str; 3] = [
    "466ddd2dbcd8d1a66e2826f25849a6e5e45d9bb7e696e3fe0d500af56a5507a3", // PVT Bruce
    "e0bbada02813b3bae8657261502bf36c6f93d1f46da3005b2bfae27a794bcaf0", // DVT stage
    "2ba45219a35403c43a1a65130b278823b04f05635efe1c4a5a6989a0c78b7245", // DVT dev
];

#[derive(Clone, Debug)]
pub struct FlashImage {
    pub filename: String,
    pub size: u64,
    pub sha256: String,
    pub partition: &'static str,
    pub offset: u32,
    pub slot: u8,
    pub known: Option<&'static str>,
    /// True only for known Google-signed stock images; they do not need HAB/fuse unlock.
    pub official: bool,
    /// Version and build time stamped into images built by `firmware/tools/build.ps1`.
    pub build: Option<crate::protocol::BuildStamp>,
}

impl FlashImage {
    /// Short description for the confirmation dialog.
    pub fn target(&self) -> String {
        tf(
            "{} → {} (slot {}, {})",
            &[
                &self.filename,
                &partition_text(self.partition),
                &self.slot,
                &format!("0x{:08x}", self.offset),
            ],
        )
    }

    pub fn report(&self) -> String {
        let label = self.known.map_or_else(
            || t("Custom image: not in the repository catalog"),
            known_text,
        );
        let mut report = tf(
            "{}\n{} bytes\n{} ({})\nSHA-256: {}",
            &[
                &label,
                &self.size,
                &partition_text(self.partition),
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

fn image_from_bytes(bytes: &[u8], filename: String) -> io::Result<FlashImage> {
    if bytes.len() as u64 != IMAGE_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            tf("Expected a {}-byte image", &[&IMAGE_SIZE]),
        ));
    }
    let hash = format!("{:x}", Sha256::digest(bytes));
    let bootable = u32::from_be_bytes(bytes[0..4].try_into().unwrap()) == 0xD100_2041;
    if bootable {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            t("Bootloader images are not supported; choose an application image"),
        ));
    }
    let build_info = &bytes[0x400..0x500];
    let header = u32::from_le_bytes(build_info[0..4].try_into().unwrap());
    let footer = u32::from_le_bytes(build_info[0xFC..0x100].try_into().unwrap());
    let build_size = u32::from_le_bytes(build_info[8..12].try_into().unwrap());
    if header != 0x7473_15A2 || footer != 0x4786_CD88 || build_size != 0x100 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            t("Not a Stadia Controller application image (invalid BuildInfo)"),
        ));
    }
    let reset_handler = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let (partition, offset, slot) = match reset_handler {
        value if (0x6004_0000..=0x6080_0000).contains(&value) => ("Application A", 0x6004_0000, 1),
        value if (0x6084_0000..=0x6100_0000).contains(&value) => ("Application B", 0x6084_0000, 2),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                tf(
                    "Cannot determine target partition for reset handler {}",
                    &[&format!("0x{reset_handler:08x}")],
                ),
            ))
        }
    };
    let known = match hash.as_str() {
        "466ddd2dbcd8d1a66e2826f25849a6e5e45d9bb7e696e3fe0d500af56a5507a3" => {
            Some("Official Google-signed stock image: Bruce PVT A")
        }
        _ => FILES.iter().find(|item| item.2 == hash).map(|item| item.1),
    };
    let official = OFFICIAL_IMAGE_SHA256.contains(&hash.as_str());
    Ok(FlashImage {
        filename,
        size: bytes.len() as u64,
        sha256: hash,
        partition,
        offset,
        slot,
        known,
        official,
        build: crate::protocol::BuildStamp::from_image(bytes),
    })
}

#[cfg(test)]
fn identify_image(bytes: &[u8]) -> io::Result<String> {
    let image = image_from_bytes(bytes, String::new())?;
    let label = image.known.map_or_else(
        || t("Unknown image: no catalog match"),
        known_text,
    );
    Ok(format!("{label}\nSHA-256: {}", image.sha256))
}

pub fn validate_flash_image(path: &Path) -> io::Result<FlashImage> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            t("Select a regular file"),
        ));
    }
    let mut bytes = Vec::new();
    file.take(IMAGE_SIZE + 1).read_to_end(&mut bytes)?;
    let filename = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    image_from_bytes(&bytes, filename)
}

#[test]
fn image_identity_requires_exact_size_and_hash() {
    let _guard = crate::i18n::test_language_guard();
    let mut bytes = include_bytes!("../../firmware/base/bruce_pvt_a_prod_signed.bin").to_vec();
    assert!(identify_image(&bytes).unwrap().contains("Bruce PVT A"));
    bytes[0] ^= 1;
    assert!(identify_image(&bytes).unwrap().contains("Unknown image"));
    assert!(identify_image(&bytes[1..]).is_err());
    bytes.push(0);
    assert!(identify_image(&bytes).is_err());
}

#[test]
fn flash_image_validation_detects_partition_and_corruption() {
    let _guard = crate::i18n::test_language_guard();
    let path = std::env::temp_dir().join(format!("stadia-flash-{}.bin", std::process::id()));
    let mut bytes = include_bytes!("../../firmware/base/bruce_pvt_a_prod_signed.bin").to_vec();
    std::fs::write(&path, &bytes).unwrap();
    let image = validate_flash_image(&path).unwrap();
    assert_eq!(image.partition, "Application A");
    assert_eq!(image.offset, 0x6004_0000);
    assert_eq!(image.slot, 1);
    assert!(image.official);
    assert!(image.target().contains("Application A"));
    // A modified image with valid BuildInfo is accepted as a custom image,
    // but it is no longer recognized as official signed stock.
    bytes[0x200] ^= 0x01;
    std::fs::write(&path, &bytes).unwrap();
    let custom = validate_flash_image(&path).unwrap();
    assert!(!custom.official);
    assert!(custom.known.is_none());
    bytes[0x400] ^= 1;
    std::fs::write(&path, &bytes).unwrap();
    assert!(validate_flash_image(&path).is_err());
    let _ = std::fs::remove_file(path);
}

fn verify(path: &Path, expected: &str) -> io::Result<bool> {
    let mut file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            t("not a regular file"),
        ));
    }
    let mut digest = Sha256::new();
    let mut buf = [0; 16384];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > IMAGE_SIZE {
            return Ok(false);
        }
        digest.update(&buf[..n]);
    }
    Ok(total == IMAGE_SIZE && format!("{:x}", digest.finalize()) == expected)
}

/// Search beside the executable and cwd, then each ancestor's firmware and
/// builds/firmware folders. A verified copy wins over a corrupt earlier copy.
/// Unknown denotes an I/O error; Missing means no candidate existed.
pub fn catalog() -> Vec<CatalogEntry> {
    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    catalog_in(&roots)
}
/// As catalog(), using caller-provided starting directories; useful for previews/tests.
pub fn catalog_in(roots: &[PathBuf]) -> Vec<CatalogEntry> {
    FILES
        .iter()
        .map(|&(filename, flavor, sha256, recommended)| {
            let mut entry = CatalogEntry {
                filename,
                flavor,
                size: IMAGE_SIZE,
                sha256,
                recommended,
                path: None,
                verification: Verification::Missing,
            };
            let mut seen = std::collections::HashSet::new();
            for root in roots {
                for ancestor in root.ancestors() {
                    for dir in [
                        ancestor.to_path_buf(),
                        ancestor.join("firmware"),
                        ancestor.join("builds").join("firmware"),
                    ] {
                        let path = dir.join(filename);
                        if !seen.insert(path.clone()) {
                            continue;
                        }
                        match verify(&path, sha256) {
                            Ok(true) => {
                                entry.path = Some(path);
                                entry.verification = Verification::Verified;
                                return entry;
                            }
                            Ok(false) => {
                                if entry.verification != Verification::Corrupt {
                                    entry.path = Some(path);
                                    entry.verification = Verification::Corrupt;
                                }
                            }
                            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                            Err(_) => {
                                if entry.verification == Verification::Missing {
                                    entry.path = Some(path);
                                    entry.verification = Verification::Unknown;
                                }
                            }
                        }
                    }
                }
            }
            entry
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn identity() -> [u8; 25] {
        let mut t = [0; 25];
        t[4] = 100;
        for i in 0..17 {
            t[8 + i] = i as u8;
        }
        t
    }
    #[test]
    fn preview_mapping_and_curves() {
        let mut t = identity();
        t[8] = 1;
        t[9] = 0;
        t[1] = 10;
        t[2] = 1;
        t[3] = 20;
        t[4] = 80;
        let p = PadState {
            a: true,
            lx: 0.55,
            lt: 0.5,
            ..Default::default()
        };
        let v = preview(&p, &t);
        assert!(!v.a && v.b);
        assert!((v.lx - 0.25).abs() < 0.0001);
        assert!((v.lt - 0.5).abs() < 0.0001);
        assert!(p.a && !p.b);
    }
    #[test]
    fn fast_curve_and_deadzone_bound() {
        let mut t = identity();
        t[2] = 2;
        let p = PadState {
            lx: 0.5,
            ly: -0.5,
            ..Default::default()
        };
        let v = preview(&p, &t);
        assert!((v.lx - 0.75).abs() < 0.0001);
        assert!((v.ly + 0.75).abs() < 0.0001);
        t[1] = 100;
        t[2] = 0;
        let v = preview(&p, &t);
        assert!((v.lx - 1.0 / 6.0).abs() < 0.0001);
    }
    #[test]
    fn diagnostics_is_bounded_and_resettable() {
        let mut d = Diagnostics::default();
        let p = PadState {
            connected: true,
            lx: 0.25,
            ..Default::default()
        };
        for _ in 0..300 {
            d.observe(&p);
        }
        let s = d.summary().unwrap();
        assert_eq!(s.samples, DIAGNOSTIC_SAMPLES);
        assert!((s.drift[0] - 0.25).abs() < 0.001);
        d.reset();
        assert!(d.summary().is_none());
    }
    #[test]
    fn catalog_reports_missing_and_corrupt() {
        let dir = std::env::temp_dir().join(format!("stadia-catalog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILES[0].0), b"bad").unwrap();
        let entries = catalog_in(&[dir.clone()]);
        assert_eq!(entries[0].verification, Verification::Corrupt);
        assert_eq!(entries[1].verification, Verification::Missing);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

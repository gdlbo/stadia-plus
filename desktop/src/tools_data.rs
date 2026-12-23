//! Read-only firmware inventory and local input preview. No controller writes.
use crate::gamepad::PadState;
use crate::i18n::{t, tf};
use crate::protocol::RECORD_LEN;
use sha2::{Digest, Sha256};
use stadia_core::shaping;
use std::{
    collections::VecDeque,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

/// Applies tuning to a copy. Each map byte is the destination index for its
/// physical source index (A, B, X, Y, LB, RB, LS, RS, Start, Back, Guide,
/// Up, Down, Left, Right, Capture, Assistant); invalid destinations use identity.
/// Multiple sources assigned to one destination are ORed. Sticks and triggers
/// use the firmware's own shaping (`stadia_core::shaping`), so the preview
/// matches what the controller sends with the same record.
pub fn preview(input: &PadState, tuning: &[u8; RECORD_LEN]) -> PadState {
    let mut out = input.clone();
    let [lx, ly, rx, ry] = shaping::sticks([input.lx, input.ly, input.rx, input.ry], tuning);
    (out.lx, out.ly, out.rx, out.ry) = (lx, ly, rx, ry);
    out.lt = shaping::trigger_side(input.lt, tuning, false);
    out.rt = shaping::trigger_side(input.rt, tuning, true);
    // A single frame has no history: judge the press point from rest.
    out.lt_digital = shaping::trigger_digital_side(out.lt, false, tuning, false);
    out.rt_digital = shaping::trigger_digital_side(out.rt, false, tuning, true);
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
    (out.up, out.down, out.left, out.right) = shaping::socd(
        out.up,
        out.down,
        out.left,
        out.right,
        tuning[crate::protocol::key::SOCD],
    );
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
#[path = "../tests/unit/tools_data.rs"]
mod tests;

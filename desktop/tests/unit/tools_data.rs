use super::*;
use crate::protocol::DEFAULT_RECORD;
fn identity() -> [u8; RECORD_LEN] {
    let mut t = DEFAULT_RECORD;
    t[0] = 0;
    t[5] = 0;
    t[6] = 0;
    t[7] = 0;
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
    // Per-axis shaping: each axis on its own, like the old firmware.
    t[31] = 1;
    let p = PadState {
        lx: 0.5,
        ly: -0.5,
        ..Default::default()
    };
    let v = preview(&p, &t);
    assert!((v.lx - 0.75).abs() < 0.0001);
    assert!((v.ly + 0.75).abs() < 0.0001);
    t[1] = 40;
    t[2] = 0;
    let v = preview(&p, &t);
    assert!((v.lx - 1.0 / 6.0).abs() < 0.0001);
    // Round (default) shaping keeps the diagonal direction.
    t[31] = 0;
    let v = preview(&p, &t);
    assert!((v.lx + v.ly).abs() < 0.0001);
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

fn identify_image(bytes: &[u8]) -> io::Result<String> {
    let image = image_from_bytes(bytes, String::new())?;
    let label = image
        .known
        .map_or_else(|| t("Unknown image: no catalog match"), known_text);
    Ok(format!("{label}\nSHA-256: {}", image.sha256))
}

#[test]
fn image_identity_requires_exact_size_and_hash() {
    let _guard = crate::i18n::test_language_guard();
    let mut bytes = include_bytes!("../../../firmware/base/bruce_pvt_a_prod_signed.bin").to_vec();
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
    let mut bytes = include_bytes!("../../../firmware/base/bruce_pvt_a_prod_signed.bin").to_vec();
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

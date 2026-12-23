use stadia_unlock::addresses::RT1060;
use stadia_unlock::build_payload;
use stadia_unlock::error::Error;
use stadia_unlock::payload::Mode;
use stadia_unlock::shellcode::{assemble_field_return, assemble_rom_patch};
use stadia_unlock::TargetAddresses;

const REPORT_INVALID: u8 = 0xff;

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

#[test]
fn rom_patch_payload_matches_reference() {
    let payload = build_payload(&RT1060, Mode::RomPatch).unwrap();
    assert_eq!(payload.bytes(), include_bytes!("fixtures/romc.bin"));
}

#[test]
fn field_return_payload_matches_reference() {
    let payload = build_payload(&RT1060, Mode::FieldReturn).unwrap();
    assert_eq!(payload.bytes(), include_bytes!("fixtures/field_return.bin"));
}

#[test]
fn payload_contains_expected_forged_graph() {
    for mode in [Mode::RomPatch, Mode::FieldReturn] {
        let payload = build_payload(&RT1060, mode).unwrap();
        let bytes = payload.bytes();
        assert_eq!(payload.base(), RT1060.report_buf);
        assert_eq!(payload.len(), 2047);
        assert_eq!(bytes[0], REPORT_INVALID);

        let dev_addr = 0x2020_7240;
        let ehci_addr = dev_addr + 112;
        let regs_data_addr = ehci_addr + 92;
        let regs_addr = regs_data_addr - 0x140;
        let dtd_addr = regs_data_addr + 128;
        let shellcode_addr = dtd_addr + 20;

        let dev = 1usize;
        assert_eq!(read_u32(bytes, dev), ehci_addr);
        assert_eq!(read_u32(bytes, dev + 4), 0);
        assert_eq!(read_u32(bytes, dev + 8), 2);
        assert_eq!(read_u32(bytes, dev + 12), shellcode_addr + 1);
        assert_eq!(read_u32(bytes, dev + 16), 0);
        assert_eq!(bytes[dev + 108..dev + 112], [0, 2, 0, 0]);

        let ehci = dev + 112;
        assert_eq!(read_u32(bytes, ehci), dev_addr);
        assert_eq!(read_u32(bytes, ehci + 4), regs_addr);
        assert_eq!(read_u32(bytes, ehci + 8), RT1060.scratch_mem);
        assert_eq!(read_u32(bytes, ehci + 20), dtd_addr);
        assert_eq!(read_u32(bytes, ehci + 52), dtd_addr);
        assert_eq!(read_u32(bytes, ehci + 56), 0);
        assert_eq!(&bytes[ehci + 84..ehci + 86], &[0, 8]);
        assert_eq!(bytes[ehci + 88], 2);

        let regs = ehci + 92;
        assert_eq!(read_u32(bytes, regs), 0);
        assert_eq!(read_u32(bytes, regs + 4), 1);
        assert_eq!(read_u32(bytes, regs + 8), 1);
        assert_eq!(read_u32(bytes, regs + 124), 1);

        let dtd = (regs_data_addr + 128 - payload.base()) as usize;
        assert_eq!(read_u32(bytes, dtd), 1);
        assert_eq!(read_u32(bytes, dtd + 4), 0);

        let shellcode = (shellcode_addr - payload.base()) as usize;
        let expected = match mode {
            Mode::RomPatch => assemble_rom_patch(&RT1060, shellcode_addr).unwrap(),
            Mode::FieldReturn => assemble_field_return(&RT1060, shellcode_addr).unwrap(),
        };
        assert_eq!(&bytes[shellcode..shellcode + expected.len()], expected);

        let clobber = RT1060.sdp_dev - payload.base();
        assert_eq!(
            &bytes[clobber as usize..],
            &dev_addr.to_le_bytes()[..2],
            "mode={mode:?}"
        );
    }
}

#[test]
fn oversized_payload_is_rejected() {
    let addresses = TargetAddresses {
        sdp_dev: RT1060.report_buf + 3000,
        ..RT1060
    };
    let error = build_payload(&addresses, Mode::RomPatch).unwrap_err();
    assert!(matches!(
        error,
        Error::PayloadTooLarge {
            len: 3002,
            max: 2047
        }
    ));
}

#[test]
fn mode_maps_from_permanent_flag() {
    assert_eq!(Mode::from_permanent(false), Mode::RomPatch);
    assert_eq!(Mode::from_permanent(true), Mode::FieldReturn);
}

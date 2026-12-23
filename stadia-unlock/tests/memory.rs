use stadia_unlock::memory::TargetMemory;
use stadia_unlock::Error;

#[test]
fn place_relative_grows_with_zeroes_and_overwrites() {
    let mut memory = TargetMemory::new(0x1000);
    memory.place_relative(3, &[1, 2]).unwrap();
    assert_eq!(memory.bytes(), &[0, 0, 0, 1, 2]);
    memory.place_relative(1, &[9]).unwrap();
    assert_eq!(memory.bytes(), &[0, 9, 0, 1, 2]);
}

#[test]
fn place_absolute_rejects_address_before_base() {
    let mut memory = TargetMemory::new(0x2000);
    assert!(matches!(
        memory.place_absolute(0x1fff, &[0]),
        Err(Error::AddressBeforeBase {
            addr: 0x1fff,
            base: 0x2000
        })
    ));
}

#[test]
fn allocate_aligns_address_and_includes_padding() {
    let mut memory = TargetMemory::new(0x1000);
    memory.place_relative(0, &[0xaa]).unwrap();
    assert_eq!(memory.allocate(3, 4).unwrap(), 0x1004);
    assert_eq!(memory.bytes().len(), 7);
    assert_eq!(&memory.bytes()[1..4], &[0, 0, 0]);
    assert_eq!(memory.allocate(0, 4).unwrap(), 0x1008);
    assert_eq!(memory.bytes().len(), 8);
    assert_eq!(memory.allocate(2, 1).unwrap(), 0x1008);
    assert_eq!(memory.bytes().len(), 10);
}

#[test]
fn allocate_rejects_invalid_alignment() {
    let mut memory = TargetMemory::new(0x1000);
    assert!(matches!(
        memory.allocate(1, 0),
        Err(Error::InvalidAlignment(0))
    ));
    assert!(matches!(
        memory.allocate(1, 3),
        Err(Error::InvalidAlignment(3))
    ));
}

#[test]
fn allocate_reports_address_overflow() {
    let mut memory = TargetMemory::new(u32::MAX);
    assert_eq!(memory.allocate(1, 1).unwrap(), u32::MAX);
    assert!(matches!(memory.allocate(1, 1), Err(Error::AddressOverflow)));
}

#[test]
fn dump_formats_unaligned_start_and_partial_lines() {
    let mut memory = TargetMemory::new(0x100f);
    memory.place_relative(0, &[0xab, 0xcd]).unwrap();
    let padding = "   ".repeat(15);
    let expected = format!("00001000: {padding}ab\n00001010: cd\n");
    assert_eq!(memory.dump(), expected);
}

#[test]
fn dump_formats_full_lines_in_lowercase_hex() {
    let mut memory = TargetMemory::new(0x2000);
    memory
        .place_relative(0, &[0x00, 0x0f, 0x10, 0xff, 0xaa])
        .unwrap();
    assert_eq!(memory.dump(), "00002000: 00 0f 10 ff aa\n");
}

#[test]
fn dump_of_empty_memory_is_empty() {
    assert_eq!(TargetMemory::new(0x2000).dump(), "");
}

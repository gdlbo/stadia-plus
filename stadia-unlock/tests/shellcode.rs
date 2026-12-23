use stadia_unlock::addresses::RT1060;
use stadia_unlock::shellcode::{assemble_field_return, assemble_rom_patch};

const BASE: u32 = 0x2020_73a0;

#[test]
fn rom_patch_matches_reference() {
    let expected = hex::decode(concat!(
        "bff34f8fbff36f8f0e48016821f400310160bff34f8fbff36f8f",
        "0b4800210160bff34f8fbff36f8f0849094801600948d4300949",
        "c1610949c1620121816201620020704714ed00e050ef00e0e87e",
        "20203c7a202000001840f0207047f8472100"
    ))
    .unwrap();
    let actual = assemble_rom_patch(&RT1060, BASE).unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn field_return_matches_reference() {
    let expected = hex::decode(concat!(
        "0f480168c905fcd4d0f8001409000ed40c4901610c49c0f80011",
        "0c4981600c4941604ff0004101620168c905fcd4094909688968",
        "01a08847fee700bf000010eb00401f4023d6c9047d0001003f02",
        "ffff0000773e1c002000"
    ))
    .unwrap();
    let actual = assemble_field_return(&RT1060, BASE).unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn shellcode_does_not_depend_on_word_aligned_base() {
    for base in [0x2020_0000, 0x2000_1004, 0x2000_2008] {
        assert_eq!(
            assemble_rom_patch(&RT1060, base).unwrap(),
            assemble_rom_patch(&RT1060, 0x2020_73a0).unwrap()
        );
        assert_eq!(
            assemble_field_return(&RT1060, base).unwrap(),
            assemble_field_return(&RT1060, 0x2020_73a0).unwrap()
        );
    }
}

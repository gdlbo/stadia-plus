use objc2_foundation::ns_string;

use super::*;

#[test]
fn parse_uuid_short() {
    let uuid_string = "1234";
    let uuid_nsstring = NSString::from_str(uuid_string);
    let cbuuid = unsafe { CBUUID::UUIDWithString(&uuid_nsstring) };
    let uuid = cbuuid_to_uuid(&*cbuuid);
    assert_eq!(
        uuid,
        Uuid::from_u128(0x00001234_0000_1000_8000_00805f9b34fb)
    );
}

#[test]
fn parse_uuid_long() {
    let uuid_nsstring = ns_string!("12345678-0000-1111-2222-333344445555");
    let cbuuid = unsafe { CBUUID::UUIDWithString(uuid_nsstring) };
    let uuid = cbuuid_to_uuid(&*cbuuid);
    assert_eq!(
        uuid,
        Uuid::from_u128(0x12345678_0000_1111_2222_333344445555)
    );
}

#[test]
fn cbuuid_roundtrip() {
    for uuid in [
        Uuid::from_u128(0x00001234_0000_1000_8000_00805f9b34fb),
        Uuid::from_u128(0xabcd1234_0000_1000_8000_00805f9b34fb),
        Uuid::from_u128(0x12345678_0000_1111_2222_333344445555),
    ] {
        assert_eq!(cbuuid_to_uuid(&*uuid_to_cbuuid(uuid)), uuid);
    }
}

use super::*;

#[test]
fn uuid_from_u32_test() {
    assert_eq!(
        uuid_from_u32(0x11223344),
        Uuid::parse_str("11223344-0000-1000-8000-00805f9b34fb").unwrap()
    );
}

#[test]
fn uuid_from_u16_test() {
    assert_eq!(
        uuid_from_u16(0x1122),
        Uuid::parse_str("00001122-0000-1000-8000-00805f9b34fb").unwrap()
    );
}

#[test]
fn uuid_to_from_u16_success() {
    let uuid = Uuid::parse_str("00001234-0000-1000-8000-00805f9b34fb").unwrap();
    assert_eq!(uuid_from_u16(uuid.to_ble_u16().unwrap()), uuid);
}

#[test]
fn uuid_to_from_u32_success() {
    let uuid = Uuid::parse_str("12345678-0000-1000-8000-00805f9b34fb").unwrap();
    assert_eq!(uuid_from_u32(uuid.to_ble_u32().unwrap()), uuid);
}

#[test]
fn uuid_to_u16_fail() {
    assert_eq!(
        Uuid::parse_str("12345678-0000-1000-8000-00805f9b34fb")
            .unwrap()
            .to_ble_u16(),
        None
    );
    assert_eq!(
        Uuid::parse_str("12340000-0000-1000-8000-00805f9b34fb")
            .unwrap()
            .to_ble_u16(),
        None
    );
    assert_eq!(Uuid::nil().to_ble_u16(), None);
}

#[test]
fn uuid_to_u32_fail() {
    assert_eq!(
        Uuid::parse_str("12345678-9000-1000-8000-00805f9b34fb")
            .unwrap()
            .to_ble_u32(),
        None
    );
    assert_eq!(Uuid::nil().to_ble_u32(), None);
}

#[test]
fn to_short_string_u16() {
    let uuid = uuid_from_u16(0x1122);
    assert_eq!(uuid.to_short_string(), "0x1122");
}

#[test]
fn to_short_string_u32() {
    let uuid = uuid_from_u32(0x11223344);
    assert_eq!(uuid.to_short_string(), "0x11223344");
}

#[test]
fn to_short_string_long() {
    let uuid_str = "12345678-9000-1000-8000-00805f9b34fb";
    let uuid = Uuid::parse_str(uuid_str).unwrap();
    assert_eq!(uuid.to_short_string(), uuid_str);
}

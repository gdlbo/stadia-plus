use super::*;

/// A BDAddr with the same value as `HEX`.
const ADDR: BDAddr = BDAddr {
    address: [0x1f, 0x2a, 0x00, 0xcc, 0x22, 0xf1],
};
/// A u64 with the same value as `ADDR`.
const HEX: u64 = 0x00_00_1f_2a_00_cc_22_f1;

#[test]
fn parse_addr() {
    let addr = BDAddr::from([0x2a, 0x00, 0xaa, 0xbb, 0xcc, 0xdd]);

    let result: Result<BDAddr, _> = "2a:00:aa:bb:cc:dd".parse();
    assert_eq!(result, Ok(addr));
    let result: Result<BDAddr, _> = "2a00AabbCcdd".parse();
    assert_eq!(result, Ok(addr));
    let result: Result<BDAddr, _> = "2A:00:00".parse();
    assert_eq!(result, Err(ParseBDAddrError::IncorrectByteCount));
    let result: Result<BDAddr, _> = "2A:00:AA:BB:CC:ZZ".parse();
    assert!(matches!(result, Err(ParseBDAddrError::InvalidDigit(_))));
    let result: Result<BDAddr, _> = "2A00aABbcCZz".parse();
    assert!(matches!(result, Err(ParseBDAddrError::InvalidDigit(_))));
}

#[test]
fn display_addr() {
    assert_eq!(format!("{}", ADDR), "1F:2A:00:CC:22:F1");
    assert_eq!(format!("{:?}", ADDR), "1F:2A:00:CC:22:F1");
    assert_eq!(format!("{:x}", ADDR), "1f:2a:00:cc:22:f1");
    assert_eq!(format!("{:X}", ADDR), "1F:2A:00:CC:22:F1");
    assert_eq!(format!("{}", ADDR.to_string_no_delim()), "1f2a00cc22f1");
}

#[test]
fn u64_to_addr() {
    let hex_addr: BDAddr = HEX.try_into().unwrap();
    assert_eq!(hex_addr, ADDR);

    let hex_back: u64 = hex_addr.into();
    assert_eq!(HEX, hex_back);
}

#[test]
fn invalid_u64_to_addr() {
    assert_eq!(
        BDAddr::try_from(0x1122334455667788),
        Err(ParseBDAddrError::IncorrectByteCount)
    );
}

#[test]
fn addr_to_u64() {
    let addr_as_hex: u64 = ADDR.into();
    assert_eq!(HEX, addr_as_hex);

    let addr_back: BDAddr = addr_as_hex.try_into().unwrap();
    assert_eq!(ADDR, addr_back);
}

#[cfg(feature = "serde")]
#[test]
fn deserialize_toml_delim_bdaddr_with_struct() {
    use serde_cr::Deserialize;

    #[derive(Deserialize, PartialEq, Copy, Clone, Debug)]
    #[serde(crate = "serde_cr")]
    struct Data {
        addr: BDAddr,
    }

    let data = Data {
        addr: BDAddr::from([0xff, 0x00, 0xff, 0x00, 0xff, 0x00]),
    };

    assert_eq!(toml::from_str(r#"addr = "ff:00:ff:00:ff:00""#), Ok(data));
    assert!(
        matches!(toml::from_str::<Data>(r"addr = 0"), Err(e) if e.message().contains("A colon seperated Bluetooth address, like `00:11:22:33:44:55`"))
    );
}

#[cfg(feature = "serde")]
#[test]
fn deserialize_toml_nodelim_bdaddr_with_struct() {
    use serde_cr::Deserialize;

    #[derive(Deserialize, PartialEq, Copy, Clone, Debug)]
    #[serde(crate = "serde_cr")]
    struct Data {
        #[serde(with = "crate::serde::bdaddr::no_delim")]
        addr: BDAddr,
    }

    let data = Data {
        addr: BDAddr::from([0xff, 0x00, 0xff, 0x00, 0xff, 0x00]),
    };

    assert_eq!(toml::from_str(r#"addr = "ff00ff00ff00""#), Ok(data));
    assert!(
        matches!(toml::from_str::<Data>(r"addr = 0"), Err(e) if e.message().contains("A Bluetooth address without any delimiters, like `001122334455`")),
    );
}

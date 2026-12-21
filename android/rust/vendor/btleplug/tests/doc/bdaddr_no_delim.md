```
# use serde_cr as serde;
use btleplug::api::BDAddr;
use serde::{Serialize, Deserialize};

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
# #[serde(crate = "serde_cr")]
struct S {
    #[serde(with = "btleplug::serde::bdaddr::no_delim")]
    addr: BDAddr,
}

let s: S = serde_json::from_str(r#"{ "addr": "00deadbeef00" }"#)?;
let expect = S { addr: [0x00, 0xDE, 0xAD, 0xBE, 0xEF, 0x00].into() };
assert_eq!(s, expect);
# Ok::<(), Box<dyn std::error::Error>>(())
```

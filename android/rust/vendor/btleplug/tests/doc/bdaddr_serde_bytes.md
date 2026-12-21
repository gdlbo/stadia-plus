```
# use serde_cr as serde;
use btleplug::api::BDAddr;
use serde::{Serialize, Deserialize};

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
# #[serde(crate = "serde_cr")]
struct S {
    #[serde(with = "btleplug::serde::bdaddr::bytes")]
    addr: BDAddr,
}

let s: S = serde_json::from_str(r#"{ "addr": [ 0, 1, 2, 3, 4, 5] }"#)?;
let expect = S { addr: [0, 1, 2, 3, 4, 5].into() };
assert_eq!(s, expect);
# Ok::<(), Box<dyn std::error::Error>>(())
```

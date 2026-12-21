```
# use btleplug::api::BDAddr;
let addr: BDAddr = [0x2A, 0xCC, 0x00, 0x34, 0xFA, 0x00].into();
assert_eq!("2A:CC:00:34:FA:00", addr.to_string());
```

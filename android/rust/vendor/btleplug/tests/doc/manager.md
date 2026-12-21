```
use btleplug::api::Manager as _;
use btleplug::platform::Manager;
# use std::error::Error;

# async fn example() -> Result<(), Box<dyn Error>> {
let manager = Manager::new().await?;
let adapter_list = manager.adapters().await?;
if adapter_list.is_empty() {
   eprintln!("No Bluetooth adapters");
}
# Ok(())
# }
```

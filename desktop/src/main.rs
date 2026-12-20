use std::io::{self, Write};

use stadia_hid_config::hid::Controller;
use stadia_hid_config::protocol::{status_name, OP_GET, PROFILES};

fn usage() {
    println!(
        "stadia-hid-config-cli [command]\n\
         \n\
         no command          open the native GUI when built with --features gui\n\
         \n\
         commands:\n\
           info                 read controller info\n\
           get                  read current settings\n\
           get-raw              raw GET_SETTINGS reply (debug)\n\
           bonds                NVM/bond diagnostics (0x7F)\n\
           set-profile <0..4>   apply a profile (0 Switch, 1 Xbox, 2 Stadia, 3 Stadia BLE, 4 DualSense)\n\
           save                 persist settings to flash\n\
           reset                erase persisted settings\n\
           interactive          menu-driven session\n\
           pad [seconds]        dump decoded gamepad input (HID/XInput)\n\
           hid-list             list HID interfaces (VID/PID/usage) for debugging\n\
           hid-dump [op]        dump raw feature reports for an opcode (debug)\n\
           gui                  native GUI\n\
           ble-info             read controller info over BLE\n\
           ble-scan             list nearby Stadia BLE devices\n\
           ble-get              read settings over BLE\n\
           ble-set-profile <n>  apply a profile over BLE\n\
           ble-save             persist settings over BLE\n\
           ble-reset            erase persisted settings over BLE\n\
           ble-sdp              reboot to SDP over BLE\n"
    );
}

#[cfg(all(feature = "cli", feature = "ble"))]
fn run_ble(cmd: &str, args: &[String]) -> Result<(), String> {
    use stadia_hid_config::protocol::{OP_RESET, OP_SAVE, OP_SDP, OP_SET_PROFILE};
    let c = stadia_hid_config::ble::open()?;
    match cmd {
        "ble-info" => {
            let i = c.info()?;
            println!("ble fw {}.{} profile {}/{} nvm_loaded={} usb_xbox={}",
                i.fw.0, i.fw.1, i.profile, i.profile_count, i.nvm_loaded, i.usb_xbox);
        }
        "ble-get" => {
            let s = c.settings()?;
            println!("ble profile={} xbox_ble={} load_rc={}",
                s.profile, s.xbox_ble, s.load_rc);
        }
        "ble-set-profile" => {
            let p: u8 = args.get(1).ok_or("usage: ble-set-profile <0..4>")?.parse()
                .map_err(|_| "profile must be 0..4")?;
            if p as usize >= PROFILES.len() {
                return Err("profile must be 0..4".into());
            }
            let st = c.command(OP_SET_PROFILE, &[p])?.status;
            println!("ble profile -> {}: {}", PROFILES[p as usize], status_name(st));
        }
        "ble-save" => {
            let st = c.command(OP_SAVE, &[])?.status;
            println!("ble save: {}", status_name(st));
        }
        "ble-reset" => {
            let st = c.command(OP_RESET, &[])?.status;
            println!("ble reset: {}", status_name(st));
        }
        "ble-sdp" => {
            let st = c.command(OP_SDP, &[])?.status;
            println!("ble sdp: {}", if st == 0 { "entering serial download" } else { status_name(st) });
        }
        other => return Err(format!("unknown BLE command '{other}'")),
    }
    Ok(())
}

fn interactive() -> Result<(), String> {
    let c = Controller::open()?;
    println!("connected; type 'help' for commands");
    loop {
        print!("> ");
        io::stdout().flush().ok();
        let mut line = String::new();
        if io::stdin().read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let mut it = line.split_whitespace();
        let cmd = it.next().unwrap_or("");
        let arg = it.next().unwrap_or("");
        let res = match cmd {
            "" => continue,
            "help" | "?" => {
                usage();
                continue;
            }
            "info" => c.info().map(|i| println!("{i:?}")),
            "get" => c.settings().map(|s| println!("{s:?}")),
            "set-profile" | "profile" => match arg.parse::<u8>() {
                Ok(p) if (p as usize) < PROFILES.len() => c
                    .set_profile(p)
                    .map(|st| println!("profile -> {}: {}", PROFILES[p as usize], status_name(st))),
                _ => Err("usage: set-profile <0..4>".into()),
            },
            "save" => c.save().map(|st| println!("save: {}", status_name(st))),
            "reset" => c.reset().map(|st| println!("reset: {}", status_name(st))),
            "quit" | "exit" => break,
            other => Err(format!("unknown command '{other}'")),
        };
        if let Err(e) = res {
            eprintln!("error: {e}");
        }
    }
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        #[cfg(feature = "gui")]
        {
            return stadia_hid_config::gui::run().map_err(|e| e.to_string());
        }
        #[cfg(not(feature = "gui"))]
        {
            usage();
            return Ok(());
        }
    }
    match args[0].as_str() {
        "interactive" | "menu" => interactive(),
        #[cfg(feature = "ble")]
        "ble-scan" => {
            for line in stadia_hid_config::ble::scan_list()? {
                println!("{line}");
            }
            Ok(())
        }
        #[cfg(feature = "ble")]
        "ble-info" | "ble-get" | "ble-set-profile" | "ble-save" | "ble-reset" | "ble-sdp" => {
            run_ble(&args[0], args)
        }
        "gui" => {
            #[cfg(feature = "gui")]
            {
                stadia_hid_config::gui::run().map_err(|e| e.to_string())
            }
            #[cfg(not(feature = "gui"))]
            {
                Err("rebuild with --features gui".into())
            }
        }
        "hid-list" => {
            let api = hidapi::HidApi::new().map_err(|e| format!("hidapi: {e}"))?;
            for d in api.device_list() {
                if !matches!(d.vendor_id(), 0x18D1 | 0x045E | 0x054C | 0x057E) {
                    continue;
                }
                println!(
                    "{:04X}:{:04X} if={} usage={:04X}/{:04X} product={:?} mfr={:?} serial={:?} path={}",
                    d.vendor_id(),
                    d.product_id(),
                    d.interface_number(),
                    d.usage_page(),
                    d.usage(),
                    d.product_string(),
                    d.manufacturer_string(),
                    d.serial_number(),
                    d.path().to_string_lossy()
                );
            }
            Ok(())
        }
        "hid-dump" => {
            let api = hidapi::HidApi::new().map_err(|e| format!("hidapi: {e}"))?;
            let mut dev = None;
            for d in api.device_list() {
                if d.vendor_id() == 0x18D1
                    && d.product_id() == 0x9400
                    && d.usage_page() == 0xFF00
                    && d.usage() == 0x01
                {
                    dev = Some(d.open_device(&api).map_err(|e| format!("open: {e}"))?);
                    break;
                }
            }
            let dev = dev.ok_or("config HID not found")?;
            let f = stadia_hid_config::protocol::frame(
                args.get(1).and_then(|s| u8::from_str_radix(s.trim_start_matches("0x"), 16).ok()).unwrap_or(0x01),
                &[],
            );
            for i in 0..10 {
                let mut out = vec![0x10u8];
                out.extend_from_slice(&f);
                dev.send_feature_report(&out).map_err(|e| e.to_string())?;
                std::thread::sleep(std::time::Duration::from_millis(10));
                let mut rsp = [0u8; 65];
                rsp[0] = 0x10;
                let n = dev.get_feature_report(&mut rsp).map_err(|e| e.to_string())?;
                let hex: Vec<String> = rsp[..n.min(24)].iter().map(|b| format!("{b:02X}")).collect();
                println!("{i:02}: n={n} {}", hex.join(" "));
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
            Ok(())
        }
        "pad-thread" => {
            use std::sync::atomic::{AtomicBool, Ordering};
            let secs: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(3);
            let stop = std::sync::Arc::new(AtomicBool::new(false));
            let s2 = stop.clone();
            let h = std::thread::spawn(move || {
                let Some(g) = stadia_hid_config::gamepad::open() else {
                    eprintln!("pad-thread: open failed");
                    return;
                };
                eprintln!("pad-thread: opened {}", g.desc);
                let mut n = 0u32;
                while !s2.load(Ordering::Relaxed) {
                    match g.read_state() {
                        Ok(Some(st)) => {
                            n += 1;
                            println!("{n}: {} {}", st.kind, stadia_hid_config::gamepad::values_text(&st));
                        }
                        Ok(None) => eprintln!("pad-thread: idle"),
                        Err(()) => {
                            eprintln!("pad-thread: read error");
                            break;
                        }
                    }
                }
                eprintln!("pad-thread: reports={n}");
            });
            std::thread::sleep(std::time::Duration::from_secs(secs));
            stop.store(true, Ordering::Relaxed);
            let _ = h.join();
            Ok(())
        }
        "pad" => {
            let secs: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10);
            let Some(g) = stadia_hid_config::gamepad::open() else {
                return Err("no gamepad found (HID or XInput)".into());
            };
            println!("reading {} for {secs}s (press buttons / move sticks)...", g.desc);
            let start = std::time::Instant::now();
            let mut prev = stadia_hid_config::gamepad::PadState::default();
            let mut seen = 0u32;
            while start.elapsed().as_secs() < secs {
                match g.read_state() {
                    Ok(Some(state)) => {
                        seen += 1;
                        let changes = stadia_hid_config::gamepad::changed_buttons(&prev, &state);
                        prev = state.clone();
                        println!(
                            "{} | {} | {} | {}",
                            state.kind,
                            stadia_hid_config::gamepad::values_text(&state),
                            stadia_hid_config::gamepad::pressed_names(&state),
                            state.raw
                        );
                        for c in changes {
                            println!("  event: {c}");
                        }
                    }
                    Ok(None) => {}
                    Err(()) => return Err("gamepad read error (disconnected?)".into()),
                }
            }
            println!("reports: {seen}");
            Ok(())
        }
        cmd => {
            let c = Controller::open()?;
            match cmd {
                "info" => {
                    let i = c.info()?;
                    println!("fw {}.{} profile {}/{} nvm_loaded={} usb_xbox={}",
                        i.fw.0, i.fw.1, i.profile, i.profile_count, i.nvm_loaded, i.usb_xbox);
                    Ok(())
                }
                "get" => {
                    let s = c.settings()?;
                    println!("profile={} xbox_ble={} load_rc={}",
                        s.profile, s.xbox_ble, s.load_rc);
                    Ok(())
                }
                "get-raw" => {
                    let r = c.command(OP_GET, &[])?;
                    let hex: Vec<String> = r.payload.iter().map(|b| format!("{b:02X}")).collect();
                    println!("op={:02X} status={} payload={}", r.op, r.status, hex.join(" "));
                    Ok(())
                }
                "bonds" => {
                    let r = c.command(0x70, &[])?;
                    if r.status != 0 {
                        return Err(format!("status {}", r.status));
                    }
                    let p = &r.payload;
                    if p.len() < 23 {
                        return Err("short bond diagnostics".into());
                    }
                    let crc = u32::from_le_bytes([p[6], p[7], p[8], p[9]]);
                    println!(
                        "save_rc={} load_rc={} classic_keys={} ble_bonds={} crc={:08x} nvm_profile={} xbox_ble={} ble_valid=({},{}) bt_base={:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X} base_saved={} dirty_link={} dirty_ble={}",
                        p[0] as i8, p[1] as i8, p[2], p[3], crc, p[10], p[11], p[12], p[13],
                        p[19], p[18], p[17], p[16], p[15], p[14],
                        p[20], p[21], p[22]
                    );
                    Ok(())
                }
                "set-profile" => {
                    let p: u8 = args.get(1).ok_or("usage: set-profile <0..4>")?.parse()
                        .map_err(|_| "profile must be 0..4")?;
                    if p as usize >= PROFILES.len() {
                        return Err("profile must be 0..4".into());
                    }
                    let st = c.set_profile(p)?;
                    println!("profile -> {}: {}", PROFILES[p as usize], status_name(st));
                    Ok(())
                }
                "save" => {
                    let st = c.save()?;
                    println!("save: {}", status_name(st));
                    Ok(())
                }
                "reset" => {
                    let st = c.reset()?;
                    println!("reset: {}", status_name(st));
                    Ok(())
                }
                "sdp" => {
                    let st = c.enter_sdp()?;
                    println!("sdp: {}", if st == 0 { "entering serial download" } else { status_name(st) });
                    Ok(())
                }
                other => Err(format!("unknown command '{other}'")),
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}


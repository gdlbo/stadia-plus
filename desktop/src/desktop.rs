#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    stadia_hid_config::i18n::init();
    match stadia_hid_config::gui::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            show_startup_error(&error.to_string());
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn show_startup_error(error: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            window: *mut std::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            style: u32,
        ) -> i32;
    }

    let text: Vec<u16> = stadia_hid_config::i18n::tf(
        "Stadia Controller could not start.\n\n{}",
        &[&error],
    )
        .encode_utf16()
        .chain([0])
        .collect();
    let title: Vec<u16> = "Stadia Controller".encode_utf16().chain([0]).collect();
    // Both buffers remain valid and NUL-terminated for the duration of the call.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), 0x10) };
}

#[cfg(not(windows))]
fn show_startup_error(error: &str) {
    eprintln!(
        "{}",
        stadia_hid_config::i18n::tf("Stadia Controller could not start: {}", &[&error])
    );
}

// Copyright © SixtyFPS GmbH <info@slint.dev>
// SPDX-License-Identifier: GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0

// SlintAndroidJavaHelper is compiled directly from Kotlin in android/app.
fn main() {
    println!("cargo:rustc-check-cfg=cfg(slint_nightly_test)");
}

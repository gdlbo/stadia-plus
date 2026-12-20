fn main() {
    println!("cargo:rerun-if-changed=ui/app.slint");
    if std::env::var_os("CARGO_FEATURE_GUI").is_some() {
        slint_build::compile("ui/app.slint").expect("slint build failed");
    }
}

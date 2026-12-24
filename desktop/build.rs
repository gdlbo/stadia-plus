fn main() {
    println!("cargo:rustc-env=STADIA_COMMIT={}", commit());
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=locales");
    if std::env::var_os("CARGO_FEATURE_GUI").is_some() {
        let config = slint_build::CompilerConfiguration::new()
            .with_bundled_translations("locales")
            .with_default_translation_context(slint_build::DefaultTranslationContext::None);
        slint_build::compile_with_config("ui/app.slint", config).expect("slint build failed");
    }
}

fn commit() -> String {
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    println!("cargo:rerun-if-changed=../.git/HEAD");
    let sha = std::env::var("GITHUB_SHA").ok().filter(|s| s.len() >= 7).or_else(|| {
        std::process::Command::new("git").args(["rev-parse", "HEAD"]).output().ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    });
    sha.map(|s| s[..7].to_string()).unwrap_or_else(|| "dev".into())
}

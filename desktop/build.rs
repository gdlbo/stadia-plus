fn main() {
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=locales");
    if std::env::var_os("CARGO_FEATURE_GUI").is_some() {
        let config = slint_build::CompilerConfiguration::new()
            .with_bundled_translations("locales")
            .with_default_translation_context(slint_build::DefaultTranslationContext::None);
        slint_build::compile_with_config("ui/app.slint", config).expect("slint build failed");
    }
}

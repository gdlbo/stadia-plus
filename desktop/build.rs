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
    // HEAD alone does not change on commit (it holds the branch name), so
    // watch the ref it points at and packed-refs too. git resolves the
    // paths, which keeps this correct at any depth and in worktrees.
    for path in ["HEAD", "packed-refs"] {
        if let Some(p) = git(&["rev-parse", "--git-path", path]) {
            println!("cargo:rerun-if-changed={p}");
        }
    }
    if let Some(reference) = git(&["symbolic-ref", "-q", "HEAD"]) {
        if let Some(p) = git(&["rev-parse", "--git-path", &reference]) {
            println!("cargo:rerun-if-changed={p}");
        }
    }
    let sha = std::env::var("GITHUB_SHA")
        .ok()
        .filter(|s| s.len() >= 7)
        .or_else(|| {
            std::process::Command::new("git")
                .args(["rev-parse", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        });
    sha.map(|s| s[..7].to_string())
        .unwrap_or_else(|| "dev".into())
}

fn git(args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git").args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

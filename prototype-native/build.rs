fn main() {
    let cfg = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/app.slint", cfg).unwrap();
    // app languages (src/i18n.rs): every i18n/<code>.json is built in
    println!("cargo:rerun-if-changed=i18n");
    let mut packs = String::from("static PACKS: &[(&str, &str)] = &[\n");
    if let Ok(dir) = std::fs::read_dir("i18n") {
        let mut files: Vec<_> = dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        files.sort();
        for p in files {
            let code = p.file_stem().unwrap().to_string_lossy().to_string();
            if code == "en" || code.starts_with('_') {
                continue;
            }
            println!("cargo:rerun-if-changed={}", p.display());
            let abs = std::fs::canonicalize(&p).unwrap();
            packs += &format!("    ({code:?}, include_str!({:?})),\n", abs.display().to_string());
        }
    }
    packs += "];\n";
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("packs.rs"), packs).unwrap();
    // Windows: Echo's icon + version info in the exe (Explorer, taskbar, Properties > Details) - same fields as the
    // Tauri build's EchoClip.exe. An exe without them looks more suspicious to antivirus heuristics.
    println!("cargo:rerun-if-env-changed=ECHO_VERSION");
    println!("cargo:rerun-if-changed=echo.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let ver = std::env::var("ECHO_VERSION").unwrap_or_else(|_| std::env::var("CARGO_PKG_VERSION").unwrap());
        let n: Vec<u64> = ver.split(['.', '-', '+']).take(3).map(|x| x.parse().unwrap_or(0)).collect();
        let packed = (n.first().copied().unwrap_or(0) << 48) | (n.get(1).copied().unwrap_or(0) << 32) | (n.get(2).copied().unwrap_or(0) << 16);
        let mut r = winresource::WindowsResource::new();
        r.set_icon("echo.ico")
            .set("ProductName", "Echo")
            .set("FileDescription", "Echo")
            .set("CompanyName", "Echo")
            .set("LegalCopyright", "© 2026 Echo")
            .set("OriginalFilename", "EchoClip.exe")
            .set("InternalName", "EchoClip")
            .set("FileVersion", &ver)
            .set("ProductVersion", &ver)
            .set_version_info(winresource::VersionInfo::FILEVERSION, packed)
            .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed);
        if let Err(e) = r.compile() {
            // no resource compiler (rc.exe) found: still build, just without the icon / details
            println!("cargo:warning=exe icon / version info skipped: {e}");
        }
    }
}

// Shared by both build scripts. What Windows shows as the details of a file, and the terms inside it,
// come from outside: HSE_COMPANY, HSE_PRODUCT, HSE_ABOUT, HSE_RC (the path of rc.exe) and HSE_TERMS
// (a text file). Without them the files have no details and carry our own LICENSE and NOTICE.

/// The compiled details for the linker, or `None` when nothing is given.
fn file_details() -> Option<String> {
    for name in ["HSE_COMPANY", "HSE_PRODUCT", "HSE_ABOUT", "HSE_RC"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let company = std::env::var("HSE_COMPANY").ok()?;
    let given = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("HSE_COMPANY needs {name}"));
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let numbers = format!("{},0", version.replace('.', ","));
    let values = [
        ("CompanyName", company),
        ("ProductName", given("HSE_PRODUCT")),
        ("FileDescription", given("HSE_ABOUT")),
        ("FileVersion", version.clone()),
        ("ProductVersion", version),
    ];
    let lines: String = values
        .iter()
        .map(|(name, value)| {
            assert!(value.is_ascii() && !value.contains('"'), "{name}: plain letters only");
            format!("VALUE \"{name}\", \"{value}\\0\"\n")
        })
        .collect();
    let text = format!(
        "1 VERSIONINFO\nFILEVERSION {numbers}\nPRODUCTVERSION {numbers}\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\n\
         BLOCK \"040904b0\"\nBEGIN\n{lines}END\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x409, 1200\nEND\nEND\n"
    );
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let (source, result) = (out.join("details.rc"), out.join("details.res"));
    std::fs::write(&source, text).unwrap();
    let done = std::process::Command::new(given("HSE_RC")).arg("/nologo").arg("/fo").arg(&result).arg(&source).status();
    assert!(done.is_ok_and(|status| status.success()), "rc.exe did not work");
    Some(result.display().to_string())
}

/// Names the terms for `include_str!`: our LICENSE and NOTICE in the folder `own`, or the text given
/// from outside. That one stands for both, so it must name everything that is inside.
fn terms(own: &std::path::Path) {
    println!("cargo:rerun-if-env-changed=HSE_TERMS");
    let files = std::env::var_os("HSE_TERMS")
        .map_or_else(|| vec![own.join("LICENSE"), own.join("NOTICE")], |file| vec![file.into()]);
    let texts: Vec<String> = files
        .iter()
        .map(|file: &std::path::PathBuf| {
            println!("cargo:rerun-if-changed={}", file.display());
            std::fs::read_to_string(file).unwrap()
        })
        .collect();
    let all = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("terms.txt");
    std::fs::write(&all, texts.join("\n")).unwrap();
    println!("cargo:rustc-env=HSE_TERMS_PATH={}", all.display());
}

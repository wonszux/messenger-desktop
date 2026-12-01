fn main() {
    println!("cargo:rerun-if-changed=resources");
    let version = std::env::var("CARGO_PKG_VERSION").expect("Cargo package version");
    let numeric = format!("{},0", version.replace('.', ","));
    let resource =
        std::fs::read_to_string("resources/windows.rc").expect("Windows version resource");
    for required in [
        format!("FILEVERSION {numeric}"),
        format!("PRODUCTVERSION {numeric}"),
        format!("\"FileVersion\", \"{version}\""),
        format!("\"ProductVersion\", \"{version}\""),
    ] {
        assert!(
            resource
                .lines()
                .any(|line| line.trim().ends_with(&required)),
            "Cargo and Windows resource versions differ"
        );
    }
    let plist = std::fs::read_to_string("resources/Info.plist").expect("macOS metadata");
    assert!(
        plist.contains(&format!(
            "<key>CFBundleShortVersionString</key><string>{version}</string>"
        )),
        "Cargo and macOS versions differ"
    );
    assert!(
        plist.contains(&format!(
            "<key>CFBundleVersion</key><string>{version}</string>"
        )),
        "Cargo and macOS build versions differ"
    );
    let manifest = std::fs::read_to_string("resources/app.manifest").expect("Windows manifest");
    assert!(
        manifest.contains(&format!("version=\"{version}.0\"")),
        "Cargo and Windows manifest versions differ"
    );
    #[cfg(windows)]
    {
        // MSVC otherwise embeds the link time and a random PDB identifier even
        // in a stripped EXE. Keep identical local release builds comparable.
        if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|target| target == "msvc") {
            println!("cargo:rustc-link-arg=/Brepro");
        }
        embed_resource::compile("resources/windows.rc", embed_resource::NONE)
            .manifest_required()
            .expect("Windows resources must compile");
    }
}

fn main() {
    // Application icon and version resource. Resource id 1 is the icon the window and taskbar use.
    // The release workflow checks that FileDescription and ProductName are exactly "Aspectus".
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/aspectus.rc");
        println!("cargo:rerun-if-changed=assets/aspectus.ico");
        let env = |key: &str| std::env::var(key).unwrap();
        let icon = format!("{}/assets/aspectus.ico", env("CARGO_MANIFEST_DIR")).replace('\\', "/");
        let numbers = format!("{},{},{},0", env("CARGO_PKG_VERSION_MAJOR"), env("CARGO_PKG_VERSION_MINOR"), env("CARGO_PKG_VERSION_PATCH"));
        let version = env("CARGO_PKG_VERSION");
        let template = std::fs::read_to_string("assets/aspectus.rc").unwrap();
        let rc = template
            .replace("@ICON@", &icon)
            .replace("@VERSION_NUMBERS@", &numbers)
            .replace("@VERSION@", &version);
        let out = std::path::Path::new(&env("OUT_DIR")).join("aspectus.rc");
        std::fs::write(&out, rc).unwrap();
        embed_resource::compile(&out, embed_resource::NONE).manifest_optional().unwrap();
    }
}

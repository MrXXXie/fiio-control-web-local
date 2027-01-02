fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/studio.manifest");
    if cfg!(windows) {
        winresource::WindowsResource::new()
            .set_manifest_file("assets/studio.manifest")
            .set("CompanyName", "FIIO Control Studio Local Build")
            .set("OriginalFilename", "FIIO-Control-Studio.exe")
            .set_icon("assets/icon.ico")
            .set("ProductName", "FIIO Control Studio")
            .set("FileDescription", "FIIO Control Studio - K17 PEQ")
            .set(
                "LegalCopyright",
                "Copyright 2026 FIIO Control Studio contributors",
            )
            .compile()
            .unwrap();
    }
}

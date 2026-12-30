fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if cfg!(windows) {
        winresource::WindowsResource::new()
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

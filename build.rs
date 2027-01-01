fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        // Task Manager and the file's Properties window show these.
        res.set("ProductName", "DXMproject");
        res.set("FileDescription", "DXMproject");
        res.set("OriginalFilename", "DXMproject.exe");
        res.set("LegalCopyright", "GPL-3.0. Based on RustBlox by gothssmy-design.");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Failed to embed Windows icon: {e}");
        }
    }
}

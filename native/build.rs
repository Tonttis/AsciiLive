fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    #[cfg(windows)]
    { let mut r = winresource::WindowsResource::new(); r.set_icon("../src/AsciiLive/app.ico").set_manifest_file("app.manifest").set("ProductName", "ascii live").set("FileDescription", "ascii live (Rust)"); r.compile().unwrap(); }
}

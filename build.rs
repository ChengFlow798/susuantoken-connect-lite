fn main() {
    let mut res = winresource::WindowsResource::new();
    res.set_icon("resources/icon.ico")
        .set("ProductName", "速算通 一键接入")
        .set("FileDescription", "速算通 一键接入")
        .set("CompanyName", "SoloAPI")
        .set("LegalCopyright", "SoloAPI. Portions MIT (cc-switch, LoongPort).")
        .set("OriginalFilename", "SusuanToken-Connect.exe");
    if let Err(e) = res.compile() {
        println!("cargo:warning=resource compile skipped: {e}");
    }
    println!("cargo:rerun-if-changed=resources/icon.ico");
}

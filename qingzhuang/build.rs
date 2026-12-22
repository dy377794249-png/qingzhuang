fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    res.set_language(0x0804);
    res.set("FileDescription", "轻装 · 软件管家");
    res.set("ProductName", "轻装");
    res.set("FileVersion", "0.1.0");
    res.set("ProductVersion", "0.1.0");
    res.set("LegalCopyright", "Rust · egui · 单文件绿色版");
    if let Err(e) = res.compile() {
        println!("cargo:warning=嵌入 Windows 资源失败：{e}");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // 交叉检查（Linux 主机编译 Windows 目标）时资源编译器不一定存在，跳过图标嵌入。
    if !cfg!(target_os = "windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    res.set_language(0x0804);
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    res.set("FileDescription", "轻装 · 软件管家");
    res.set("ProductName", "轻装");
    res.set("FileVersion", &version);
    res.set("ProductVersion", &version);
    res.set("LegalCopyright", "Rust · egui · 单文件绿色版");
    if let Err(e) = res.compile() {
        println!("cargo:warning=嵌入 Windows 资源失败：{e}");
    }
}

fn main() -> std::io::Result<()> {
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let icon = "packaging/windows/buddy.ico";
        println!("cargo:rerun-if-changed={icon}");
        winresource::WindowsResource::new()
            .set_icon(icon)
            .set("ProductName", "Ravenswatch Buddy")
            .set("FileDescription", "Ravenswatch Buddy")
            .compile_for(env!("CARGO_PKG_NAME"))?;
    }
    Ok(())
}

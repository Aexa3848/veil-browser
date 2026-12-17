fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/veil.ico");
        tauri_winres::WindowsResource::new()
            .set("ProductName", "Veil Browser")
            .set("FileDescription", "Veil Browser")
            .set_icon_with_id("assets/veil.ico", "101")
            .compile()
            .expect("Failed to embed the Veil Browser icon");
    }
}

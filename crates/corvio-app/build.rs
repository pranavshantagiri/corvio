fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    // The icon Explorer and the taskbar show for the program file.
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "Corvio")
        .set("FileDescription", "Corvio")
        .compile()
        .expect("the icon goes into the program");
}

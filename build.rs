fn main() {
    println!("cargo:rerun-if-changed=ui/orbita.ico");
    winresource::WindowsResource::new()
        .set_icon("ui/orbita.ico")
        .set("FileDescription", "Orbita — обмен файлами")
        .set("ProductName", "Orbita")
        .set("InternalName", "Orbita")
        .set("OriginalFilename", "Orbita.exe")
        .compile()
        .unwrap();
}

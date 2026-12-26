fn main() {
    println!("cargo:rerun-if-changed=ui/orbit.ico");
    winresource::WindowsResource::new()
        .set_icon("ui/orbit.ico")
        .set("FileDescription", "Orbit — обмен файлами")
        .set("ProductName", "Orbit")
        .compile()
        .unwrap();
}

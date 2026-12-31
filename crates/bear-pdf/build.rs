//! Puts the program's icon into the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/bear-pdf.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("../../packaging/bear-pdf.ico");
    resource.set("ProductName", "Bear PDF");
    resource.set("FileDescription", "Bear PDF");
    if let Err(e) = resource.compile() {
        println!("cargo:warning=the program icon was not added: {e}");
    }
}

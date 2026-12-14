#[cfg(windows)]
fn main() {
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../packaging/icons/weave.ico");
    res.set("ProductName", "Weave");
    res.set("FileDescription", "Weave PDF Workbench");
    res.set("LegalCopyright", "Webhook Studios");
    res.compile().expect("embed Windows application icon");
}

#[cfg(not(windows))]
fn main() {}

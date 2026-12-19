fn main() {
    slint_build::compile("ui/widgets.slint").unwrap();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("ProductName", "CRM widgets");
        res.set("FileDescription", "CRM widgets");
        res.compile().expect("Windows resources (icon)");
    }
}

fn main() {
    slint_build::compile("ui/widgets.slint").unwrap();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        // Menu icons, loaded by id in tray.rs (keep these numbers in step with MENU_ICONS there).
        for (id, name) in [("2", "arrow_sync"), ("3", "open"), ("4", "grid"), ("5", "settings"), ("6", "sign_out")] {
            res.set_icon_with_id(&format!("assets/menu/{name}.ico"), id);
        }
        res.set("ProductName", "CRM widgets");
        res.set("FileDescription", "CRM widgets");
        res.compile().expect("Windows resources (icon)");
    }
}

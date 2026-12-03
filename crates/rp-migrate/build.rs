//! Embeds the Rusty Popper icon and version details in vpx-migrate.exe (Windows only).

fn main() {
    println!("cargo:rerun-if-changed=../rp-app/assets/rusty-popper.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../rp-app/assets/rusty-popper.ico")
            .set("ProductName", "VPX 10.9 Table Migrator")
            .set(
                "FileDescription",
                "Moves Popper VPX tables into the VPX 10.9 folder-per-table layout",
            )
            .set("CompanyName", "Rusty Popper")
            .set(
                "LegalCopyright",
                "Copyright (c) 2026 The Rusty Popper contributors (MIT OR Apache-2.0)",
            );
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the icon: {e}");
        }
    }
}

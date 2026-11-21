//! Иконка и версия в Windows-бинарнике.
//!
//! На Linux/macOS сборка ничего не делает. При кросс-компиляции под Windows
//! нужен `x86_64-w64-mingw32-windres` (идёт с mingw-w64).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/icon-pc.ico");

    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target != "windows" {
        return;
    }

    let icon = std::path::Path::new("../../assets/icon-pc.ico");
    if !icon.exists() {
        println!("cargo:warning=assets/icon-pc.ico не найден — exe без иконки");
        return;
    }

    let mut res = match winresource::WindowsResource::new() {
        mut r => {
            r.set_icon(icon.to_str().unwrap_or("assets/icon-pc.ico"));
            r.set("ProductName", "wallgen");
            r.set("FileDescription", "wallgen — генератор обоев");
            r.set("LegalCopyright", "MIT");
            r
        }
    };

    if let Err(e) = res.compile() {
        println!("cargo:warning=не удалось вшить иконку в exe: {e}");
    }
}

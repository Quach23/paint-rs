//! Сборка: подключаем папку с импорт-библиотеками Windows для тулчейна
//! x86_64-pc-windows-gnullvm (см. tools/gen_import_libs.ps1).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=vendor/windows-import-libs");

    let target = std::env::var("TARGET").unwrap_or_default();
    if target == "x86_64-pc-windows-gnullvm" {
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
        let libs = std::path::Path::new(&manifest_dir).join("vendor/windows-import-libs");
        if libs.is_dir() {
            println!("cargo:rustc-link-search=native={}", libs.display());
        }
    }
}

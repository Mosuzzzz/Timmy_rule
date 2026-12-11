//! A Python extension module on macOS leaves the interpreter's symbols to be
//! found at load time (the same flags as pyo3-build-config's
//! `add_extension_module_link_args`).
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-cdylib-link-arg=-undefined");
        println!("cargo:rustc-cdylib-link-arg=dynamic_lookup");
    }
}

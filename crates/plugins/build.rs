//! Compiles the crash guard around calls into plugins (`src/guard.c`, structured exception
//! handling) for Windows MSVC builds and sets `cfg(guarded)`. Elsewhere, or without a C compiler,
//! plugin calls are made directly.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(guarded)");
    println!("cargo:rerun-if-changed=src/guard.c");
    let windows_msvc =
        std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") && std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc");
    if !windows_msvc {
        return;
    }
    match cc::Build::new().file("src/guard.c").try_compile("jam_plugin_guard") {
        Ok(()) => println!("cargo::rustc-cfg=guarded"),
        Err(e) => println!("cargo:warning=no C compiler for the plugin crash guard ({e}): a plugin that crashes takes the app with it"),
    }
}

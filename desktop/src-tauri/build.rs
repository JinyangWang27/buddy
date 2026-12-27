fn main() {
    #[cfg(target_os = "linux")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux")
        && let Err(e) = pkg_config::Config::new()
            .atleast_version("0.6")
            .probe("gtk-layer-shell-0")
    {
        panic!("gtk-layer-shell and its headers are needed on Linux: {e}");
    }
    tauri_build::build();
}

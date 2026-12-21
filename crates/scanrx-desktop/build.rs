//! Tauri's build step: reads `tauri.conf.json`, embeds the icons and the
//! (tiny) opening page. As photoRx's.
//!
//! The app's own commands are declared here (an "app manifest"), which
//! gives each an `allow-NAME` permission: the server's pages, a remote
//! origin to Tauri, may call only what their capability names.
fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "keep_running",
            "set_keep_running",
            "launch_file",
        ]),
    ))
    .expect("tauri build step");
}

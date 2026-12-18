fn main() {
    const COMMANDS: &[&str] = &[
        "list_disks",
        "restart_elevated",
        "choose_folder",
        "scan",
        "cancel_scan",
        "read_directory",
        "reveal",
        "recycle",
        "close_scan",
        "ai_config", "ai_save", "ai_test", "ai_clear", "ai_identify",
    ];
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("could not generate Fangcun application manifest");
}

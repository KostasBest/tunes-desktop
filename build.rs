fn main() {
    // Register our own commands so capabilities can grant them individually
    // (Apple's page may only call player_state and nav_state, see capabilities/player.json).
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "player_state",
            "nav_state",
            "get_state",
            "player_cmd",
            "sleep_menu",
        ]),
    ))
    .expect("tauri-build failed");
}

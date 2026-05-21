mod commands;
mod ipc;

use commands::AppState;

/// Runs the Tauri application. Shared by the desktop binary and the mobile
/// entry point so both targets register the same commands and state.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::open_file,
            commands::get_children,
            commands::get_value,
            commands::search,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

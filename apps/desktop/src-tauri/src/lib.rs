mod commands;
mod config;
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
            commands::child_position,
            commands::get_value,
            commands::search,
            commands::derive_schema,
            commands::get_session,
            commands::set_primary_display_key,
            commands::set_hidden_fields,
            commands::set_preview_fields,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

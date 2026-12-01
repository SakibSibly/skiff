#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod interaction;

fn main() {
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("skiff {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    tauri::Builder::default()
        .manage(commands::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::session_open,
            commands::session_write,
            commands::session_resize,
            commands::session_close,
            commands::session_ack,
            commands::hostkey_respond,
            commands::kbd_respond,
            commands::secret_set,
            commands::secret_delete,
            commands::secret_exists,
        ])
        .run(tauri::generate_context!())
        .expect("error while running skiff");
}

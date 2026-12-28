#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod interaction;

fn main() {
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("skiff {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .manage(commands::AppState::new().unwrap_or_else(|e| {
            eprintln!("skiff: cannot open the host database: {e}");
            std::process::exit(1);
        }))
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
            commands::secret_get,
            commands::hosts_list,
            commands::host_get,
            commands::host_create,
            commands::host_update,
            commands::host_delete,
            commands::host_duplicate,
            commands::groups_list,
            commands::group_create,
            commands::group_rename,
            commands::group_delete,
            commands::group_move,
            commands::hosts_set_group,
            commands::session_detect_os,
            commands::ssh_config_import,
            commands::settings_get,
            commands::settings_set,
            commands::sftp_open,
            commands::sftp_close,
            commands::sftp_list,
            commands::sftp_stat,
            commands::sftp_mkdir,
            commands::sftp_rename,
            commands::sftp_delete,
            commands::sftp_chmod,
            commands::sftp_upload,
            commands::sftp_download,
            commands::transfer_cancel,
            commands::transfer_resolve,
        ])
        .run(tauri::generate_context!())
        .expect("error while running skiff");
}

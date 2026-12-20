/// Phase 1 spike command: proves frontend <-> Rust IPC works.
/// Real commands (send_request, storage, ...) arrive in phase 2+.
#[tauri::command]
fn ping() -> String {
    format!(
        "pong from Rust (os={}, arch={})",
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![ping])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

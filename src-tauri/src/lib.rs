mod http_client;
mod models;
mod storage;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            storage::list_requests,
            storage::load_request,
            storage::save_request,
            storage::delete_request,
            storage::load_scratch,
            storage::save_scratch,
            storage::clear_scratch,
            http_client::send_request,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

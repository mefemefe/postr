mod curl;
mod http_client;
mod models;
mod storage;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(http_client::InFlightSends::default())
        .invoke_handler(tauri::generate_handler![
            storage::list_requests,
            storage::load_request,
            storage::save_request,
            storage::delete_request,
            storage::load_scratch,
            storage::save_scratch,
            storage::clear_scratch,
            storage::load_variables,
            storage::save_variables,
            storage::load_history,
            storage::append_history,
            storage::clear_history,
            curl::parse_curl,
            curl::generate_curl,
            http_client::send_request,
            http_client::cancel_send,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

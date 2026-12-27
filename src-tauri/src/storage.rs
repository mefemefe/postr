use std::path::{Path, PathBuf};

use serde::{Serialize, de::DeserializeOwned};
use tauri::{AppHandle, Manager};

use crate::models::{ApiRequest, RequestSummary};

fn app_data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("could not find app data directory: {e}"))
}

fn requests_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app_data_dir(app)?.join("requests"))
}

fn scratch_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app_data_dir(app)?.join("scratch.json"))
}

/// Ids become filenames, so they must never contain path separators.
fn checked_request_filename(id: &str) -> Result<String, String> {
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err(format!("invalid request id: {id:?}"));
    }
    Ok(format!("{id}.json"))
}

fn request_path(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    Ok(requests_dir(app)?.join(checked_request_filename(id)?))
}

/// Write via a temp file + rename so a crash mid-save can't corrupt a request.
fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let dir = path.parent().ok_or("path has no parent directory")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let tmp_path = path.with_extension("json.tmp");
    let text =
        serde_json::to_string_pretty(value).map_err(|e| format!("could not serialize: {e}"))?;
    std::fs::write(&tmp_path, text)
        .map_err(|e| format!("could not write {}: {e}", tmp_path.display()))?;
    std::fs::rename(&tmp_path, path).map_err(|e| format!("could not save {}: {e}", path.display()))
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let value = serde_json::from_str(&text)
        .map_err(|e| format!("could not parse {}: {e}", path.display()))?;
    Ok(Some(value))
}

#[tauri::command]
pub fn list_requests(app: AppHandle) -> Result<Vec<RequestSummary>, String> {
    let dir = requests_dir(&app)?;
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut summaries = Vec::new();
    let entries =
        std::fs::read_dir(&dir).map_err(|e| format!("could not list {}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        if entry.path().extension().is_some_and(|ext| ext == "json") {
            match read_json::<ApiRequest>(&entry.path()) {
                Ok(Some(request)) => summaries.push(RequestSummary {
                    id: request.id,
                    name: request.name,
                    method: request.method,
                    url: request.url,
                }),
                // A corrupt file shouldn't take the whole list down with it.
                Ok(None) => {}
                Err(e) => eprintln!(
                    "skipping unreadable request file {}: {e}",
                    entry.path().display()
                ),
            }
        }
    }
    summaries.sort_by_key(|s| s.name.to_lowercase());
    Ok(summaries)
}

#[tauri::command]
pub fn load_request(app: AppHandle, id: String) -> Result<ApiRequest, String> {
    let path = request_path(&app, &id)?;
    read_json(&path)?.ok_or_else(|| format!("no saved request with id {id}"))
}

#[tauri::command]
pub fn save_request(app: AppHandle, request: ApiRequest) -> Result<(), String> {
    write_json_atomic(&request_path(&app, &request.id)?, &request)
}

#[tauri::command]
pub fn delete_request(app: AppHandle, id: String) -> Result<(), String> {
    let path = request_path(&app, &id)?;
    if path.exists() {
        std::fs::remove_file(&path)
            .map_err(|e| format!("could not delete {}: {e}", path.display()))?;
    }
    Ok(())
}

#[tauri::command]
pub fn load_scratch(app: AppHandle) -> Result<Option<ApiRequest>, String> {
    read_json(&scratch_path(&app)?)
}

#[tauri::command]
pub fn save_scratch(app: AppHandle, request: ApiRequest) -> Result<(), String> {
    write_json_atomic(&scratch_path(&app)?, &request)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_then_read_round_trips() {
        let request = ApiRequest {
            id: "roundtrip-id".to_string(),
            name: "Round trip".to_string(),
            url: "https://example.com".to_string(),
            ..Default::default()
        };
        let path =
            std::env::temp_dir().join(format!("postr-storage-test-{}.json", std::process::id()));

        write_json_atomic(&path, &request).unwrap();
        let loaded: ApiRequest = read_json(&path).unwrap().unwrap();
        assert_eq!(loaded.name, "Round trip");
        assert_eq!(loaded.url, "https://example.com");
        // The temp file must not linger after the rename.
        assert!(!path.with_extension("json.tmp").exists());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn request_filename_rejects_path_traversal() {
        assert_eq!(
            checked_request_filename("550e8400-e29b-41d4-a716-446655440000").unwrap(),
            "550e8400-e29b-41d4-a716-446655440000.json"
        );
        assert!(checked_request_filename("../evil").is_err());
        assert!(checked_request_filename("a/b").is_err());
        assert!(checked_request_filename("").is_err());
    }
}

#[tauri::command]
pub fn clear_scratch(app: AppHandle) -> Result<(), String> {
    let path = scratch_path(&app)?;
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("could not clear scratch request: {e}"))?;
    }
    Ok(())
}

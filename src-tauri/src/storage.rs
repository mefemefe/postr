use std::path::{Path, PathBuf};

use serde::{Serialize, de::DeserializeOwned};
use tauri::{AppHandle, Manager};

use crate::models::{ApiRequest, HistoryEntry, RequestSummary, Variable};

// --- Paths ---------------------------------------------------------------
// The AppHandle helpers below answer one question: "where on disk?". All
// filesystem logic lives underneath as plain `&Path` functions so tests can
// point it at a throwaway directory instead of booting a Tauri app.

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

fn variables_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app_data_dir(app)?.join("variables.json"))
}

fn history_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app_data_dir(app)?.join("history.json"))
}

/// Ids become filenames, so they must never contain path separators.
fn checked_request_filename(id: &str) -> Result<String, String> {
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err(format!("invalid request id: {id:?}"));
    }
    Ok(format!("{id}.json"))
}

/// A saved request's file: `<requests dir>/<id>.json`, with the id checked.
fn request_file(dir: &Path, id: &str) -> Result<PathBuf, String> {
    Ok(dir.join(checked_request_filename(id)?))
}

// --- JSON primitives ------------------------------------------------------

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

// --- Storage logic --------------------------------------------------------
// Plain functions over paths; the Tauri commands below only resolve a path
// and delegate here.

fn list_requests_at(dir: &Path) -> Result<Vec<RequestSummary>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut summaries = Vec::new();
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("could not list {}: {e}", dir.display()))?;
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

fn load_request_at(dir: &Path, id: &str) -> Result<ApiRequest, String> {
    let maybe = read_json(&request_file(dir, id)?)?;
    maybe.ok_or_else(|| format!("no saved request with id {id}"))
}

fn save_request_at(dir: &Path, request: &ApiRequest) -> Result<(), String> {
    write_json_atomic(&request_file(dir, &request.id)?, request)
}

fn delete_request_at(dir: &Path, id: &str) -> Result<(), String> {
    let path = request_file(dir, id)?;
    if path.exists() {
        std::fs::remove_file(&path)
            .map_err(|e| format!("could not delete {}: {e}", path.display()))?;
    }
    Ok(())
}

fn load_variables_at(path: &Path) -> Result<Vec<Variable>, String> {
    Ok(read_json(path)?.unwrap_or_default())
}

/// Remove a file when it's there; a missing file is success (fresh install
/// or already cleared).
fn clear_file(path: &Path, what: &str) -> Result<(), String> {
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| format!("could not clear {what}: {e}"))?;
    }
    Ok(())
}

/// History is capped so the file stays a scratchpad, not an archive.
const MAX_HISTORY_ENTRIES: usize = 200;

/// Newest-first insert with cap, and binary bodies stripped: history keeps
/// response metadata/text, never the (potentially huge) binary payload --
/// the "binary, not stored" state is inferable from size + no body fields.
fn insert_history_entry(
    mut history: Vec<HistoryEntry>,
    mut entry: HistoryEntry,
) -> Vec<HistoryEntry> {
    entry.response.body_base64 = None;
    history.insert(0, entry);
    history.truncate(MAX_HISTORY_ENTRIES);
    history
}

fn load_history_lenient(path: &Path) -> Vec<HistoryEntry> {
    // History is disposable by design: a corrupt file resets to empty
    // rather than bricking sends or the history view.
    match read_json(path) {
        Ok(Some(history)) => history,
        Ok(None) => Vec::new(),
        Err(e) => {
            eprintln!("history.json unreadable, starting fresh: {e}");
            Vec::new()
        }
    }
}

fn append_history_at(path: &Path, entry: HistoryEntry) -> Result<(), String> {
    let history = insert_history_entry(load_history_lenient(path), entry);
    write_json_atomic(path, &history)
}

// --- Tauri commands -------------------------------------------------------
// Thin wrappers: resolve the path from the AppHandle, delegate to the
// pure functions above.

#[tauri::command]
pub fn list_requests(app: AppHandle) -> Result<Vec<RequestSummary>, String> {
    list_requests_at(&requests_dir(&app)?)
}

#[tauri::command]
pub fn load_request(app: AppHandle, id: String) -> Result<ApiRequest, String> {
    load_request_at(&requests_dir(&app)?, &id)
}

#[tauri::command]
pub fn save_request(app: AppHandle, request: ApiRequest) -> Result<(), String> {
    save_request_at(&requests_dir(&app)?, &request)
}

#[tauri::command]
pub fn delete_request(app: AppHandle, id: String) -> Result<(), String> {
    delete_request_at(&requests_dir(&app)?, &id)
}

#[tauri::command]
pub fn load_scratch(app: AppHandle) -> Result<Option<ApiRequest>, String> {
    read_json(&scratch_path(&app)?)
}

#[tauri::command]
pub fn save_scratch(app: AppHandle, request: ApiRequest) -> Result<(), String> {
    write_json_atomic(&scratch_path(&app)?, &request)
}

#[tauri::command]
pub fn clear_scratch(app: AppHandle) -> Result<(), String> {
    clear_file(&scratch_path(&app)?, "scratch request")
}

#[tauri::command]
pub fn load_variables(app: AppHandle) -> Result<Vec<Variable>, String> {
    load_variables_at(&variables_path(&app)?)
}

#[tauri::command]
pub fn save_variables(app: AppHandle, variables: Vec<Variable>) -> Result<(), String> {
    write_json_atomic(&variables_path(&app)?, &variables)
}

#[tauri::command]
pub fn load_history(app: AppHandle) -> Result<Vec<HistoryEntry>, String> {
    Ok(load_history_lenient(&history_path(&app)?))
}

#[tauri::command]
pub fn append_history(app: AppHandle, entry: HistoryEntry) -> Result<(), String> {
    append_history_at(&history_path(&app)?, entry)
}

#[tauri::command]
pub fn clear_history(app: AppHandle) -> Result<(), String> {
    clear_file(&history_path(&app)?, "history")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn sample_request(id: &str, name: &str, method: &str, url: &str) -> ApiRequest {
        ApiRequest {
            id: id.to_string(),
            name: name.to_string(),
            method: method.to_string(),
            url: url.to_string(),
            ..Default::default()
        }
    }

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
        // Windows separators and parent references are rejected too.
        assert!(checked_request_filename("a\\b").is_err());
        assert!(checked_request_filename("..").is_err());
    }

    /// The lenient history loader falls back to empty on unreadable files;
    /// the underlying `read_json` contract (missing -> None, corrupt -> Err)
    /// is what makes that possible, so pin it here without an AppHandle.
    #[test]
    fn read_json_distinguishes_missing_from_corrupt() {
        let dir = std::env::temp_dir().join(format!("postr-read-json-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = dir.join("nope.json");
        assert!(read_json::<Vec<HistoryEntry>>(&missing).unwrap().is_none());

        let corrupt = dir.join("corrupt.json");
        std::fs::write(&corrupt, "{ not json").unwrap();
        assert!(read_json::<Vec<HistoryEntry>>(&corrupt).is_err());

        std::fs::remove_dir_all(&dir).ok();
    }

    /// Atomic writes must create missing parent directories (variables.json /
    /// history.json live directly in the app-data dir, but the requests/
    /// subdir may not exist yet on a fresh install).
    #[test]
    fn atomic_write_creates_missing_parent_dirs() {
        let dir = std::env::temp_dir().join(format!("postr-atomic-{}", std::process::id()));
        let path = dir.join("nested").join("deep").join("variables.json");
        std::fs::remove_dir_all(&dir).ok();

        let variables = vec![Variable {
            key: "baseUrl".to_string(),
            value: "https://x.dev".to_string(),
            secret: false,
        }];
        write_json_atomic(&path, &variables).unwrap();

        let loaded: Vec<Variable> = read_json(&path).unwrap().unwrap();
        assert_eq!(loaded[0].key, "baseUrl");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn request_round_trips_through_disk() {
        let dir = tempdir().unwrap();
        let request = sample_request("abc-123", "Round trip", "GET", "https://example.com");

        save_request_at(dir.path(), &request).unwrap();
        let loaded = load_request_at(dir.path(), "abc-123").unwrap();

        assert_eq!(loaded.name, "Round trip");
        assert_eq!(loaded.url, "https://example.com");
        assert_eq!(loaded.method, "GET");
    }

    #[test]
    fn save_rejects_traversal_ids_before_touching_disk() {
        let dir = tempdir().unwrap();
        let evil = sample_request("../evil", "Evil", "GET", "https://x.dev");

        let err = save_request_at(dir.path(), &evil).err().unwrap();
        assert!(err.contains("invalid request id"), "{err}");
        // Nothing was written, anywhere.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn load_distinguishes_missing_from_malformed_ids() {
        let dir = tempdir().unwrap();

        let missing = load_request_at(dir.path(), "nope").err().unwrap();
        assert!(
            missing.contains("no saved request with id nope"),
            "{missing}"
        );

        let malformed = load_request_at(dir.path(), "a/b").err().unwrap();
        assert!(malformed.contains("invalid request id"), "{malformed}");
    }

    #[test]
    fn delete_removes_saved_requests_and_tolerates_missing_ones() {
        let dir = tempdir().unwrap();
        save_request_at(
            dir.path(),
            &sample_request("gone", "Gone", "GET", "https://x.dev"),
        )
        .unwrap();

        delete_request_at(dir.path(), "gone").unwrap();
        assert!(load_request_at(dir.path(), "gone").is_err());
        // Deleting something that isn't there is not an error.
        delete_request_at(dir.path(), "gone").unwrap();
    }

    #[test]
    fn listing_skips_corrupt_files_and_sorts_case_insensitively() {
        let dir = tempdir().unwrap();

        // A directory that doesn't exist is just an empty list.
        let missing = dir.path().join("nope");
        assert!(list_requests_at(&missing).unwrap().is_empty());

        let beta = sample_request("b", "beta", "GET", "https://b.dev");
        let alpha = sample_request("a", "Alpha", "POST", "https://a.dev");
        std::fs::write(
            dir.path().join("b.json"),
            serde_json::to_string(&beta).unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.path().join("a.json"),
            serde_json::to_string(&alpha).unwrap(),
        )
        .unwrap();
        std::fs::write(dir.path().join("c.json"), "{ not json").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "ignore me").unwrap();

        let summaries = list_requests_at(dir.path()).unwrap();
        let names: Vec<&str> = summaries.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "beta"]);
        assert_eq!(summaries[0].method, "POST");
        assert_eq!(summaries[0].url, "https://a.dev");
    }

    #[test]
    fn variables_default_to_empty_and_round_trip() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("variables.json");

        // No file yet: an empty list, not an error.
        assert!(load_variables_at(&path).unwrap().is_empty());

        let variables = vec![Variable {
            key: "baseUrl".to_string(),
            value: "https://x.dev".to_string(),
            secret: false,
        }];
        write_json_atomic(&path, &variables).unwrap();

        let loaded = load_variables_at(&path).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].key, "baseUrl");
    }

    #[test]
    fn clear_file_removes_existing_files_and_tolerates_missing_ones() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("scratch.json");

        std::fs::write(&path, "{}").unwrap();
        clear_file(&path, "scratch request").unwrap();
        assert!(!path.exists());

        // Already gone: still not an error.
        clear_file(&path, "scratch request").unwrap();
    }
}

#[cfg(test)]
mod history_tests {
    use super::*;
    use tempfile::tempdir;

    fn dummy_entry(id: &str, body_base64: Option<String>) -> HistoryEntry {
        HistoryEntry {
            id: id.to_string(),
            timestamp_ms: 1,
            request: ApiRequest::default(),
            response: crate::models::ResponseData {
                status: 200,
                headers: Vec::new(),
                duration_ms: 1,
                size_bytes: 3,
                body_text: None,
                body_base64,
                content_type: None,
                too_large: false,
            },
        }
    }

    #[test]
    fn new_entries_go_first_and_binary_bodies_are_stripped() {
        let history = insert_history_entry(
            vec![dummy_entry("old", None)],
            dummy_entry("new", Some("aGVsbG8=".to_string())),
        );
        assert_eq!(history[0].id, "new");
        assert_eq!(history[1].id, "old");
        assert_eq!(history[0].response.body_base64, None);
    }

    #[test]
    fn history_is_capped_at_200_entries() {
        let mut history = Vec::new();
        for i in 0..205 {
            history = insert_history_entry(history, dummy_entry(&i.to_string(), None));
        }
        assert_eq!(history.len(), 200);
        assert_eq!(history[0].id, "204");
        assert_eq!(history[199].id, "5");
    }

    #[test]
    fn append_persists_newest_first_across_appends() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("history.json");

        append_history_at(&path, dummy_entry("first", None)).unwrap();
        append_history_at(&path, dummy_entry("second", None)).unwrap();

        let history: Vec<HistoryEntry> = read_json(&path).unwrap().unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].id, "second");
        assert_eq!(history[1].id, "first");
    }

    #[test]
    fn append_strips_binary_bodies_and_survives_corrupt_files() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("history.json");
        // History is disposable: a corrupt file must not brick the append.
        std::fs::write(&path, "{ not json").unwrap();

        append_history_at(&path, dummy_entry("fresh", Some("aGVsbG8=".to_string()))).unwrap();

        let history: Vec<HistoryEntry> = read_json(&path).unwrap().unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, "fresh");
        // The binary payload was stripped on the way to disk.
        assert_eq!(history[0].response.body_base64, None);
    }
}

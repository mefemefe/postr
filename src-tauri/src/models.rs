use serde::{Deserialize, Serialize};

/// One key/value row (query param, header, or form field).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KvEntry {
    pub key: String,
    pub value: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

impl Default for KvEntry {
    fn default() -> Self {
        Self {
            key: String::new(),
            value: String::new(),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BodyKind {
    #[default]
    None,
    Json,
    Raw,
    Form,
    Multipart,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MultipartField {
    pub key: String,
    pub value: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub is_file: bool,
    #[serde(default)]
    pub file_name: String,
    /// File contents, base64-encoded by the frontend (webviews can't give Rust a path).
    #[serde(default)]
    pub content_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RequestBody {
    #[serde(default)]
    pub kind: BodyKind,
    /// JSON / raw text payload.
    #[serde(default)]
    pub content: String,
    /// Form-urlencoded fields.
    #[serde(default)]
    pub fields: Vec<KvEntry>,
    /// Multipart fields (text and file parts).
    #[serde(default)]
    pub multipart_fields: Vec<MultipartField>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AuthKind {
    #[default]
    None,
    Bearer,
    Basic,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RequestAuth {
    #[serde(default)]
    pub kind: AuthKind,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
}

/// A saved (or scratch) request definition. One `requests/<id>.json` file each.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiRequest {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub params: Vec<KvEntry>,
    #[serde(default)]
    pub headers: Vec<KvEntry>,
    #[serde(default)]
    pub body: RequestBody,
    #[serde(default)]
    pub auth: RequestAuth,
}

impl Default for ApiRequest {
    fn default() -> Self {
        Self {
            version: 1,
            id: String::new(),
            name: String::new(),
            method: "GET".to_string(),
            url: String::new(),
            params: Vec::new(),
            headers: Vec::new(),
            body: RequestBody::default(),
            auth: RequestAuth::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Svelte frontend owns this JSON shape; if a rename breaks it, every
    /// saved request breaks. Pin the wire format here.
    #[test]
    fn request_json_uses_camel_case_and_lowercase_kinds() {
        let parsed: ApiRequest = serde_json::from_str(
            r#"{
                "version": 1,
                "id": "abc-123",
                "name": "Create widget",
                "method": "POST",
                "url": "https://api.example.com/widgets",
                "params": [{"key": "dryRun", "value": "true", "enabled": true}],
                "headers": [],
                "body": {"kind": "json", "content": "{}", "fields": [], "multipartFields": []},
                "auth": {"kind": "bearer", "token": "t", "username": "", "password": ""}
            }"#,
        )
        .unwrap();

        assert_eq!(parsed.id, "abc-123");
        assert_eq!(parsed.params[0].key, "dryRun");
        assert_eq!(parsed.body.kind, BodyKind::Json);
        assert_eq!(parsed.auth.kind, AuthKind::Bearer);

        let serialized = serde_json::to_string(&parsed).unwrap();
        assert!(serialized.contains("\"multipartFields\""), "{serialized}");
        assert!(serialized.contains("\"kind\":\"json\""), "{serialized}");
        assert!(serialized.contains("\"kind\":\"bearer\""), "{serialized}");
    }
}

/// Sidebar row: enough to list a request without loading its body.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestSummary {
    pub id: String,
    pub name: String,
    pub method: String,
    pub url: String,
}

/// What the frontend shows after a send. Binary bodies travel base64;
/// bodies over the preview cap are represented by `too_large` instead.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseData {
    pub status: u16,
    pub headers: Vec<KvEntry>,
    pub duration_ms: u64,
    pub size_bytes: u64,
    pub body_text: Option<String>,
    pub body_base64: Option<String>,
    pub content_type: Option<String>,
    pub too_large: bool,
}

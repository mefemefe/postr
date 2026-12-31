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

/// Sidebar row: enough to list a request without loading its body.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestSummary {
    pub id: String,
    pub name: String,
    pub method: String,
    pub url: String,
}

/// One `{{variable}}` substitution entry (flat list, no environments).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Variable {
    pub key: String,
    pub value: String,
    /// Visual-only flag: the frontend masks secret values on screen.
    /// It is not encryption — the value is still stored in plaintext.
    #[serde(default)]
    pub secret: bool,
}

/// What the frontend shows after a send. Binary bodies travel base64;
/// bodies over the preview cap are represented by `too_large` instead.
#[derive(Debug, Clone, Serialize, Deserialize)]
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

/// One sent request plus what came back, as kept in history.json.
/// The request is the *unsubstituted* definition (with `{{variables}}`),
/// so re-sending from history resolves against current variable values.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub timestamp_ms: u64,
    pub request: ApiRequest,
    pub response: ResponseData,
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

    /// Old saved files and the scratch/default shapes rely on serde defaults
    /// filling whatever a minimal JSON object omits.
    #[test]
    fn missing_optional_fields_default_instead_of_failing() {
        let parsed: ApiRequest = serde_json::from_str(
            r#"{
                "version": 1,
                "id": "abc-123",
                "name": "",
                "method": "GET",
                "url": "",
                "params": [{"key": "page", "value": "2"}],
                "body": {
                    "multipartFields": [
                        {"key": "f", "value": "v"}
                    ]
                },
                "futureField": 123
            }"#,
        )
        .unwrap();

        assert!(parsed.headers.is_empty());
        assert!(parsed.params[0].enabled, "KvEntry.enabled defaults to true");
        assert_eq!(parsed.body.kind, BodyKind::None);
        assert_eq!(parsed.body.content, "");
        assert_eq!(parsed.auth.kind, AuthKind::None);
        let field = &parsed.body.multipart_fields[0];
        assert!(field.enabled);
        assert!(!field.is_file);
        assert_eq!(field.file_name, "");
        assert_eq!(field.content_base64, "");
    }

    #[test]
    fn kind_enums_serialize_as_lowercase_strings() {
        for (kind, expected) in [
            (BodyKind::None, "\"none\""),
            (BodyKind::Json, "\"json\""),
            (BodyKind::Raw, "\"raw\""),
            (BodyKind::Form, "\"form\""),
            (BodyKind::Multipart, "\"multipart\""),
        ] {
            assert_eq!(serde_json::to_string(&kind).unwrap(), expected);
        }
        for (kind, expected) in [
            (AuthKind::None, "\"none\""),
            (AuthKind::Bearer, "\"bearer\""),
            (AuthKind::Basic, "\"basic\""),
        ] {
            assert_eq!(serde_json::to_string(&kind).unwrap(), expected);
        }
    }

    /// The frontend reads these exact camelCase names off every response;
    /// a rename here silently breaks the response pane.
    #[test]
    fn response_data_serializes_with_camel_case_keys() {
        let response = ResponseData {
            status: 200,
            headers: vec![KvEntry {
                key: "content-type".to_string(),
                value: "application/json".to_string(),
                enabled: true,
            }],
            duration_ms: 42,
            size_bytes: 2,
            body_text: Some("hi".to_string()),
            body_base64: None,
            content_type: Some("application/json".to_string()),
            too_large: true,
        };

        let serialized = serde_json::to_string(&response).unwrap();

        for expected in [
            "\"durationMs\":42",
            "\"sizeBytes\":2",
            "\"bodyText\":\"hi\"",
            "\"bodyBase64\":null",
            "\"contentType\":\"application/json\"",
            "\"tooLarge\":true",
        ] {
            assert!(serialized.contains(expected), "{serialized}");
        }
        assert!(!serialized.contains("duration_ms"), "{serialized}");
    }

    /// Variables are a flat `[{key, value, secret}]` list on the wire; the
    /// frontend edits them directly, so the shape must not drift. Files
    /// written before `secret` existed lack the field and default to false.
    #[test]
    fn variable_json_is_a_flat_key_value_pair() {
        let parsed: Vec<Variable> =
            serde_json::from_str(r#"[{"key": "baseUrl", "value": "https://x.dev"}]"#).unwrap();
        assert_eq!(parsed[0].key, "baseUrl");
        assert_eq!(parsed[0].value, "https://x.dev");
        assert!(!parsed[0].secret);
        assert_eq!(
            serde_json::to_string(&parsed).unwrap(),
            r#"[{"key":"baseUrl","value":"https://x.dev","secret":false}]"#
        );

        let secret: Vec<Variable> =
            serde_json::from_str(r#"[{"key": "token", "value": "s3cret", "secret": true}]"#)
                .unwrap();
        assert!(secret[0].secret);
    }

    /// History entries embed the *unsubstituted* request plus the response;
    /// `timestampMs` is camelCased for the frontend and the whole entry must
    /// survive a serialize/deserialize round trip (history.json reload).
    #[test]
    fn history_entry_round_trips_with_camel_case_timestamp() {
        let entry = HistoryEntry {
            id: "h1".to_string(),
            timestamp_ms: 1_700_000_000_123,
            request: ApiRequest {
                version: 1,
                id: "r1".to_string(),
                name: "Ping".to_string(),
                method: "GET".to_string(),
                url: "https://x.dev/{{base}}".to_string(),
                ..Default::default()
            },
            response: ResponseData {
                status: 200,
                headers: Vec::new(),
                duration_ms: 5,
                size_bytes: 2,
                body_text: Some("ok".to_string()),
                body_base64: None,
                content_type: Some("text/plain".to_string()),
                too_large: false,
            },
        };

        let serialized = serde_json::to_string(&entry).unwrap();
        assert!(
            serialized.contains("\"timestampMs\":1700000000123"),
            "{serialized}"
        );
        assert!(!serialized.contains("timestamp_ms"), "{serialized}");

        let back: HistoryEntry = serde_json::from_str(&serialized).unwrap();
        assert_eq!(back.timestamp_ms, 1_700_000_000_123);
        assert_eq!(back.request.url, "https://x.dev/{{base}}");
        assert_eq!(back.response.body_text.as_deref(), Some("ok"));
    }

    /// History reload depends on `ResponseData: Deserialize` with optional
    /// body fields as `null`; a missing required field must fail loudly.
    #[test]
    fn response_data_deserializes_with_null_bodies_and_rejects_missing_fields() {
        let parsed: ResponseData = serde_json::from_str(
            r#"{"status": 204, "headers": [], "durationMs": 3, "sizeBytes": 0,
                "bodyText": null, "bodyBase64": null, "contentType": null,
                "tooLarge": false}"#,
        )
        .unwrap();
        assert_eq!(parsed.status, 204);
        assert!(parsed.body_text.is_none());
        assert!(parsed.body_base64.is_none());

        assert!(serde_json::from_str::<ResponseData>(r#"{"status": 200}"#).is_err());
    }

    #[test]
    fn unknown_kind_and_missing_required_fields_are_rejected() {
        let unknown_kind = r#"{
            "version": 1, "id": "x", "name": "", "method": "GET", "url": "",
            "body": {"kind": "xml"}
        }"#;
        assert!(serde_json::from_str::<ApiRequest>(unknown_kind).is_err());

        // version/id/name/method/url have no serde defaults (unlike the
        // optional collections above), so omitting one must fail loudly
        // rather than silently producing a half-empty request.
        for missing in ["version", "id", "name", "method", "url"] {
            let mut fields = vec![
                ("version", "1"),
                ("id", "\"x\""),
                ("name", "\"\""),
                ("method", "\"GET\""),
                ("url", "\"\""),
            ];
            fields.retain(|(name, _)| *name != missing);
            let json = format!(
                "{{{}}}",
                fields
                    .iter()
                    .map(|(name, value)| format!("\"{name}\": {value}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            assert!(
                serde_json::from_str::<ApiRequest>(&json).is_err(),
                "missing {missing} should fail: {json}"
            );
        }
    }
}

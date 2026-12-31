use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::Method;
use reqwest::header::{CONTENT_TYPE, HeaderName, HeaderValue};
use reqwest::multipart::{Form, Part};
use tokio::sync::watch;

use tauri::{AppHandle, State};

use crate::models::{ApiRequest, AuthKind, BodyKind, KvEntry, ResponseData, Variable};

/// Bodies larger than this are reported as `too_large` instead of previewed.
const MAX_RESPONSE_BYTES: usize = 50 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REDIRECTS: usize = 10;
const REQUEST_CANCELLED: &str = "request cancelled";

/// Cancellation flags for sends currently in flight, keyed by the
/// frontend-generated `sendId`. The sender lives here for the whole send;
/// `cancel_send` flips it, and the execute path races that flag.
#[derive(Default)]
pub struct InFlightSends {
    by_id: Mutex<HashMap<String, watch::Sender<bool>>>,
}

impl InFlightSends {
    fn register(&self, send_id: String) -> watch::Receiver<bool> {
        let (tx, rx) = watch::channel(false);
        self.by_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(send_id, tx);
        rx
    }

    fn cancel(&self, send_id: &str) {
        if let Some(tx) = self
            .by_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(send_id)
        {
            tx.send_modify(|cancelled| *cancelled = true);
        }
    }

    fn unregister(&self, send_id: &str) {
        self.by_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(send_id);
    }
}

/// Command entry point: resolve `{{variables}}` against the saved flat
/// variable list, then execute. Substitution happens on a copy, so the
/// caller's (and history's) request keeps its `{{placeholders}}`.
#[tauri::command]
pub async fn send_request(
    app: AppHandle,
    state: State<'_, InFlightSends>,
    send_id: String,
    request: ApiRequest,
) -> Result<ResponseData, String> {
    let cancelled = state.register(send_id.clone());
    let variables = crate::storage::load_variables(app).unwrap_or_else(|e| {
        eprintln!("send: could not load variables, continuing without them: {e}");
        Vec::new()
    });
    let mut resolved = request;
    apply_variables(&mut resolved, &variables);

    let result = execute_request_cancellable(&resolved, Some(cancelled)).await;
    state.unregister(&send_id);
    result
}

/// Ask the in-flight send with this ID to stop. Unknown or already-finished
/// IDs are ignored, so cancelling twice (or slightly too late) is harmless.
#[tauri::command]
pub fn cancel_send(state: State<'_, InFlightSends>, send_id: String) {
    state.cancel(&send_id);
}

/// Non-cancellable convenience used by the integration tests below.
#[cfg(test)]
pub(crate) async fn execute_request(request: &ApiRequest) -> Result<ResponseData, String> {
    execute_request_cancellable(request, None).await
}

async fn execute_request_cancellable(
    request: &ApiRequest,
    mut cancelled: Option<watch::Receiver<bool>>,
) -> Result<ResponseData, String> {
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(MAX_REDIRECTS))
        .build()
        .map_err(|e| format!("could not create HTTP client: {e}"))?;

    let built = build_request(&client, request)?;

    // Stage logging (visible in the `tauri dev` terminal) so a stuck send
    // shows exactly where it stopped. Method + URL only — never headers/body.
    eprintln!("send: {} {}", request.method, request.url.trim());

    let started = Instant::now();
    let response = match &mut cancelled {
        Some(rx) => tokio::select! {
            biased;
            _ = wait_for_cancel(rx) => return Err(REQUEST_CANCELLED.to_string()),
            response = built.send() => response,
        },
        None => built.send().await,
    }
    .map_err(|e| format!("request failed: {e}"))?;
    eprintln!("send: response received, reading body…");
    let duration_ms = started.elapsed().as_millis() as u64;

    let status = response.status().as_u16();
    let headers: Vec<KvEntry> = response
        .headers()
        .iter()
        .map(|(name, value)| KvEntry {
            key: name.as_str().to_string(),
            value: value.to_str().unwrap_or_default().to_string(),
            enabled: true,
        })
        .collect();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let bytes = match &mut cancelled {
        Some(rx) => tokio::select! {
            biased;
            _ = wait_for_cancel(rx) => return Err(REQUEST_CANCELLED.to_string()),
            bytes = response.bytes() => bytes,
        },
        None => response.bytes().await,
    }
    .map_err(|e| format!("could not read response body: {e}"))?;
    let size_bytes = bytes.len() as u64;
    eprintln!("send: body read ({size_bytes} bytes)");

    let (body_text, body_base64, too_large) = if bytes.len() > MAX_RESPONSE_BYTES {
        (None, None, true)
    } else {
        let (text, b64) = decode_body(&bytes, content_type.as_deref());
        (text, b64, false)
    };

    Ok(ResponseData {
        status,
        headers,
        duration_ms,
        size_bytes,
        body_text,
        body_base64,
        content_type,
        too_large,
    })
}

/// Resolve when the cancellation flag flips (or its sender goes away).
/// Checking the current value first means a cancel that raced ahead of the
/// send is still honoured when this is polled.
async fn wait_for_cancel(cancelled: &mut watch::Receiver<bool>) {
    loop {
        if *cancelled.borrow() || cancelled.changed().await.is_err() {
            return;
        }
    }
}

/// Replace `{{key}}` / `{{ key }}` placeholders everywhere a request can
/// carry text. Unknown placeholders are left literal so the server (and
/// the user) can see what was sent. File contents are never substituted.
fn apply_variables(request: &mut ApiRequest, variables: &[Variable]) {
    /// One scan of the text: every `{{ … }}` span is replaced at most once,
    /// and inserted values are emitted verbatim — never rescanned. So a
    /// value containing `{{other}}` stays literal, chained values can't
    /// loop, and the result never depends on the variable-list order.
    fn sub(text: &str, variables: &[Variable]) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(open) = rest.find("{{") {
            out.push_str(&rest[..open]);
            rest = &rest[open + 2..];
            let Some(close) = rest.find("}}") else {
                // Unterminated placeholder: emit the remainder literally.
                out.push_str("{{");
                out.push_str(rest);
                return out;
            };
            let inner = &rest[..close];
            rest = &rest[close + 2..];
            let key = inner.trim();
            match variables
                .iter()
                .find(|v| !v.key.is_empty() && v.key == key)
                .map(|v| v.value.as_str())
            {
                Some(value) => out.push_str(value),
                // Unknown placeholder: keep it exactly as written.
                None => {
                    out.push_str("{{");
                    out.push_str(inner);
                    out.push_str("}}");
                }
            }
        }
        out.push_str(rest);
        out
    }

    request.url = sub(&request.url, variables);
    for entry in request.params.iter_mut() {
        entry.key = sub(&entry.key, variables);
        entry.value = sub(&entry.value, variables);
    }
    for entry in request.headers.iter_mut() {
        entry.key = sub(&entry.key, variables);
        entry.value = sub(&entry.value, variables);
    }
    request.body.content = sub(&request.body.content, variables);
    for entry in request.body.fields.iter_mut() {
        entry.key = sub(&entry.key, variables);
        entry.value = sub(&entry.value, variables);
    }
    for field in request.body.multipart_fields.iter_mut() {
        field.key = sub(&field.key, variables);
        field.value = sub(&field.value, variables);
        field.file_name = sub(&field.file_name, variables);
    }
    request.auth.token = sub(&request.auth.token, variables);
    request.auth.username = sub(&request.auth.username, variables);
    request.auth.password = sub(&request.auth.password, variables);
}

/// Decode a response body for preview: UTF-8 when valid; for textual
/// content-types that aren't UTF-8 (e.g. ISO-8859-1 pages like google.com)
/// fall back to a byte-per-char Latin-1 decode so text still previews.
/// Anything else is binary and travels base64 for the Save-file download.
fn decode_body(bytes: &[u8], content_type: Option<&str>) -> (Option<String>, Option<String>) {
    if let Ok(text) = String::from_utf8(bytes.to_vec()) {
        return (Some(text), None);
    }
    let textual = content_type.is_some_and(|ct| {
        let ct = ct.to_ascii_lowercase();
        ct.starts_with("text/")
            || ct.contains("json")
            || ct.contains("xml")
            || ct.contains("javascript")
    });
    if textual {
        (Some(bytes.iter().map(|b| *b as char).collect()), None)
    } else {
        (None, Some(STANDARD.encode(bytes)))
    }
}

/// Add a scheme when the user typed a bare host: `https://` by default
/// (most APIs are TLS-only now), but plain `http://` for local addresses,
/// which almost never have certificates.
fn normalize_url(raw: &str) -> String {
    let url = raw.trim();
    if url.is_empty() || url.contains("://") {
        return url.to_string();
    }
    let host = url.split(['/', '?', '#']).next().unwrap_or(url);
    let is_local = host == "localhost"
        || host.starts_with("localhost:")
        || host.starts_with("127.")
        || host.starts_with("[::1]");
    if is_local {
        format!("http://{url}")
    } else {
        format!("https://{url}")
    }
}

/// Turn the stored request definition into a reqwest builder. Kept separate
/// from `send_request` so tests can inspect the built request without a server.
fn build_request(
    client: &reqwest::Client,
    request: &ApiRequest,
) -> Result<reqwest::RequestBuilder, String> {
    let method = Method::from_str(&request.method.to_uppercase())
        .map_err(|e| format!("invalid method {:?}: {e}", request.method))?;
    let url = normalize_url(&request.url);
    if url.is_empty() {
        return Err("enter a URL first".to_string());
    }

    let mut builder = client.request(method, url.as_str());

    let params: Vec<(&str, &str)> = request
        .params
        .iter()
        .filter(|p| p.enabled && !p.key.is_empty())
        .map(|p| (p.key.as_str(), p.value.as_str()))
        .collect();
    if !params.is_empty() {
        builder = builder.query(&params);
    }

    let mut has_content_type = false;
    for header in request
        .headers
        .iter()
        .filter(|h| h.enabled && !h.key.trim().is_empty())
    {
        let name = HeaderName::from_bytes(header.key.trim().as_bytes())
            .map_err(|e| format!("invalid header name {:?}: {e}", header.key))?;
        let value = HeaderValue::from_str(&header.value)
            .map_err(|e| format!("invalid value for header {:?}: {e}", header.key))?;
        has_content_type |= name == CONTENT_TYPE;
        builder = builder.header(name, value);
    }

    match request.auth.kind {
        AuthKind::None => {}
        AuthKind::Bearer => {
            if !request.auth.token.is_empty() {
                builder = builder.bearer_auth(&request.auth.token);
            }
        }
        AuthKind::Basic => {
            let password = if request.auth.password.is_empty() {
                None
            } else {
                Some(request.auth.password.as_str())
            };
            builder = builder.basic_auth(&request.auth.username, password);
        }
    }

    match request.body.kind {
        BodyKind::None => {}
        BodyKind::Json => {
            if !has_content_type {
                builder = builder.header(CONTENT_TYPE, "application/json");
            }
            builder = builder.body(request.body.content.clone());
        }
        BodyKind::Raw => {
            builder = builder.body(request.body.content.clone());
        }
        BodyKind::Form => {
            let fields: Vec<(&str, &str)> = request
                .body
                .fields
                .iter()
                .filter(|f| f.enabled && !f.key.is_empty())
                .map(|f| (f.key.as_str(), f.value.as_str()))
                .collect();
            builder = builder.form(&fields);
        }
        BodyKind::Multipart => {
            let mut form = Form::new();
            for field in request
                .body
                .multipart_fields
                .iter()
                .filter(|f| f.enabled && !f.key.is_empty())
            {
                if field.is_file {
                    let bytes = STANDARD.decode(&field.content_base64).map_err(|e| {
                        format!("file field {:?} is not valid base64: {e}", field.key)
                    })?;
                    let file_name = if field.file_name.is_empty() {
                        "upload".to_string()
                    } else {
                        field.file_name.clone()
                    };
                    form = form.part(field.key.clone(), Part::bytes(bytes).file_name(file_name));
                } else {
                    form = form.part(field.key.clone(), Part::text(field.value.clone()));
                }
            }
            builder = builder.multipart(form);
        }
    }

    Ok(builder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{KvEntry, MultipartField, RequestAuth, RequestBody};
    use wiremock::matchers::{body_json, body_string, body_string_contains, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn sample_request() -> ApiRequest {
        ApiRequest {
            id: "test-id".to_string(),
            method: "POST".to_string(),
            url: "https://example.com/widgets".to_string(),
            ..Default::default()
        }
    }

    fn kv(key: &str, value: &str, enabled: bool) -> KvEntry {
        KvEntry {
            key: key.to_string(),
            value: value.to_string(),
            enabled,
        }
    }

    /// Build and unwrap: most tests only care about the finished request.
    fn build_ok(request: &ApiRequest) -> reqwest::Request {
        build_request(&reqwest::Client::new(), request)
            .unwrap()
            .build()
            .unwrap()
    }

    #[test]
    fn params_and_headers_land_on_built_request() {
        let mut request = sample_request();
        request.params = vec![KvEntry {
            key: "page".to_string(),
            value: "2".to_string(),
            enabled: true,
        }];
        request.headers = vec![KvEntry {
            key: "X-Test".to_string(),
            value: "yes".to_string(),
            enabled: true,
        }];

        let built = build_request(&reqwest::Client::new(), &request)
            .unwrap()
            .build()
            .unwrap();

        assert_eq!(built.url().query(), Some("page=2"));
        assert_eq!(built.headers().get("x-test").unwrap(), "yes");
    }

    #[test]
    fn bearer_auth_sets_authorization_header() {
        let mut request = sample_request();
        request.auth = RequestAuth {
            kind: AuthKind::Bearer,
            token: "secret-token".to_string(),
            ..Default::default()
        };

        let built = build_request(&reqwest::Client::new(), &request)
            .unwrap()
            .build()
            .unwrap();

        assert_eq!(
            built.headers().get("authorization").unwrap(),
            "Bearer secret-token"
        );
    }

    #[test]
    fn json_body_gets_json_content_type() {
        let mut request = sample_request();
        request.body = RequestBody {
            kind: BodyKind::Json,
            content: "{\"a\":1}".to_string(),
            ..Default::default()
        };

        let built = build_request(&reqwest::Client::new(), &request)
            .unwrap()
            .build()
            .unwrap();

        assert_eq!(
            built.headers().get(CONTENT_TYPE).unwrap(),
            "application/json"
        );
    }

    #[test]
    fn disabled_and_blank_params_and_headers_are_skipped() {
        let mut request = sample_request();
        request.params = vec![
            kv("page", "2", true),
            kv("off", "1", false),
            kv("", "blank", true),
        ];
        request.headers = vec![
            kv("X-On", "yes", true),
            kv("X-Off", "no", false),
            kv("  ", "blank", true),
        ];

        let built = build_ok(&request);

        assert_eq!(built.url().query(), Some("page=2"));
        assert_eq!(built.headers().get("x-on").unwrap(), "yes");
        assert!(built.headers().get("x-off").is_none());
    }

    #[test]
    fn method_is_uppercased_and_garbage_method_is_rejected() {
        let mut request = sample_request();
        request.method = "post".to_string();
        assert_eq!(build_ok(&request).method(), &Method::POST);

        request.method = "PO ST".to_string();
        let err = build_request(&reqwest::Client::new(), &request)
            .err()
            .unwrap();
        assert!(err.contains("invalid method"), "unexpected error: {err}");
    }

    #[test]
    fn basic_auth_sets_user_password_and_empty_password() {
        let mut request = sample_request();
        request.auth = RequestAuth {
            kind: AuthKind::Basic,
            username: "user".to_string(),
            password: "p@ss".to_string(),
            ..Default::default()
        };

        let decoded = |request: &ApiRequest| {
            let header = build_ok(request)
                .headers()
                .get("authorization")
                .unwrap()
                .to_str()
                .unwrap()
                .to_string();
            let encoded = header.strip_prefix("Basic ").unwrap();
            String::from_utf8(STANDARD.decode(encoded).unwrap()).unwrap()
        };
        assert_eq!(decoded(&request), "user:p@ss");

        // Empty password still occupies the password slot (`user:`), which
        // is how reqwest encodes basic_auth(user, None).
        request.auth.password = String::new();
        assert_eq!(decoded(&request), "user:");
    }

    #[test]
    fn empty_bearer_token_sets_no_authorization_header() {
        let mut request = sample_request();
        request.auth = RequestAuth {
            kind: AuthKind::Bearer,
            token: String::new(),
            ..Default::default()
        };

        assert!(build_ok(&request).headers().get("authorization").is_none());
    }

    #[test]
    fn explicit_content_type_wins_over_json_default() {
        let mut request = sample_request();
        request.headers = vec![kv("Content-Type", "application/vnd.api+json", true)];
        request.body = RequestBody {
            kind: BodyKind::Json,
            content: "{}".to_string(),
            ..Default::default()
        };

        let built = build_ok(&request);

        assert_eq!(
            built.headers().get(CONTENT_TYPE).unwrap(),
            "application/vnd.api+json"
        );
    }

    #[test]
    fn raw_body_gets_no_automatic_content_type() {
        let mut request = sample_request();
        request.body = RequestBody {
            kind: BodyKind::Raw,
            content: "hello".to_string(),
            ..Default::default()
        };

        assert!(build_ok(&request).headers().get(CONTENT_TYPE).is_none());
    }

    #[test]
    fn form_body_gets_urlencoded_content_type() {
        let mut request = sample_request();
        request.body = RequestBody {
            kind: BodyKind::Form,
            fields: vec![kv("a", "1", true)],
            ..Default::default()
        };

        let content_type = build_ok(&request)
            .headers()
            .get(CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(
            content_type.starts_with("application/x-www-form-urlencoded"),
            "unexpected content-type: {content_type}"
        );
    }

    #[test]
    fn multipart_file_field_rejects_invalid_base64() {
        let mut request = sample_request();
        request.body = RequestBody {
            kind: BodyKind::Multipart,
            multipart_fields: vec![MultipartField {
                key: "upload".to_string(),
                // Derived Default sets enabled=false; JSON-sourced fields
                // get enabled=true via serde's default_true instead.
                enabled: true,
                is_file: true,
                content_base64: "!!!not-base64!!!".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };

        let err = build_request(&reqwest::Client::new(), &request)
            .err()
            .unwrap();
        assert!(err.contains("not valid base64"), "unexpected error: {err}");
        assert!(err.contains("upload"), "unexpected error: {err}");
    }

    #[test]
    fn multipart_with_text_and_file_parts_builds() {
        let mut request = sample_request();
        request.body = RequestBody {
            kind: BodyKind::Multipart,
            multipart_fields: vec![
                MultipartField {
                    key: "note".to_string(),
                    enabled: true,
                    value: "hi".to_string(),
                    ..Default::default()
                },
                MultipartField {
                    key: "upload".to_string(),
                    enabled: true,
                    is_file: true,
                    file_name: "note.txt".to_string(),
                    content_base64: STANDARD.encode(b"file-bytes"),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let content_type = build_ok(&request)
            .headers()
            .get(CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(
            content_type.starts_with("multipart/form-data;"),
            "unexpected content-type: {content_type}"
        );
    }

    #[test]
    fn invalid_header_name_and_value_are_rejected() {
        let mut request = sample_request();
        request.headers = vec![kv("Bad Header", "x", true)];
        let err = build_request(&reqwest::Client::new(), &request)
            .err()
            .unwrap();
        assert!(
            err.contains("invalid header name"),
            "unexpected error: {err}"
        );

        request.headers = vec![kv("X-Ok", "a\r\nb", true)];
        let err = build_request(&reqwest::Client::new(), &request)
            .err()
            .unwrap();
        assert!(
            err.contains("invalid value for header"),
            "unexpected error: {err}"
        );
    }

    // --- Integration: full send path against a local wiremock server. ---

    /// The mock only matches if method, path, query, headers, auth, and JSON
    /// body all arrive as built — `verify()` then proves the wire shape, and
    /// the assertions prove status/metadata/body come back intact.
    #[tokio::test]
    async fn send_post_json_returns_response_metadata_and_sends_wire_details() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/echo"))
            .and(wiremock::matchers::query_param("page", "2"))
            .and(header("x-test", "yes"))
            .and(header("authorization", "Bearer secret-token"))
            .and(body_json(serde_json::json!({"a": 1})))
            .respond_with(
                ResponseTemplate::new(201)
                    .set_body_json(serde_json::json!({"hello": "world"}))
                    .insert_header("x-test", "reply"),
            )
            .expect(1)
            .mount(&server)
            .await;

        let mut request = sample_request();
        request.url = format!("{}/echo", server.uri());
        request.params = vec![kv("page", "2", true)];
        request.headers = vec![kv("X-Test", "yes", true)];
        request.auth = RequestAuth {
            kind: AuthKind::Bearer,
            token: "secret-token".to_string(),
            ..Default::default()
        };
        request.body = RequestBody {
            kind: BodyKind::Json,
            content: "{\"a\":1}".to_string(),
            ..Default::default()
        };

        let response = execute_request(&request).await.unwrap();

        server.verify().await;
        assert_eq!(response.status, 201);
        assert_eq!(response.body_text.as_deref(), Some("{\"hello\":\"world\"}"));
        assert_eq!(response.content_type.as_deref(), Some("application/json"));
        assert_eq!(response.size_bytes, "{\"hello\":\"world\"}".len() as u64);
        assert!(!response.too_large);
        assert!(
            response
                .headers
                .iter()
                .any(|h| h.key == "x-test" && h.value == "reply"),
            "response headers missing x-test: {:?}",
            response.headers
        );
    }

    #[tokio::test]
    async fn send_error_statuses_come_back_as_responses_not_errors() {
        let server = MockServer::start().await;
        for (mock_path, status) in [("/missing", 404), ("/boom", 500)] {
            Mock::given(method("GET"))
                .and(path(mock_path))
                .respond_with(
                    ResponseTemplate::new(status)
                        .set_body_string("oops")
                        .insert_header("content-type", "text/plain"),
                )
                .expect(1)
                .mount(&server)
                .await;
        }

        for (request_path, status) in [("/missing", 404), ("/boom", 500)] {
            let mut request = sample_request();
            request.method = "GET".to_string();
            request.url = format!("{}{request_path}", server.uri());

            let response = execute_request(&request).await.unwrap();

            assert_eq!(response.status, status);
            assert_eq!(response.body_text.as_deref(), Some("oops"));
        }
        server.verify().await;
    }

    #[tokio::test]
    async fn send_empty_body_is_empty_text() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/empty"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string("")
                    .insert_header("content-type", "text/plain"),
            )
            .expect(1)
            .mount(&server)
            .await;

        let mut request = sample_request();
        request.method = "GET".to_string();
        request.url = format!("{}/empty", server.uri());

        let response = execute_request(&request).await.unwrap();

        assert_eq!(response.status, 200);
        assert_eq!(response.body_text.as_deref(), Some(""));
        assert_eq!(response.size_bytes, 0);
    }

    #[tokio::test]
    async fn send_follows_redirect_to_final_response() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/redirect"))
            .respond_with(ResponseTemplate::new(302).insert_header("location", "/target"))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/target"))
            .respond_with(ResponseTemplate::new(200).set_body_string("landed"))
            .expect(1)
            .mount(&server)
            .await;

        let mut request = sample_request();
        request.method = "GET".to_string();
        request.url = format!("{}/redirect", server.uri());

        let response = execute_request(&request).await.unwrap();

        server.verify().await;
        assert_eq!(response.status, 200);
        assert_eq!(response.body_text.as_deref(), Some("landed"));
    }

    #[tokio::test]
    async fn send_binary_response_travels_base64() {
        let server = MockServer::start().await;
        let bytes = vec![0xE9, 0x00, 0xFF];
        Mock::given(method("GET"))
            .and(path("/bin"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_bytes(bytes.clone())
                    .insert_header("content-type", "application/octet-stream"),
            )
            .expect(1)
            .mount(&server)
            .await;

        let mut request = sample_request();
        request.method = "GET".to_string();
        request.url = format!("{}/bin", server.uri());

        let response = execute_request(&request).await.unwrap();

        assert_eq!(response.body_text, None);
        assert_eq!(response.body_base64.as_deref(), Some("6QD/"));
        assert_eq!(response.size_bytes, 3);
        assert_eq!(
            response.content_type.as_deref(),
            Some("application/octet-stream")
        );
    }

    #[tokio::test]
    async fn send_form_body_arrives_urlencoded_without_disabled_fields() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/form"))
            .and(body_string("a=1&c=3"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .expect(1)
            .mount(&server)
            .await;

        let mut request = sample_request();
        request.url = format!("{}/form", server.uri());
        request.body = RequestBody {
            kind: BodyKind::Form,
            fields: vec![kv("a", "1", true), kv("b", "2", false), kv("c", "3", true)],
            ..Default::default()
        };

        let response = execute_request(&request).await.unwrap();

        server.verify().await;
        assert_eq!(response.status, 200);
    }

    #[tokio::test]
    async fn send_multipart_text_and_file_parts_arrive() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/upload"))
            .and(body_string_contains("file-bytes"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .expect(1)
            .mount(&server)
            .await;

        let mut request = sample_request();
        request.url = format!("{}/upload", server.uri());
        request.body = RequestBody {
            kind: BodyKind::Multipart,
            multipart_fields: vec![
                MultipartField {
                    key: "note".to_string(),
                    enabled: true,
                    value: "hi".to_string(),
                    ..Default::default()
                },
                MultipartField {
                    key: "hidden".to_string(),
                    value: "secret-off".to_string(),
                    enabled: false,
                    ..Default::default()
                },
                MultipartField {
                    key: "upload".to_string(),
                    enabled: true,
                    is_file: true,
                    file_name: "note.txt".to_string(),
                    content_base64: STANDARD.encode(b"file-bytes"),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let response = execute_request(&request).await.unwrap();

        server.verify().await;
        assert_eq!(response.status, 200);

        let received = server
            .received_requests()
            .await
            .expect("wiremock records received requests");
        assert_eq!(received.len(), 1);
        let body = String::from_utf8_lossy(&received[0].body).to_string();
        assert!(body.contains("name=\"note\""), "server saw: {body}");
        assert!(body.contains("hi"), "server saw: {body}");
        assert!(body.contains("filename=\"note.txt\""), "server saw: {body}");
        assert!(!body.contains("secret-off"), "server saw: {body}");
    }

    #[tokio::test]
    async fn send_multipart_file_without_name_defaults_to_upload() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/upload"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .expect(1)
            .mount(&server)
            .await;

        let mut request = sample_request();
        request.url = format!("{}/upload", server.uri());
        request.body = RequestBody {
            kind: BodyKind::Multipart,
            multipart_fields: vec![MultipartField {
                key: "file".to_string(),
                enabled: true,
                is_file: true,
                content_base64: STANDARD.encode(b"x"),
                ..Default::default()
            }],
            ..Default::default()
        };

        let response = execute_request(&request).await.unwrap();

        assert_eq!(response.status, 200);
        let received = server
            .received_requests()
            .await
            .expect("wiremock records received requests");
        let body = String::from_utf8_lossy(&received[0].body).to_string();
        assert!(body.contains("filename=\"upload\""), "server saw: {body}");
    }

    #[tokio::test]
    async fn send_to_unreachable_server_is_an_error() {
        // Bind then immediately drop a listener to get a port nothing serves.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);

        let mut request = sample_request();
        request.method = "GET".to_string();
        request.url = format!("http://127.0.0.1:{port}/");

        let err = execute_request(&request).await.unwrap_err();
        assert!(err.contains("request failed"), "unexpected error: {err}");
    }

    #[tokio::test]
    async fn cancellation_aborts_a_slow_send() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/slow"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_delay(Duration::from_secs(5))
                    .set_body_string("late"),
            )
            .expect(1)
            .mount(&server)
            .await;

        let mut request = sample_request();
        request.method = "GET".to_string();
        request.url = format!("{}/slow", server.uri());

        let (cancel_tx, cancel_rx) = watch::channel(false);
        let send =
            tokio::spawn(
                async move { execute_request_cancellable(&request, Some(cancel_rx)).await },
            );

        tokio::time::sleep(Duration::from_millis(50)).await;
        cancel_tx.send_modify(|cancelled| *cancelled = true);

        let result = tokio::time::timeout(Duration::from_secs(1), send)
            .await
            .expect("cancellation should abort the send promptly")
            .expect("send task should finish")
            .unwrap_err();
        assert_eq!(result, REQUEST_CANCELLED);
    }

    #[test]
    fn latin1_text_bodies_preview_as_text_but_binary_stays_base64() {
        // 0xE9 is "é" in ISO-8859-1 and invalid UTF-8 on its own.
        let (text, b64) = decode_body(&[0xE9], Some("text/html; charset=ISO-8859-1"));
        assert_eq!(text.as_deref(), Some("é"));
        assert_eq!(b64, None);

        let (text, b64) = decode_body(&[0xE9, 0x00], Some("application/octet-stream"));
        assert_eq!(text, None);
        assert!(b64.is_some());

        let (text, _) = decode_body("héllo".as_bytes(), Some("application/octet-stream"));
        assert_eq!(text.as_deref(), Some("héllo"));
    }

    #[test]
    fn bare_hosts_get_https_and_local_hosts_get_http() {
        assert_eq!(normalize_url("google.com"), "https://google.com");
        assert_eq!(
            normalize_url("api.example.com/v1?x=1"),
            "https://api.example.com/v1?x=1"
        );
        assert_eq!(
            normalize_url("localhost:3000/api"),
            "http://localhost:3000/api"
        );
        assert_eq!(normalize_url("127.0.0.1:8080"), "http://127.0.0.1:8080");
        assert_eq!(normalize_url("https://example.com"), "https://example.com");
        assert_eq!(
            normalize_url("  http://example.com  "),
            "http://example.com"
        );
        assert_eq!(normalize_url(""), "");
    }

    #[test]
    fn bare_host_request_builds_with_https_url() {
        let mut request = sample_request();
        request.url = "google.com".to_string();

        let built = build_request(&reqwest::Client::new(), &request)
            .unwrap()
            .build()
            .unwrap();

        assert_eq!(built.url().as_str(), "https://google.com/");
    }

    #[test]
    fn empty_url_is_rejected_before_any_network() {
        let mut request = sample_request();
        request.url = String::new();

        let err = build_request(&reqwest::Client::new(), &request)
            .err()
            .unwrap();

        assert!(err.contains("URL"), "unexpected error: {err}");
    }

    #[test]
    fn non_html_textual_content_types_still_preview_latin1_and_binary_is_exact() {
        // 0xE9 alone is invalid UTF-8, so these all exercise the Latin-1
        // fallback for textual types beyond text/*.
        for content_type in [
            "application/json; charset=ISO-8859-1",
            "application/xml",
            "application/javascript",
        ] {
            let (text, b64) = decode_body(&[0xE9], Some(content_type));
            assert_eq!(text.as_deref(), Some("é"), "content-type: {content_type}");
            assert_eq!(b64, None, "content-type: {content_type}");
        }

        let (text, b64) = decode_body(&[], None);
        assert_eq!(text.as_deref(), Some(""));
        assert_eq!(b64, None);

        let (text, b64) = decode_body(&[0xE9, 0x00], Some("application/octet-stream"));
        assert_eq!(text, None);
        assert_eq!(b64.as_deref(), Some("6QA="));
    }

    #[test]
    fn variables_substitute_everywhere_and_unknown_keys_stay_literal() {
        let mut request = sample_request();
        request.url = "{{baseUrl}}/users/{{ userId }}".to_string();
        request.headers = vec![KvEntry {
            key: "Authorization".to_string(),
            value: "Bearer {{token}}".to_string(),
            enabled: true,
        }];
        request.body = RequestBody {
            kind: BodyKind::Json,
            content: "{\"by\":\"{{token}}\"}".to_string(),
            ..Default::default()
        };
        request.auth = RequestAuth {
            kind: AuthKind::Bearer,
            token: "{{token}}".to_string(),
            ..Default::default()
        };

        apply_variables(
            &mut request,
            &[
                Variable {
                    key: "baseUrl".to_string(),
                    value: "https://api.example.com".to_string(),
                    secret: false,
                },
                Variable {
                    key: "token".to_string(),
                    value: "s3cret".to_string(),
                    secret: false,
                },
            ],
        );

        assert_eq!(request.url, "https://api.example.com/users/{{ userId }}");
        assert_eq!(request.headers[0].value, "Bearer s3cret");
        assert_eq!(request.body.content, "{\"by\":\"s3cret\"}");
        assert_eq!(request.auth.token, "s3cret");
    }

    #[test]
    fn normalize_url_handles_ipv6_bare_localhost_and_blank() {
        assert_eq!(normalize_url("[::1]:8080/api"), "http://[::1]:8080/api");
        assert_eq!(normalize_url("localhost"), "http://localhost");
        assert_eq!(normalize_url("   "), "");
        // Already-schemed input is returned verbatim (case included).
        assert_eq!(normalize_url("HTTP://example.com"), "HTTP://example.com");
    }

    // -- variable substitution edge cases ----------------------------------------

    #[test]
    fn variables_substitute_param_and_multipart_metadata() {
        let mut request = sample_request();
        request.params = vec![kv("{{ p_key }}", "{{ p_value }}", true)];
        request.body = RequestBody {
            kind: BodyKind::Multipart,
            multipart_fields: vec![
                MultipartField {
                    key: "{{mk}}".to_string(),
                    value: "{{mv}}".to_string(),
                    enabled: true,
                    ..Default::default()
                },
                MultipartField {
                    key: "doc".to_string(),
                    enabled: true,
                    is_file: true,
                    file_name: "{{fname}}".to_string(),
                    content_base64: STANDARD.encode("{{token}}"),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        apply_variables(
            &mut request,
            &[
                Variable {
                    key: "p_key".to_string(),
                    value: "page".to_string(),
                    secret: false,
                },
                Variable {
                    key: "p_value".to_string(),
                    value: "2".to_string(),
                    secret: false,
                },
                Variable {
                    key: "mk".to_string(),
                    value: "note".to_string(),
                    secret: false,
                },
                Variable {
                    key: "mv".to_string(),
                    value: "hi".to_string(),
                    secret: false,
                },
                Variable {
                    key: "fname".to_string(),
                    value: "notes.txt".to_string(),
                    secret: false,
                },
            ],
        );

        assert_eq!(request.params[0].key, "page");
        assert_eq!(request.params[0].value, "2");
        assert_eq!(request.body.multipart_fields[0].key, "note");
        assert_eq!(request.body.multipart_fields[0].value, "hi");
        assert_eq!(request.body.multipart_fields[1].file_name, "notes.txt");
    }

    /// Security-relevant invariant: a variable value must never leak into
    /// (or be substituted through) uploaded file bytes.
    #[test]
    fn variables_never_substitute_file_contents() {
        let mut request = sample_request();
        let original = STANDARD.encode("{{token}}");
        request.body = RequestBody {
            kind: BodyKind::Multipart,
            multipart_fields: vec![MultipartField {
                key: "doc".to_string(),
                value: String::new(),
                enabled: true,
                is_file: true,
                file_name: "f.txt".to_string(),
                content_base64: original.clone(),
            }],
            ..Default::default()
        };

        apply_variables(
            &mut request,
            &[Variable {
                key: "token".to_string(),
                value: "s3cret".to_string(),
                secret: false,
            }],
        );

        assert_eq!(request.body.multipart_fields[0].content_base64, original);
        assert_eq!(
            STANDARD
                .decode(&request.body.multipart_fields[0].content_base64)
                .unwrap(),
            b"{{token}}"
        );
    }

    #[test]
    fn variables_substitute_basic_auth_fields() {
        let mut request = sample_request();
        request.auth = RequestAuth {
            kind: AuthKind::Basic,
            username: "{{ user }}".to_string(),
            password: "{{pass}}".to_string(),
            ..Default::default()
        };

        apply_variables(
            &mut request,
            &[
                Variable {
                    key: "user".to_string(),
                    value: "alice".to_string(),
                    secret: false,
                },
                Variable {
                    key: "pass".to_string(),
                    value: "s3cret".to_string(),
                    secret: false,
                },
            ],
        );

        assert_eq!(request.auth.username, "alice");
        assert_eq!(request.auth.password, "s3cret");
    }

    #[test]
    fn empty_key_variables_are_ignored() {
        let mut request = sample_request();
        request.url = "https://{{}}/x".to_string();

        apply_variables(
            &mut request,
            &[
                Variable {
                    key: String::new(),
                    value: "boom".to_string(),
                    secret: false,
                },
                Variable {
                    key: "host".to_string(),
                    value: "api.example.com".to_string(),
                    secret: false,
                },
            ],
        );

        // The empty-key variable must not rewrite `{{}}` into anything.
        assert_eq!(request.url, "https://{{}}/x");
    }

    #[test]
    fn self_referencing_variable_values_do_not_recurse() {
        let mut request = sample_request();
        request.url = "{{x}}".to_string();

        apply_variables(
            &mut request,
            &[Variable {
                key: "x".to_string(),
                value: "{{x}}".to_string(),
                secret: false,
            }],
        );

        // Substitution never rescans inserted values, so the placeholder
        // survives verbatim instead of looping.
        assert_eq!(request.url, "{{x}}");
    }

    /// Substitution is single-pass: a value that contains a placeholder is
    /// emitted verbatim, so the result never depends on the variable-list
    /// order.
    #[test]
    fn substitution_is_order_independent_and_values_are_not_rescanned() {
        let greeting = Variable {
            key: "greeting".to_string(),
            value: "{{name}}".to_string(),
            secret: false,
        };
        let name = Variable {
            key: "name".to_string(),
            value: "world".to_string(),
            secret: false,
        };

        let mut first = sample_request();
        first.url = "{{greeting}}".to_string();
        apply_variables(&mut first, &[greeting.clone(), name.clone()]);

        let mut second = sample_request();
        second.url = "{{greeting}}".to_string();
        apply_variables(&mut second, &[name, greeting]);

        // Same answer in either order: `{{greeting}}` expands to the literal
        // value `{{name}}`, which is never rescanned.
        assert_eq!(first.url, "{{name}}");
        assert_eq!(second.url, "{{name}}");
    }
}

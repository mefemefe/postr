use std::str::FromStr;
use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::Method;
use reqwest::header::{CONTENT_TYPE, HeaderName, HeaderValue};
use reqwest::multipart::{Form, Part};

use crate::models::{ApiRequest, AuthKind, BodyKind, KvEntry, ResponseData};

/// Bodies larger than this are reported as `too_large` instead of previewed.
const MAX_RESPONSE_BYTES: usize = 50 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REDIRECTS: usize = 10;

#[tauri::command]
pub async fn send_request(request: ApiRequest) -> Result<ResponseData, String> {
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(MAX_REDIRECTS))
        .build()
        .map_err(|e| format!("could not create HTTP client: {e}"))?;

    let built = build_request(&client, &request)?;

    // Stage logging (visible in the `tauri dev` terminal) so a stuck send
    // shows exactly where it stopped. Method + URL only — never headers/body.
    eprintln!("send: {} {}", request.method, request.url.trim());

    let started = Instant::now();
    let response = built
        .send()
        .await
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

    let bytes = response
        .bytes()
        .await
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
    use crate::models::{KvEntry, RequestAuth, RequestBody};

    fn sample_request() -> ApiRequest {
        ApiRequest {
            id: "test-id".to_string(),
            method: "POST".to_string(),
            url: "https://example.com/widgets".to_string(),
            ..Default::default()
        }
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

    /// Full send path against a one-shot local HTTP server on a thread:
    /// proves status/headers/body come back through `send_request` intact.
    #[test]
    fn send_against_local_server_returns_response() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut received = Vec::new();
            let mut chunk = [0u8; 1024];
            while !received.windows(7).any(|w| w == b"{\"a\":1}") {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => received.extend_from_slice(&chunk[..n]),
                }
            }
            let body = "{\"hello\":\"world\"}";
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
            String::from_utf8_lossy(&received).to_string()
        });

        let mut request = sample_request();
        request.method = "POST".to_string();
        request.url = format!("http://127.0.0.1:{port}/echo");
        request.body = RequestBody {
            kind: BodyKind::Json,
            content: "{\"a\":1}".to_string(),
            ..Default::default()
        };

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        let response = runtime.block_on(send_request(request)).unwrap();
        let received_by_server = server.join().unwrap();

        assert_eq!(response.status, 200);
        assert_eq!(response.body_text.as_deref(), Some("{\"hello\":\"world\"}"));
        assert!(!response.too_large);
        assert!(
            received_by_server.contains("POST /echo"),
            "server saw: {received_by_server}"
        );
        assert!(
            received_by_server.contains("application/json"),
            "server saw: {received_by_server}"
        );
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
}

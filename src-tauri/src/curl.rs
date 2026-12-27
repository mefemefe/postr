use base64::{Engine, engine::general_purpose::STANDARD};

use crate::models::{ApiRequest, AuthKind, BodyKind, KvEntry, MultipartField, RequestAuth};

/// Parse a pasted curl command (as produced by browser DevTools "Copy as
/// cURL" or written by hand) into a request definition. The returned
/// request has no id/name yet — the frontend assigns those.
#[tauri::command]
pub fn parse_curl(command: &str) -> Result<ApiRequest, String> {
    let tokens = shell_split(command)?;
    if tokens.first().map(String::as_str) != Some("curl") {
        return Err("expected a command starting with `curl`".to_string());
    }

    let mut request = ApiRequest::default();
    let mut method: Option<String> = None;
    let mut url: Option<String> = None;
    let mut user: Option<String> = None;
    let mut content_type: Option<String> = None;
    let mut data_raw: Vec<String> = Vec::new();
    let mut urlencoded: Vec<KvEntry> = Vec::new();
    let mut multipart_used = false;
    let mut get_as_query = false;

    let mut i = 1;
    while i < tokens.len() {
        let tok = tokens[i].clone();

        // Combined short forms like -XPOST, -d<data>, -H<Header: v>.
        if tok.len() > 2 && tok.starts_with('-') && !tok.starts_with("--") {
            let (flag, value) = (tok[1..2].to_string(), tok[2..].to_string());
            match flag.as_str() {
                "X" => method = Some(value.to_uppercase()),
                "d" => data_raw.push(value),
                "H" => add_header(&mut request, &value, &mut content_type)?,
                "F" => {
                    multipart_used = true;
                    add_multipart_field(&mut request, &value)?;
                }
                "u" => user = Some(value),
                "b" => request.headers.push(KvEntry {
                    key: "Cookie".to_string(),
                    value,
                    enabled: true,
                }),
                // Combined boolean flags (-skL …): best-effort ignore.
                _ => {}
            }
            i += 1;
            continue;
        }

        match tok.as_str() {
            "-X" | "--request" => method = Some(value_at(&tokens, i)?.to_uppercase()),
            "-H" | "--header" => {
                let header = value_at(&tokens, i)?;
                add_header(&mut request, &header, &mut content_type)?;
            }
            "-d" | "--data" | "--data-raw" | "--data-binary" | "--data-ascii" => {
                data_raw.push(value_at(&tokens, i)?);
            }
            "--data-urlencode" => {
                let encoded = value_at(&tokens, i)?;
                urlencoded.push(decode_urlencoded_pair(&encoded));
            }
            "-F" | "--form" => {
                multipart_used = true;
                let spec = value_at(&tokens, i)?;
                add_multipart_field(&mut request, &spec)?;
            }
            "-u" | "--user" => user = Some(value_at(&tokens, i)?),
            "-b" | "--cookie" => {
                let cookie = value_at(&tokens, i)?;
                request.headers.push(KvEntry {
                    key: "Cookie".to_string(),
                    value: cookie,
                    enabled: true,
                });
            }
            "--url" => url = Some(value_at(&tokens, i)?),
            "-G" | "--get" => get_as_query = true,
            "-I" | "--head" => method = Some("HEAD".to_string()),
            "-A" | "--user-agent" => {
                let ua = value_at(&tokens, i)?;
                request.headers.push(KvEntry {
                    key: "User-Agent".to_string(),
                    value: ua,
                    enabled: true,
                });
            }
            "-e" | "--referer" => {
                let referer = value_at(&tokens, i)?;
                request.headers.push(KvEntry {
                    key: "Referer".to_string(),
                    value: referer,
                    enabled: true,
                });
            }
            // Flags we accept and ignore (output/transport knobs that have
            // no meaning for a stored request definition).
            "--compressed" | "-s" | "--silent" | "-S" | "--show-error" | "-L" | "--location"
            | "-k" | "--insecure" | "-i" | "--include" | "-v" | "--verbose" | "--http1.1"
            | "--http1.0" | "--http2" | "-0" | "--tlsv1.2" | "--tlsv1.3" | "-g" | "--globoff"
            | "--path-as-is" | "--location-trusted" | "--raw" => {}
            // Flags that take a value we ignore: consume it so it isn't
            // mistaken for the URL.
            "--max-time" | "--connect-timeout" | "--retry" | "-m" | "--output" | "-o"
            | "--cacert" | "--cert" | "--key" | "-z" | "--time-cond" | "--proxy" | "-x"
            | "--max-redirs" | "--limit-rate" | "--resolve" | "--connect-to" | "--interface"
            | "--request-target" | "-w" | "--write-out" => {
                let _ = value_at(&tokens, i)?;
            }
            _ if tok.starts_with("--") && tok.contains('=') => {
                // --flag=value form of something we don't model: ignore.
            }
            _ if tok.starts_with('-') => {
                // Unknown flag: ignore the token (best effort for DevTools
                // output, which is otherwise well-formed).
            }
            _ => {
                if url.is_some() {
                    return Err(format!("unexpected extra argument {tok:?}"));
                }
                url = Some(tok.clone());
            }
        }
        // Step over the flag and, for flags that consumed a value, over it too.
        i += if takes_value(&tok) { 2 } else { 1 };
    }

    request.url = url.ok_or("no URL found in curl command")?;

    if let Some(userpass) = user {
        let (username, password) = match userpass.split_once(':') {
            Some((u, p)) => (u.to_string(), p.to_string()),
            None => (userpass, String::new()),
        };
        request.auth = RequestAuth {
            kind: AuthKind::Basic,
            username,
            password,
            token: String::new(),
        };
    }

    let has_data = !data_raw.is_empty() || !urlencoded.is_empty();

    if get_as_query && has_data {
        // -G turns data into query parameters instead of a body.
        for pair in data_raw.iter().flat_map(|d| parse_pairs(d)) {
            request.params.push(KvEntry {
                key: percent_decode(&pair.key, false),
                value: percent_decode(&pair.value, false),
                enabled: true,
            });
        }
        request.params.extend(urlencoded);
    } else if multipart_used {
        request.body.kind = BodyKind::Multipart;
    } else if has_data {
        let mut combined = data_raw.join("&");
        for pair in &urlencoded {
            if !combined.is_empty() {
                combined.push('&');
            }
            combined.push_str(&pair.key);
            combined.push('=');
            combined.push_str(&pair.value);
        }
        let trimmed = combined.trim_start();
        let ct_json = content_type
            .as_deref()
            .is_some_and(|ct| ct.contains("application/json") || ct.contains("+json"));
        if ct_json || trimmed.starts_with('{') || trimmed.starts_with('[') {
            request.body.kind = BodyKind::Json;
            request.body.content = combined;
        } else if content_type
            .as_deref()
            .is_some_and(|ct| ct.contains("application/x-www-form-urlencoded"))
            || looks_like_form_pairs(&combined)
        {
            request.body.kind = BodyKind::Form;
            request.body.fields = parse_pairs(&combined);
        } else {
            request.body.kind = BodyKind::Raw;
            request.body.content = combined;
        }
    }

    request.method = method.unwrap_or_else(|| {
        if has_data || multipart_used {
            "POST".to_string()
        } else {
            "GET".to_string()
        }
    });

    Ok(request)
}

/// Render a request definition as a copy-pasteable curl command.
#[tauri::command]
pub fn generate_curl(request: ApiRequest) -> Result<String, String> {
    if request.url.trim().is_empty() {
        return Err("enter a URL first".to_string());
    }

    let mut parts: Vec<String> = vec!["curl".to_string()];
    let method = request.method.to_uppercase();
    if method != "GET" {
        parts.push(format!("-X {method}"));
    }

    for header in request
        .headers
        .iter()
        .filter(|h| h.enabled && !h.key.trim().is_empty())
    {
        parts.push(format!(
            "-H {}",
            shell_quote(&format!("{}: {}", header.key.trim(), header.value))
        ));
    }
    if request.body.kind == BodyKind::Json
        && !request
            .headers
            .iter()
            .filter(|h| h.enabled)
            .any(|h| h.key.trim().eq_ignore_ascii_case("content-type"))
    {
        parts.push("-H 'Content-Type: application/json'".to_string());
    }

    match request.auth.kind {
        AuthKind::None => {}
        AuthKind::Bearer => {
            if !request.auth.token.is_empty() {
                parts.push(format!(
                    "-H {}",
                    shell_quote(&format!("Authorization: Bearer {}", request.auth.token))
                ));
            }
        }
        AuthKind::Basic => {
            parts.push(format!(
                "--user {}",
                shell_quote(&format!(
                    "{}:{}",
                    request.auth.username, request.auth.password
                ))
            ));
        }
    }

    match request.body.kind {
        BodyKind::None => {}
        BodyKind::Json | BodyKind::Raw => {
            parts.push(format!("--data-raw {}", shell_quote(&request.body.content)));
        }
        BodyKind::Form => {
            for field in request
                .body
                .fields
                .iter()
                .filter(|f| f.enabled && !f.key.is_empty())
            {
                parts.push(format!(
                    "--data-urlencode {}",
                    shell_quote(&format!("{}={}", field.key, field.value))
                ));
            }
        }
        BodyKind::Multipart => {
            for field in request
                .body
                .multipart_fields
                .iter()
                .filter(|f| f.enabled && !f.key.is_empty())
            {
                let spec = if field.is_file {
                    let name = if field.file_name.is_empty() {
                        "upload"
                    } else {
                        &field.file_name
                    };
                    format!("{}=@{}", field.key, name)
                } else {
                    format!("{}={}", field.key, field.value)
                };
                parts.push(format!("--form {}", shell_quote(&spec)));
            }
        }
    }

    let url = append_params(&request.url, &request.params);
    parts.push(shell_quote(&url));

    Ok(parts.join(" \\\n  "))
}

fn value_at(tokens: &[String], flag_index: usize) -> Result<String, String> {
    tokens
        .get(flag_index + 1)
        .cloned()
        .ok_or_else(|| format!("missing value after {}", tokens[flag_index]))
}

/// Which flags consume the following token as their value (kept in sync
/// with the match arms in `parse_curl`).
fn takes_value(tok: &str) -> bool {
    matches!(
        tok,
        "-X" | "--request"
            | "-H"
            | "--header"
            | "-d"
            | "--data"
            | "--data-raw"
            | "--data-binary"
            | "--data-ascii"
            | "--data-urlencode"
            | "-F"
            | "--form"
            | "-u"
            | "--user"
            | "-b"
            | "--cookie"
            | "--url"
            | "-A"
            | "--user-agent"
            | "-e"
            | "--referer"
            | "--max-time"
            | "--connect-timeout"
            | "--retry"
            | "-m"
            | "--output"
            | "-o"
            | "--cacert"
            | "--cert"
            | "--key"
            | "-z"
            | "--time-cond"
            | "--proxy"
            | "-x"
            | "--max-redirs"
            | "--limit-rate"
            | "--resolve"
            | "--connect-to"
            | "--interface"
            | "--request-target"
            | "-w"
            | "--write-out"
    )
}

fn add_header(
    request: &mut ApiRequest,
    raw: &str,
    content_type: &mut Option<String>,
) -> Result<(), String> {
    let (key, value) = raw
        .split_once(':')
        .ok_or_else(|| format!("could not parse header {raw:?} (expected 'Name: value')"))?;
    let key = key.trim().to_string();
    let value = value.trim().to_string();
    if key.eq_ignore_ascii_case("content-type") {
        *content_type = Some(value.to_lowercase());
    }
    request.headers.push(KvEntry {
        key,
        value,
        enabled: true,
    });
    Ok(())
}

fn add_multipart_field(request: &mut ApiRequest, spec: &str) -> Result<(), String> {
    let (key, rest) = spec
        .split_once('=')
        .ok_or_else(|| format!("could not parse form field {spec:?} (expected 'name=value')"))?;
    if let Some(path) = rest.strip_prefix('@') {
        // @path may carry curl modifiers like ;type=text/plain — we only
        // need the path; the bytes are read now and stored base64.
        let path = path.split(';').next().unwrap_or(path);
        let bytes =
            std::fs::read(path).map_err(|e| format!("could not read upload file {path:?}: {e}"))?;
        let file_name = std::path::Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "upload".to_string());
        request.body.multipart_fields.push(MultipartField {
            key: key.to_string(),
            value: String::new(),
            enabled: true,
            is_file: true,
            file_name,
            content_base64: STANDARD.encode(bytes),
        });
    } else {
        request.body.multipart_fields.push(MultipartField {
            key: key.to_string(),
            value: rest.to_string(),
            enabled: true,
            is_file: false,
            file_name: String::new(),
            content_base64: String::new(),
        });
    }
    Ok(())
}

fn parse_pairs(data: &str) -> Vec<KvEntry> {
    data.split('&')
        .filter(|s| !s.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            KvEntry {
                key: key.to_string(),
                value: value.to_string(),
                enabled: true,
            }
        })
        .collect()
}

fn looks_like_form_pairs(data: &str) -> bool {
    let trimmed = data.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('{') || trimmed.starts_with('[') {
        return false;
    }
    data.split('&')
        .all(|pair| pair.split_once('=').is_some_and(|(k, _)| !k.is_empty()))
}

fn decode_urlencoded_pair(encoded: &str) -> KvEntry {
    let (key, value) = encoded.split_once('=').unwrap_or((encoded, ""));
    KvEntry {
        key: percent_decode(key, true),
        value: percent_decode(value, true),
        enabled: true,
    }
}

fn percent_decode(input: &str, plus_as_space: bool) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' if plus_as_space => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn percent_encode(input: &str) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn append_params(url: &str, params: &[KvEntry]) -> String {
    let enabled: Vec<&KvEntry> = params
        .iter()
        .filter(|p| p.enabled && !p.key.is_empty())
        .collect();
    if enabled.is_empty() {
        return url.to_string();
    }
    let separator = if url.contains('?') { "&" } else { "?" };
    let query = enabled
        .iter()
        .map(|p| format!("{}={}", percent_encode(&p.key), percent_encode(&p.value)))
        .collect::<Vec<_>>()
        .join("&");
    format!("{url}{separator}{query}")
}

fn shell_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Split a shell command line into words, handling single/double quotes,
/// backslash escapes and continuations, and ANSI-C `$'…'` quoting.
/// No variable/command expansion — `$HOME` stays literal text.
fn shell_split(input: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut has_current = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('\n') => {} // line continuation
                Some(other) => {
                    current.push(other);
                    has_current = true;
                }
                None => {
                    current.push('\\');
                    has_current = true;
                }
            },
            '$' if chars.peek() == Some(&'\'') => {
                chars.next(); // consume the opening '
                has_current = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some('\\') => match chars.next() {
                            Some('n') => current.push('\n'),
                            Some('t') => current.push('\t'),
                            Some('r') => current.push('\r'),
                            Some(other) => current.push(other),
                            None => return Err("unterminated $'…' quoting".to_string()),
                        },
                        Some(other) => current.push(other),
                        None => return Err("unterminated $'…' quoting".to_string()),
                    }
                }
            }
            '\'' => {
                has_current = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(other) => current.push(other),
                        None => return Err("unterminated single quote".to_string()),
                    }
                }
            }
            '"' => {
                has_current = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.peek().copied() {
                            // In double quotes a backslash only escapes these;
                            // otherwise it stays literal (matches shell rules).
                            Some(c @ ('"' | '\\' | '$' | '`')) => {
                                current.push(c);
                                chars.next();
                            }
                            _ => current.push('\\'),
                        },
                        Some(other) => current.push(other),
                        None => return Err("unterminated double quote".to_string()),
                    }
                }
            }
            c if c.is_whitespace() => {
                if has_current {
                    tokens.push(std::mem::take(&mut current));
                    has_current = false;
                }
            }
            _ => {
                current.push(c);
                has_current = true;
            }
        }
    }
    if has_current {
        tokens.push(current);
    }
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::RequestBody;

    #[test]
    fn parses_browser_style_get_with_headers() {
        let request = parse_curl(
            "curl 'https://api.example.com/users?page=2' -H 'accept: application/json' \
             -H 'authorization: Bearer abc'",
        )
        .unwrap();
        assert_eq!(request.method, "GET");
        assert_eq!(request.url, "https://api.example.com/users?page=2");
        assert_eq!(request.headers.len(), 2);
        assert_eq!(request.headers[1].value, "Bearer abc");
        assert_eq!(request.body.kind, BodyKind::None);
    }

    #[test]
    fn parses_json_post_and_infers_method() {
        let request = parse_curl(
            "curl -X POST https://api.example.com/widgets \
             -H 'Content-Type: application/json' -d '{\"name\":\"gear\"}'",
        )
        .unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.body.kind, BodyKind::Json);
        assert_eq!(request.body.content, "{\"name\":\"gear\"}");
    }

    #[test]
    fn parses_form_and_urlencoded_data() {
        let request = parse_curl(
            "curl https://example.com/submit -d 'a=1&b=hello%20world' \
             -H 'Content-Type: application/x-www-form-urlencoded'",
        )
        .unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.body.kind, BodyKind::Form);
        assert_eq!(request.body.fields.len(), 2);
        assert_eq!(request.body.fields[1].key, "b");

        let encoded = parse_curl(
            "curl https://example.com --data-urlencode 'q=hello%20world' --data-urlencode 'page=2'",
        )
        .unwrap();
        assert_eq!(encoded.body.kind, BodyKind::Form);
        assert_eq!(encoded.body.fields[0].value, "hello world");
        assert_eq!(encoded.body.fields[1].value, "2");
    }

    #[test]
    fn parses_basic_auth_and_multipart_file() {
        let file_path = std::env::temp_dir().join("postr-curl-test-upload.txt");
        std::fs::write(&file_path, "file-contents").unwrap();

        let request = parse_curl(&format!(
            "curl -u alice:s3cret https://example.com/up -F title=Report -F attachment=@{}",
            file_path.display()
        ))
        .unwrap();

        assert_eq!(request.auth.kind, AuthKind::Basic);
        assert_eq!(request.auth.username, "alice");
        assert_eq!(request.auth.password, "s3cret");
        assert_eq!(request.body.kind, BodyKind::Multipart);
        let file_field = &request.body.multipart_fields[1];
        assert!(file_field.is_file);
        assert_eq!(file_field.file_name, "postr-curl-test-upload.txt");
        assert_eq!(
            STANDARD.decode(&file_field.content_base64).unwrap(),
            b"file-contents"
        );

        std::fs::remove_file(&file_path).ok();
    }

    #[test]
    fn generated_curl_round_trips_through_the_parser() {
        let request = ApiRequest {
            method: "POST".to_string(),
            url: "https://api.example.com/notes".to_string(),
            headers: vec![KvEntry {
                key: "X-Token".to_string(),
                value: "abc".to_string(),
                enabled: true,
            }],
            body: RequestBody {
                kind: BodyKind::Json,
                content: "{\"text\":\"it's fine\"}".to_string(),
                ..Default::default()
            },
            ..Default::default()
        };

        let generated = generate_curl(request).unwrap();
        assert!(generated.contains("-X POST"), "{generated}");
        assert!(generated.contains("--data-raw"), "{generated}");

        let parsed_back = parse_curl(&generated).unwrap();
        assert_eq!(parsed_back.method, "POST");
        assert_eq!(parsed_back.body.kind, BodyKind::Json);
        assert_eq!(parsed_back.body.content, "{\"text\":\"it's fine\"}");
        assert_eq!(parsed_back.headers[0].value, "abc");
    }

    #[test]
    fn rejects_commands_without_curl_or_url() {
        assert!(parse_curl("wget https://example.com").is_err());
        assert!(parse_curl("curl -X GET").is_err());
        assert!(parse_curl("curl 'https://example.com").is_err());
    }
}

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
                "A" => request.headers.push(KvEntry {
                    key: "User-Agent".to_string(),
                    value,
                    enabled: true,
                }),
                "e" => request.headers.push(KvEntry {
                    key: "Referer".to_string(),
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

    // -G turns data into query params, so the request stays GET — unless
    // -X explicitly overrides the method (matching real curl).
    request.method = method.unwrap_or_else(|| {
        if get_as_query {
            "GET".to_string()
        } else if has_data || multipart_used {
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
    // Query params belong before the fragment: everything after `#` is the
    // fragment and must stay last, or the params become part of it.
    let (base, fragment) = match url.split_once('#') {
        Some((base, frag)) => (base, Some(frag)),
        None => (url, None),
    };
    let separator = if base.contains('?') { "&" } else { "?" };
    let query = enabled
        .iter()
        .map(|p| format!("{}={}", percent_encode(&p.key), percent_encode(&p.value)))
        .collect::<Vec<_>>()
        .join("&");
    let mut out = format!("{base}{separator}{query}");
    if let Some(frag) = fragment {
        out.push('#');
        out.push_str(frag);
    }
    out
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
    use crate::models::{MultipartField, RequestBody};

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

    // -- parser edge cases ------------------------------------------------------

    #[test]
    fn line_continuations_reach_the_parser() {
        // A literal backslash+newline, the shape DevTools "Copy as cURL"
        // emits. Written as `\\` + `\n` so *Rust* does not swallow the
        // continuation at compile time the way a bare `\`<newline> would.
        let request = parse_curl(
            "curl \\\n  'https://api.example.com/things' \\\n  -H 'accept: application/json'",
        )
        .unwrap();
        assert_eq!(request.method, "GET");
        assert_eq!(request.url, "https://api.example.com/things");
        assert_eq!(request.headers.len(), 1);
        assert_eq!(request.headers[0].key, "accept");
    }

    #[test]
    fn get_flag_moves_data_into_query_params_and_drops_the_body() {
        let request =
            parse_curl("curl -G 'https://example.com/search' -d 'q=postr&lang=en'").unwrap();
        assert_eq!(request.body.kind, BodyKind::None);
        assert_eq!(request.url, "https://example.com/search");
        let keys: Vec<&str> = request.params.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["q", "lang"]);
        assert_eq!(request.params[0].value, "postr");
        assert_eq!(request.params[1].value, "en");
        // -G forces GET (data became params, not a body)…
        assert_eq!(request.method, "GET");
    }

    #[test]
    fn explicit_method_overrides_the_get_flag() {
        // …but -X wins over -G, matching real curl.
        let request =
            parse_curl("curl -G 'https://example.com/search' -d 'q=postr' -X POST").unwrap();
        assert_eq!(request.method, "POST");
        let keys: Vec<&str> = request.params.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["q"]);
    }

    #[test]
    fn get_flag_decodes_urlencoded_params() {
        let request = parse_curl(
            "curl -G 'https://example.com/s' --data-urlencode 'q=hello world' --data-urlencode 'page=2'",
        )
        .unwrap();
        assert_eq!(request.params.len(), 2);
        assert_eq!(request.params[0].key, "q");
        assert_eq!(request.params[0].value, "hello world");
        assert_eq!(request.params[1].value, "2");
        assert_eq!(request.body.kind, BodyKind::None);
    }

    #[test]
    fn missing_upload_file_fails_with_a_clear_error() {
        let path = std::env::temp_dir().join(format!("postr-missing-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let err = parse_curl(&format!(
            "curl -F doc=@{} https://example.com/up",
            path.display()
        ))
        .err()
        .unwrap();
        assert!(err.contains("could not read upload file"), "{err}");
    }

    #[test]
    fn form_field_modifiers_are_stripped_from_file_paths() {
        let file_name = format!("postr-modifiers-{}.txt", std::process::id());
        let path = std::env::temp_dir().join(&file_name);
        std::fs::write(&path, "typed").unwrap();

        let request = parse_curl(&format!(
            "curl -F doc=@{};type=text/plain https://example.com/up",
            path.display()
        ))
        .unwrap();
        let field = &request.body.multipart_fields[0];
        assert!(field.is_file);
        assert_eq!(field.file_name, file_name);
        assert_eq!(STANDARD.decode(&field.content_base64).unwrap(), b"typed");

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn malformed_form_field_and_header_are_rejected() {
        let err = parse_curl("curl -F noequals https://example.com/up")
            .err()
            .unwrap();
        assert!(err.contains("could not parse form field"), "{err}");

        let err = parse_curl("curl -H 'X-Broken' https://example.com")
            .err()
            .unwrap();
        assert!(err.contains("could not parse header"), "{err}");
    }

    #[test]
    fn cookie_user_agent_and_referer_become_headers() {
        let request = parse_curl(
            "curl 'https://example.com' -b 'session=abc' -A 'postr/1.0' -e 'https://ref.dev'",
        )
        .unwrap();
        let keys: Vec<&str> = request.headers.iter().map(|h| h.key.as_str()).collect();
        assert_eq!(keys, ["Cookie", "User-Agent", "Referer"]);
        assert_eq!(request.headers[0].value, "session=abc");
        assert_eq!(request.headers[1].value, "postr/1.0");
        assert_eq!(request.headers[2].value, "https://ref.dev");
    }

    #[test]
    fn combined_short_flags_are_understood() {
        let request = parse_curl(
            r#"curl -XPOST https://example.com/w -H'X-Test: yes' -d'{"a":1}' -ualice:pw"#,
        )
        .unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.headers[0].key, "X-Test");
        assert_eq!(request.headers[0].value, "yes");
        assert_eq!(request.body.kind, BodyKind::Json);
        assert_eq!(request.body.content, r#"{"a":1}"#);
        assert_eq!(request.auth.username, "alice");
        assert_eq!(request.auth.password, "pw");
    }

    /// Attached forms `-A…` / `-e…` produce the same headers as the spaced
    /// `-A '…'` / `-e '…'` forms.
    #[test]
    fn attached_user_agent_and_referer_flags_are_parsed() {
        let request = parse_curl("curl -Apostr/1.0 -ehttps://ref.dev https://x.dev").unwrap();
        assert_eq!(request.url, "https://x.dev");
        let keys: Vec<&str> = request.headers.iter().map(|h| h.key.as_str()).collect();
        assert_eq!(keys, ["User-Agent", "Referer"]);
        assert_eq!(request.headers[0].value, "postr/1.0");
        assert_eq!(request.headers[1].value, "https://ref.dev");
    }

    #[test]
    fn transport_knobs_are_ignored_but_their_values_are_not_mistaken_for_the_url() {
        let request =
            parse_curl("curl --compressed --max-time 5 -o out.json 'https://example.com/api' -sSL")
                .unwrap();
        assert_eq!(request.url, "https://example.com/api");
        assert_eq!(request.method, "GET");
    }

    #[test]
    fn a_second_positional_argument_is_rejected() {
        let err = parse_curl("curl https://a.dev https://b.dev")
            .err()
            .unwrap();
        assert!(err.contains("unexpected extra argument"), "{err}");
    }

    #[test]
    fn data_that_is_neither_json_nor_form_pairs_stays_raw() {
        let request = parse_curl("curl 'https://example.com' -d 'plain words here'").unwrap();
        assert_eq!(request.body.kind, BodyKind::Raw);
        assert_eq!(request.body.content, "plain words here");
    }

    #[test]
    fn plus_json_content_type_marks_other_payloads_as_json() {
        let request = parse_curl(
            "curl 'https://example.com' -H 'Content-Type: application/vnd.api+json' -d 'name=gear'",
        )
        .unwrap();
        assert_eq!(request.body.kind, BodyKind::Json);
        assert_eq!(request.body.content, "name=gear");
    }

    // -- shell_split unit tests --------------------------------------------------

    #[test]
    fn shell_split_handles_quotes_and_backslash_escapes() {
        // The backslash in `x\ y` escapes the space so it stays inside one word.
        let tokens = shell_split("curl 'a b' \"c d\" x\\ y").unwrap();
        assert_eq!(tokens, ["curl", "a b", "c d", "x y"]);
    }

    #[test]
    fn shell_split_follows_double_quote_escape_rules() {
        // Inside double quotes only " \ $ ` lose meaning after a backslash;
        // everything else keeps it (shell semantics).
        let tokens = shell_split(r#"curl "a\nb" "c\"d" "e$f""#).unwrap();
        assert_eq!(tokens, ["curl", "a\\nb", "c\"d", "e$f"]);
    }

    #[test]
    fn shell_split_expands_ansi_c_quoting() {
        let tokens = shell_split(r#"curl $'a\nb\tc'"#).unwrap();
        assert_eq!(tokens, ["curl", "a\nb\tc"]);
    }

    #[test]
    fn shell_split_rejects_unterminated_quotes() {
        assert!(
            shell_split("curl 'abc")
                .err()
                .unwrap()
                .contains("unterminated single quote")
        );
        assert!(
            shell_split("curl \"abc")
                .err()
                .unwrap()
                .contains("unterminated double quote")
        );
        assert!(
            shell_split(r#"curl $'abc"#)
                .err()
                .unwrap()
                .contains("unterminated")
        );
    }

    #[test]
    fn shell_split_joins_adjacent_quoting_and_keeps_trailing_backslash() {
        assert_eq!(shell_split("curl a'b c'd").unwrap(), ["curl", "ab cd"]);
        assert_eq!(shell_split("curl a\\").unwrap(), ["curl", "a\\"]);
    }

    // -- encoding helpers ----------------------------------------------------------

    #[test]
    fn percent_decode_handles_escapes_plus_and_invalid_sequences() {
        assert_eq!(percent_decode("%C3%A9", true), "é");
        assert_eq!(percent_decode("a+b", true), "a b");
        assert_eq!(percent_decode("a+b", false), "a+b");
        assert_eq!(percent_decode("100%zz", false), "100%zz");
        assert_eq!(percent_decode("trail%", false), "trail%");
    }

    #[test]
    fn percent_encode_keeps_unreserved_characters() {
        assert_eq!(percent_encode("aZ0-_.~ /?&"), "aZ0-_.~%20%2F%3F%26");
    }

    #[test]
    fn parse_pairs_skips_empty_segments_and_tolerates_missing_values() {
        let pairs = parse_pairs("a=1&&b&=2");
        assert_eq!(pairs.len(), 3);
        assert_eq!((pairs[0].key.as_str(), pairs[0].value.as_str()), ("a", "1"));
        assert_eq!((pairs[1].key.as_str(), pairs[1].value.as_str()), ("b", ""));
        assert_eq!((pairs[2].key.as_str(), pairs[2].value.as_str()), ("", "2"));
    }

    // -- generator edge cases --------------------------------------------------------

    #[test]
    fn generate_curl_rejects_empty_url() {
        let err = generate_curl(ApiRequest::default()).err().unwrap();
        assert!(err.contains("enter a URL first"), "{err}");
    }

    #[test]
    fn generate_curl_appends_enabled_params_percent_encoded() {
        let mut request = ApiRequest {
            url: "https://x.dev/s".to_string(),
            ..Default::default()
        };
        request.params = vec![
            KvEntry {
                key: "q".to_string(),
                value: "hello world".to_string(),
                enabled: true,
            },
            KvEntry {
                key: "off".to_string(),
                value: "1".to_string(),
                enabled: false,
            },
            KvEntry {
                key: String::new(),
                value: "x".to_string(),
                enabled: true,
            },
        ];
        let generated = generate_curl(request).unwrap();
        assert!(
            generated.contains("https://x.dev/s?q=hello%20world"),
            "{generated}"
        );
        assert!(!generated.contains("off=1"), "{generated}");

        let mut with_query = ApiRequest {
            url: "https://x.dev/s?a=1".to_string(),
            ..Default::default()
        };
        with_query.params = vec![KvEntry {
            key: "page".to_string(),
            value: "2".to_string(),
            enabled: true,
        }];
        let generated = generate_curl(with_query).unwrap();
        assert!(
            generated.contains("https://x.dev/s?a=1&page=2"),
            "{generated}"
        );
    }

    /// Query params are inserted before the fragment, never inside it.
    #[test]
    fn generated_params_stay_outside_a_url_fragment() {
        let mut request = ApiRequest {
            url: "https://x.dev/page#section".to_string(),
            ..Default::default()
        };
        request.params = vec![KvEntry {
            key: "q".to_string(),
            value: "postr".to_string(),
            enabled: true,
        }];
        let generated = generate_curl(request).unwrap();
        assert!(
            generated.contains("https://x.dev/page?q=postr#section"),
            "{generated}"
        );

        let mut both = ApiRequest {
            url: "https://x.dev/p?a=1#s".to_string(),
            ..Default::default()
        };
        both.params = vec![KvEntry {
            key: "page".to_string(),
            value: "2".to_string(),
            enabled: true,
        }];
        let generated = generate_curl(both).unwrap();
        assert!(
            generated.contains("https://x.dev/p?a=1&page=2#s"),
            "{generated}"
        );
    }

    #[test]
    fn generate_curl_renders_auth_kinds() {
        let mut request = ApiRequest {
            url: "https://x.dev".to_string(),
            ..Default::default()
        };
        request.auth = RequestAuth {
            kind: AuthKind::Bearer,
            token: "abc123".to_string(),
            ..Default::default()
        };
        let generated = generate_curl(request.clone()).unwrap();
        assert!(
            generated.contains("-H 'Authorization: Bearer abc123'"),
            "{generated}"
        );

        request.auth = RequestAuth {
            kind: AuthKind::Basic,
            username: "alice".to_string(),
            password: "s3cret".to_string(),
            ..Default::default()
        };
        let generated = generate_curl(request).unwrap();
        assert!(generated.contains("--user 'alice:s3cret'"), "{generated}");
    }

    #[test]
    fn generate_curl_renders_form_and_multipart_fields() {
        let mut request = ApiRequest {
            url: "https://x.dev".to_string(),
            ..Default::default()
        };
        request.body = RequestBody {
            kind: BodyKind::Form,
            fields: vec![
                KvEntry {
                    key: "a".to_string(),
                    value: "1".to_string(),
                    enabled: true,
                },
                KvEntry {
                    key: "b".to_string(),
                    value: "2".to_string(),
                    enabled: false,
                },
            ],
            ..Default::default()
        };
        let generated = generate_curl(request.clone()).unwrap();
        assert!(generated.contains("--data-urlencode 'a=1'"), "{generated}");
        assert!(!generated.contains("b=2"), "{generated}");

        request.body = RequestBody {
            kind: BodyKind::Multipart,
            multipart_fields: vec![
                MultipartField {
                    key: "note".to_string(),
                    value: "hi".to_string(),
                    enabled: true,
                    ..Default::default()
                },
                // is_file with no file_name falls back to "upload".
                MultipartField {
                    key: "file".to_string(),
                    enabled: true,
                    is_file: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let generated = generate_curl(request).unwrap();
        assert!(generated.contains("--form 'note=hi'"), "{generated}");
        assert!(generated.contains("--form 'file=@upload'"), "{generated}");
    }

    #[test]
    fn form_body_round_trips_through_generate_and_parse() {
        let request = ApiRequest {
            method: "POST".to_string(),
            url: "https://x.dev/submit".to_string(),
            body: RequestBody {
                kind: BodyKind::Form,
                fields: vec![
                    KvEntry {
                        key: "a".to_string(),
                        value: "1".to_string(),
                        enabled: true,
                    },
                    KvEntry {
                        key: "b".to_string(),
                        value: "hello world".to_string(),
                        enabled: true,
                    },
                ],
                ..Default::default()
            },
            ..Default::default()
        };

        let parsed = parse_curl(&generate_curl(request).unwrap()).unwrap();
        assert_eq!(parsed.method, "POST");
        assert_eq!(parsed.body.kind, BodyKind::Form);
        assert_eq!(parsed.body.fields.len(), 2);
        assert_eq!(parsed.body.fields[0].key, "a");
        assert_eq!(parsed.body.fields[1].value, "hello world");
    }
}

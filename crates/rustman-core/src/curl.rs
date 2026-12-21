//! Import of `curl` command lines (as copied from browser dev tools or docs).

use crate::model::*;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CurlError {
    #[error("Could not split the command: {0}")]
    Syntax(String),
    #[error("No URL found in the cURL command")]
    MissingUrl,
}

/// Flags that take no argument and are ignored.
const IGNORED_FLAGS: &[&str] = &[
    "-L",
    "--location",
    "-k",
    "--insecure",
    "-s",
    "--silent",
    "-S",
    "--show-error",
    "-v",
    "--verbose",
    "-i",
    "--include",
    "--compressed",
    "-f",
    "--fail",
    "--http1.0",
    "--http1.1",
    "--http2",
    "--http2-prior-knowledge",
    "-N",
    "--no-buffer",
    "-#",
    "--progress-bar",
    "-g",
    "--globoff",
    "-sS",
    "-Ss",
    "-sL",
    "-Ls",
    "-kL",
    "-Lk",
];

/// Flags that take an argument which is ignored.
const IGNORED_WITH_ARG: &[&str] = &[
    "-o",
    "--output",
    "-m",
    "--max-time",
    "--connect-timeout",
    "-x",
    "--proxy",
    "--retry",
    "-w",
    "--write-out",
    "--cacert",
    "--cert",
    "-E",
    "--key",
    "--resolve",
    "-c",
    "--cookie-jar",
    "--limit-rate",
    "--max-redirs",
    "-T",
    "--upload-file",
];

/// Parses a cURL command into a request.
pub fn parse_curl(command: &str) -> Result<Request, CurlError> {
    // Join line continuations (POSIX `\`, Windows cmd `^`, PowerShell `` ` ``).
    let joined = command
        .replace("\\\r\n", " ")
        .replace("\\\n", " ")
        .replace("^\r\n", " ")
        .replace("^\n", " ")
        .replace("`\r\n", " ")
        .replace("`\n", " ");
    let tokens = shell_words::split(joined.trim()).map_err(|e| CurlError::Syntax(e.to_string()))?;
    let mut it = tokens.into_iter().peekable();
    if it
        .peek()
        .is_some_and(|t| t == "curl" || t.ends_with("/curl") || t.eq_ignore_ascii_case("curl.exe"))
    {
        it.next();
    }

    let mut method: Option<Method> = None;
    let mut url: Option<String> = None;
    let mut headers: Vec<KeyValue> = Vec::new();
    let mut data: Vec<String> = Vec::new();
    let mut urlencode: Vec<KeyValue> = Vec::new();
    let mut form: Vec<FormField> = Vec::new();
    let mut auth = Auth::default();
    let mut get_mode = false;
    let mut head = false;

    while let Some(tok) = it.next() {
        // Support --opt=value.
        let (flag, inline): (String, Option<String>) = if tok.starts_with("--") {
            match tok.split_once('=') {
                Some((f, v)) => (f.to_string(), Some(v.to_string())),
                None => (tok.clone(), None),
            }
        } else if tok.starts_with('-') && tok.len() > 2 && takes_arg(&tok[..2]) {
            // Short flag with attached value: -XPOST, -HAccept:x
            (tok[..2].to_string(), Some(tok[2..].to_string()))
        } else {
            (tok.clone(), None)
        };
        let arg = |it: &mut std::iter::Peekable<std::vec::IntoIter<String>>| -> String {
            inline.clone().or_else(|| it.next()).unwrap_or_default()
        };
        match flag.as_str() {
            "-X" | "--request" => method = Method::parse(&arg(&mut it)),
            "-H" | "--header" => {
                let h = arg(&mut it);
                if let Some((k, v)) = h.split_once(':') {
                    headers.push(KeyValue::new(k.trim(), v.trim()));
                }
            }
            "-d" | "--data" | "--data-ascii" | "--data-raw" | "--data-binary" => {
                data.push(arg(&mut it))
            }
            "--json" => {
                data.push(arg(&mut it));
                if !headers
                    .iter()
                    .any(|h| h.key.eq_ignore_ascii_case("content-type"))
                {
                    headers.push(KeyValue::new("Content-Type", "application/json"));
                }
                if !headers.iter().any(|h| h.key.eq_ignore_ascii_case("accept")) {
                    headers.push(KeyValue::new("Accept", "application/json"));
                }
            }
            "--data-urlencode" => {
                let d = arg(&mut it);
                match d.split_once('=') {
                    Some((k, v)) => urlencode.push(KeyValue::new(k, v)),
                    None => urlencode.push(KeyValue::new(d.trim_start_matches('='), "")),
                }
            }
            "-F" | "--form" | "--form-string" => {
                let f = arg(&mut it);
                if let Some((k, v)) = f.split_once('=') {
                    if let Some(path) = v.strip_prefix('@').filter(|_| flag != "--form-string") {
                        // Drop ";type=..." / ";filename=..." modifiers.
                        let path = path.split(';').next().unwrap_or(path);
                        form.push(FormField::file(k, path.trim_matches('"')));
                    } else {
                        form.push(FormField::text(k, v));
                    }
                }
            }
            "-u" | "--user" => {
                let u = arg(&mut it);
                let (user, pass) = u.split_once(':').unwrap_or((u.as_str(), ""));
                auth = Auth::basic(user, pass);
            }
            "-A" | "--user-agent" => headers.push(KeyValue::new("User-Agent", arg(&mut it))),
            "-b" | "--cookie" => headers.push(KeyValue::new("Cookie", arg(&mut it))),
            "-e" | "--referer" => headers.push(KeyValue::new("Referer", arg(&mut it))),
            "-G" | "--get" => get_mode = true,
            "-I" | "--head" => head = true,
            "--url" => url = Some(arg(&mut it)),
            f if IGNORED_FLAGS.contains(&f) => {}
            f if IGNORED_WITH_ARG.contains(&f) => {
                let _ = arg(&mut it);
            }
            f if f.starts_with('-') && f.len() > 1 => {} // unknown flag: skip
            _ => {
                if url.is_none() {
                    url = Some(tok);
                }
            }
        }
    }

    let url = url.ok_or(CurlError::MissingUrl)?;
    let mut req = Request::new(Method::Get, url);

    let content_type = headers
        .iter()
        .find(|h| h.key.eq_ignore_ascii_case("content-type"))
        .map(|h| h.value.to_ascii_lowercase());

    if get_mode {
        // -G moves data into the query string.
        let mut extra: Vec<KeyValue> = data
            .iter()
            .flat_map(|d| crate::urlparams::parse_query(d))
            .collect();
        extra.append(&mut urlencode);
        let mut params = req.params.clone();
        params.extend(extra);
        req.params = params;
        req.sync_url_from_params();
        data.clear();
    }

    if !form.is_empty() {
        req.body = Body::form_data(form);
        // curl sets the boundary itself; a copied Content-Type would break it.
        headers.retain(|h| {
            !h.key.eq_ignore_ascii_case("content-type") || !h.value.contains("multipart")
        });
    } else if !urlencode.is_empty() {
        let mut fields: Vec<KeyValue> = data
            .iter()
            .flat_map(|d| crate::urlparams::parse_query(d))
            .collect();
        fields.extend(urlencode);
        req.body = Body::urlencoded(fields);
    } else if !data.is_empty() {
        let text = data.join("&");
        let trimmed = text.trim_start();
        let is_json = content_type.as_deref().is_some_and(|c| c.contains("json"))
            || (content_type.is_none() && (trimmed.starts_with('{') || trimmed.starts_with('[')));
        let is_xml = content_type.as_deref().is_some_and(|c| c.contains("xml"))
            || (content_type.is_none() && trimmed.starts_with('<'));
        let is_form = content_type
            .as_deref()
            .map_or(!is_json && !is_xml && looks_like_form(&text), |c| {
                c.contains("x-www-form-urlencoded") && looks_like_form(&text)
            });
        req.body = if is_json {
            Body::raw(RawLanguage::Json, text)
        } else if is_xml {
            Body::raw(RawLanguage::Xml, text)
        } else if is_form {
            Body::urlencoded(crate::urlparams::parse_query(&text))
        } else {
            Body::raw(RawLanguage::Text, text)
        };
    }

    let has_body = req.body.mode != BodyMode::None;
    req.method = match (method, head) {
        (Some(m), _) => m,
        (None, true) => Method::Head,
        (None, false) if has_body => Method::Post,
        _ => Method::Get,
    };
    req.headers = headers;
    req.auth = auth;
    req.name = req.url.clone();
    Ok(req)
}

fn takes_arg(short: &str) -> bool {
    matches!(
        short,
        "-X" | "-H" | "-d" | "-F" | "-u" | "-A" | "-b" | "-e" | "-o" | "-m" | "-x" | "-w"
    )
}

fn looks_like_form(text: &str) -> bool {
    !text.is_empty()
        && text.split('&').all(|p| {
            p.split_once('=')
                .is_some_and(|(k, _)| !k.is_empty() && !k.contains(char::is_whitespace))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curl_import_json_post_with_headers() {
        let cmd = r#"curl -X POST 'https://api.example.com/v1/users?verbose=true' \
  -H 'Content-Type: application/json' \
  -H "Authorization: Bearer abc" \
  --data-raw '{"name":"Ann","age":3}' --compressed"#;
        let r = parse_curl(cmd).unwrap();
        assert_eq!(r.method, Method::Post);
        assert_eq!(r.url, "https://api.example.com/v1/users?verbose=true");
        assert_eq!(r.params, vec![KeyValue::new("verbose", "true")]);
        assert_eq!(r.headers.len(), 2);
        assert_eq!(r.headers[1], KeyValue::new("Authorization", "Bearer abc"));
        assert_eq!(r.body.mode, BodyMode::Raw);
        assert_eq!(r.body.raw_language, RawLanguage::Json);
        assert_eq!(r.body.raw, r#"{"name":"Ann","age":3}"#);
    }

    #[test]
    fn curl_import_defaults_and_basic_auth() {
        let r = parse_curl("curl example.com/ping -u bob:pw -I").unwrap();
        assert_eq!(r.method, Method::Head);
        assert_eq!(r.url, "example.com/ping");
        assert_eq!(r.auth, Auth::basic("bob", "pw"));

        let r = parse_curl("curl https://x.test -d a=1 -d b=2").unwrap();
        assert_eq!(r.method, Method::Post);
        assert_eq!(r.body.mode, BodyMode::UrlEncoded);
        assert_eq!(
            r.body.urlencoded,
            vec![KeyValue::new("a", "1"), KeyValue::new("b", "2")]
        );
    }

    #[test]
    fn curl_import_forms_get_mode_and_attached_flags() {
        let r = parse_curl(
            "curl -XPUT --url=https://x.test/up -F name=cat -F 'file=@/tmp/a b.png;type=image/png'",
        )
        .unwrap();
        assert_eq!(r.method, Method::Put);
        assert_eq!(r.url, "https://x.test/up");
        assert_eq!(
            r.body.form_data,
            vec![
                FormField::text("name", "cat"),
                FormField::file("file", "/tmp/a b.png")
            ]
        );

        let r =
            parse_curl("curl -G https://x.test/s?x=0 -d q=rust --data-urlencode 'n=a b'").unwrap();
        assert_eq!(r.method, Method::Get);
        assert_eq!(r.url, "https://x.test/s?x=0&q=rust&n=a b");
        assert_eq!(r.body.mode, BodyMode::None);
    }

    #[test]
    fn curl_import_windows_continuations_and_errors() {
        let r = parse_curl("curl ^\n  \"https://x.test\" ^\n  -H \"Accept: text/plain\"").unwrap();
        assert_eq!(r.url, "https://x.test");
        assert_eq!(r.headers, vec![KeyValue::new("Accept", "text/plain")]);
        assert_eq!(parse_curl("curl -H 'A: b'"), Err(CurlError::MissingUrl));
        assert!(matches!(
            parse_curl("curl 'unterminated"),
            Err(CurlError::Syntax(_))
        ));
    }
}

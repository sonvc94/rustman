//! Keeps the Params table and the URL query string in sync.
//!
//! The URL is treated as plain text (it may contain `{{variables}}` and is
//! therefore not always a valid URL); values are not percent-decoded so the
//! table shows exactly what the URL bar shows.

use crate::model::KeyValue;

/// Splits `url` into (base, query, fragment). Query and fragment exclude
/// their `?` / `#` markers.
pub fn split_url(url: &str) -> (&str, Option<&str>, Option<&str>) {
    let (rest, fragment) = match url.find('#') {
        Some(i) => (&url[..i], Some(&url[i + 1..])),
        None => (url, None),
    };
    match rest.find('?') {
        Some(i) => (&rest[..i], Some(&rest[i + 1..]), fragment),
        None => (rest, None, fragment),
    }
}

/// Parses a raw query string into enabled key/value rows.
pub fn parse_query(query: &str) -> Vec<KeyValue> {
    query
        .split('&')
        .filter(|s| !s.is_empty())
        .map(|pair| match pair.find('=') {
            Some(i) => KeyValue::new(&pair[..i], &pair[i + 1..]),
            None => KeyValue::new(pair, ""),
        })
        .collect()
}

/// Derives the params table from the URL. Enabled rows are taken from the
/// query string (reusing descriptions of rows at the same position);
/// disabled rows of `previous` are kept in their positions.
pub fn params_from_url(url: &str, previous: &[KeyValue]) -> Vec<KeyValue> {
    let parsed = split_url(url).1.map(parse_query).unwrap_or_default();
    let mut parsed = parsed.into_iter();
    let mut out = Vec::new();
    for old in previous {
        if old.enabled {
            if let Some(mut p) = parsed.next() {
                p.description = old.description.clone();
                out.push(p);
            }
        } else {
            out.push(old.clone());
        }
    }
    out.extend(parsed);
    out
}

/// Builds the query string from enabled rows.
pub fn build_query(params: &[KeyValue]) -> String {
    params
        .iter()
        .filter(|p| p.enabled && !p.is_blank())
        .map(|p| {
            if p.value.is_empty() {
                p.key.clone()
            } else {
                format!("{}={}", p.key, p.value)
            }
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// Returns `url` with its query replaced by the enabled `params`.
pub fn url_with_params(url: &str, params: &[KeyValue]) -> String {
    let (base, _, fragment) = split_url(url);
    let query = build_query(params);
    let mut out = base.to_string();
    if !query.is_empty() {
        out.push('?');
        out.push_str(&query);
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(f);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_query_into_params() {
        let p = params_from_url("https://a.test/x?q=rust&page=2&flag#top", &[]);
        assert_eq!(p.len(), 3);
        assert_eq!(p[0], KeyValue::new("q", "rust"));
        assert_eq!(p[1], KeyValue::new("page", "2"));
        assert_eq!(p[2], KeyValue::new("flag", ""));
    }

    #[test]
    fn params_rebuild_url_and_keep_fragment() {
        let params = vec![
            KeyValue::new("a", "1"),
            KeyValue::new("b", "{{v}}").disabled(),
            KeyValue::new("c", ""),
        ];
        assert_eq!(
            url_with_params("http://h/p?old=1#frag", &params),
            "http://h/p?a=1&c#frag"
        );
        assert_eq!(url_with_params("http://h/p?x=1", &[]), "http://h/p");
    }

    #[test]
    fn editing_url_keeps_disabled_rows() {
        let prev = vec![
            KeyValue::new("a", "1"),
            KeyValue::new("off", "x").disabled(),
            KeyValue::new("b", "2"),
        ];
        let p = params_from_url("http://h/?a=9", &prev);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0], KeyValue::new("a", "9"));
        assert!(!p[1].enabled);
        assert_eq!(p[1].key, "off");
    }

    #[test]
    fn roundtrip_with_variables() {
        let url = "{{base}}/items?id={{id}}&q=a b";
        let p = params_from_url(url, &[]);
        assert_eq!(url_with_params(url, &p), url);
    }
}

//! Syntax colouring for JSON bodies and `{{variable}}` highlighting.

use crate::theme::Colors;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId};
use rustman_core::VarContext;
use rustman_core::vars::find_vars;

/// Pretty-prints JSON (keeping key order); `None` if `text` is not JSON.
pub fn pretty_json(text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    serde_json::to_string_pretty(&v).ok()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Token {
    Key,
    Str,
    Num,
    Literal,
    Punct,
}

/// Splits JSON text into coloured spans (byte ranges). Tolerant of
/// invalid input: unknown characters are punctuation.
pub fn json_tokens(text: &str) -> Vec<(std::ops::Range<usize>, Token)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' {
            let start = i;
            i += 1;
            while i < b.len() && b[i] != b'"' {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(b.len());
            // A string followed by ':' is an object key.
            let mut j = i;
            while j < b.len() && (b[j] == b' ' || b[j] == b'\t') {
                j += 1;
            }
            let kind = if j < b.len() && b[j] == b':' {
                Token::Key
            } else {
                Token::Str
            };
            out.push((start..i, kind));
        } else if c == b'-' || c.is_ascii_digit() {
            let start = i;
            while i < b.len()
                && (b[i].is_ascii_digit() || matches!(b[i], b'-' | b'+' | b'.' | b'e' | b'E'))
            {
                i += 1;
            }
            out.push((start..i, Token::Num));
        } else if c.is_ascii_alphabetic() {
            let start = i;
            while i < b.len() && b[i].is_ascii_alphabetic() {
                i += 1;
            }
            out.push((start..i, Token::Literal));
        } else {
            let start = i;
            // Advance by a whole UTF-8 character.
            i += text[i..].chars().next().map_or(1, char::len_utf8);
            out.push((start..i, Token::Punct));
        }
    }
    out
}

pub fn json_job(text: &str, colors: &Colors, font: FontId, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob {
        text: text.to_owned(),
        ..Default::default()
    };
    job.wrap.max_width = wrap_width;
    let mut last: Option<(usize, usize, Color32)> = None;
    let push = |job: &mut LayoutJob, range: std::ops::Range<usize>, color: Color32| {
        let range = egui::text::ByteIndex(range.start)..egui::text::ByteIndex(range.end);
        job.sections.push(egui::text::LayoutSection::new(
            range,
            TextFormat::simple(font.clone(), color),
        ));
    };
    for (range, tok) in json_tokens(text) {
        let color = match tok {
            Token::Key => colors.json_key,
            Token::Str => colors.json_string,
            Token::Num => colors.json_number,
            Token::Literal => colors.json_literal,
            Token::Punct => colors.text,
        };
        // Merge adjacent spans of the same colour to keep the job small.
        match last {
            Some((s, e, c)) if c == color && e == range.start => last = Some((s, range.end, c)),
            Some((s, e, c)) => {
                push(&mut job, s..e, c);
                last = Some((range.start, range.end, color));
            }
            None => last = Some((range.start, range.end, color)),
        }
    }
    if let Some((s, e, c)) = last {
        push(&mut job, s..e, c);
    }
    job
}

pub fn plain_job(text: &str, color: Color32, font: FontId, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, wrap_width);
    job.wrap.max_width = wrap_width;
    job
}

/// Highlights `{{known}}` and `{{unknown}}` variables in an input field.
pub fn vars_job(
    text: &str,
    vars: &VarContext,
    colors: &Colors,
    font: FontId,
    wrap_width: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let normal = TextFormat::simple(font.clone(), colors.text);
    let mut last = 0;
    for r in find_vars(text) {
        if r.range.start > last {
            job.append(&text[last..r.range.start], 0.0, normal.clone());
        }
        let known = vars.is_defined(&r.name);
        let color = if known {
            colors.var_known
        } else {
            colors.var_unknown
        };
        let mut fmt = TextFormat::simple(font.clone(), color);
        fmt.background = color.linear_multiply(0.12);
        if !known {
            fmt.underline = egui::Stroke::new(1.0, color);
        }
        job.append(&text[r.range.clone()], 0.0, fmt);
        last = r.range.end;
    }
    if last < text.len() || text.is_empty() {
        job.append(&text[last..], 0.0, normal);
    }
    job
}

/// Byte ranges of every ASCII-case-insensitive occurrence of `needle`.
pub fn find_matches(haystack: &str, needle: &str) -> Vec<std::ops::Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    // ASCII lowercasing keeps byte offsets valid for any UTF-8 text.
    let hay = haystack.to_ascii_lowercase();
    let needle = needle.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = hay[from..].find(&needle) {
        let start = from + i;
        out.push(start..start + needle.len());
        from = start + needle.len();
    }
    out
}

/// Paints a background behind `matches` (sorted, non-overlapping); the
/// `current` one gets the stronger colour.
pub fn mark_matches(
    job: &mut LayoutJob,
    matches: &[std::ops::Range<usize>],
    current: usize,
    hit: Color32,
    current_hit: Color32,
) {
    if matches.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(job.sections.len() + matches.len() * 2);
    let mut m = 0;
    for sec in std::mem::take(&mut job.sections) {
        let start = sec.byte_range.start.0;
        let mut pos = start;
        let end = sec.byte_range.end.0;
        while pos < end {
            while m < matches.len() && matches[m].end <= pos {
                m += 1;
            }
            let (piece_end, bg) = match matches.get(m) {
                Some(r) if r.start <= pos => (
                    r.end.min(end),
                    Some(if m == current { current_hit } else { hit }),
                ),
                Some(r) => (r.start.min(end), None),
                None => (end, None),
            };
            let mut piece = sec.clone();
            piece.byte_range = pos.into()..piece_end.into();
            if pos != start {
                piece.leading_space = 0.0;
            }
            if let Some(bg) = bg {
                piece.format.background = bg;
            }
            out.push(piece);
            pos = piece_end;
        }
    }
    job.sections = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_marks_matches() {
        let text = "Hello hello HÉLLO héllo";
        let m = find_matches(text, "HeLLo");
        assert_eq!(m, vec![0..5, 6..11]);
        assert_eq!(&text[m[1].clone()], "hello");
        assert_eq!(
            find_matches(text, "é").len(),
            1,
            "non-ASCII matches exactly"
        );
        assert!(find_matches(text, "").is_empty());

        let mut job = plain_job(text, Color32::WHITE, FontId::monospace(12.0), 100.0);
        mark_matches(&mut job, &m, 1, Color32::YELLOW, Color32::RED);
        let pieces: Vec<(&str, Color32)> = job
            .sections
            .iter()
            .map(|s| {
                (
                    &text[s.byte_range.start.0..s.byte_range.end.0],
                    s.format.background,
                )
            })
            .collect();
        assert_eq!(
            pieces,
            vec![
                ("Hello", Color32::YELLOW),
                (" ", Color32::TRANSPARENT),
                ("hello", Color32::RED),
                (" HÉLLO héllo", Color32::TRANSPARENT),
            ]
        );
    }

    #[test]
    fn tokenizes_keys_strings_numbers_literals() {
        let t = r#"{"a": "x", "n": -1.5e3, "ok": true, "z": null, "u": "é\"q"}"#;
        let toks = json_tokens(t);
        let kinds: Vec<_> = toks
            .iter()
            .filter(|(_, k)| *k != Token::Punct)
            .map(|(r, k)| (&t[r.clone()], *k))
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("\"a\"", Token::Key),
                ("\"x\"", Token::Str),
                ("\"n\"", Token::Key),
                ("-1.5e3", Token::Num),
                ("\"ok\"", Token::Key),
                ("true", Token::Literal),
                ("\"z\"", Token::Key),
                ("null", Token::Literal),
                ("\"u\"", Token::Key),
                ("\"é\\\"q\"", Token::Str),
            ]
        );
    }

    #[test]
    fn pretty_json_keeps_key_order() {
        let p = pretty_json(r#"{"z":1,"a":[true,null]}"#).unwrap();
        assert!(p.find("\"z\"").unwrap() < p.find("\"a\"").unwrap());
        assert!(p.contains("\n  \"a\": [\n"));
        assert!(pretty_json("<xml/>").is_none());
    }
}

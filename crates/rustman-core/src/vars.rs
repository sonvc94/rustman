//! `{{variable}}` substitution with layered scopes.

use crate::model::KeyValue;
use std::collections::BTreeSet;
use std::ops::Range;

/// Maximum depth for variables whose values reference other variables.
const MAX_DEPTH: usize = 8;

/// A `{{name}}` occurrence in a string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarRef {
    pub name: String,
    /// Byte range of the whole `{{name}}` token.
    pub range: Range<usize>,
}

/// Finds all `{{name}}` tokens in `input`.
pub fn find_vars(input: &str) -> Vec<VarRef> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(start) = input[i..].find("{{").map(|s| s + i) {
        let Some(end) = input[start + 2..].find("}}").map(|e| e + start + 2) else {
            break;
        };
        let name = &input[start + 2..end];
        // A nested "{{" means the first one was literal text.
        if let Some(inner) = name.rfind("{{") {
            i = start + 2 + inner;
            continue;
        }
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            out.push(VarRef {
                name: trimmed.to_string(),
                range: start..end + 2,
            });
        }
        i = end + 2;
    }
    out
}

/// Result of resolving a string.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Resolved {
    pub text: String,
    /// Variable names that had no value (left as `{{name}}` in `text`).
    pub unresolved: Vec<String>,
    /// True when a dynamic variable (`{{$guid}}` …) produced part of `text`,
    /// so resolving again gives a different result.
    pub dynamic: bool,
}

/// Ordered variable scopes; earlier scopes win (e.g. environment, then
/// collection, then globals).
#[derive(Debug, Clone, Default)]
pub struct VarContext {
    scopes: Vec<Vec<KeyValue>>,
}

impl VarContext {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a lower-priority scope. Disabled rows are ignored.
    pub fn with_scope(mut self, vars: &[KeyValue]) -> Self {
        self.push_scope(vars);
        self
    }

    pub fn push_scope(&mut self, vars: &[KeyValue]) {
        self.scopes.push(
            vars.iter()
                .filter(|v| v.enabled && !v.key.trim().is_empty())
                .cloned()
                .collect(),
        );
    }

    pub fn lookup(&self, name: &str) -> Option<&str> {
        self.scopes
            .iter()
            .find_map(|s| s.iter().find(|v| v.key.trim() == name))
            .map(|v| v.value.as_str())
    }

    /// True when a scope defines `name` or it is a dynamic variable.
    pub fn is_defined(&self, name: &str) -> bool {
        self.lookup(name).is_some() || crate::dynamic::is_dynamic(name)
    }

    /// Substitutes every known variable; unknown ones stay verbatim.
    pub fn resolve(&self, input: &str) -> Resolved {
        let mut unresolved = BTreeSet::new();
        let mut dynamic = false;
        let text = self.resolve_depth(input, 0, &mut unresolved, &mut dynamic);
        Resolved {
            text,
            unresolved: unresolved.into_iter().collect(),
            dynamic,
        }
    }

    /// Convenience: resolved text only.
    pub fn apply(&self, input: &str) -> String {
        self.resolve(input).text
    }

    fn resolve_depth(
        &self,
        input: &str,
        depth: usize,
        unresolved: &mut BTreeSet<String>,
        dynamic: &mut bool,
    ) -> String {
        let refs = find_vars(input);
        if refs.is_empty() {
            return input.to_string();
        }
        let mut out = String::with_capacity(input.len());
        let mut last = 0;
        for r in refs {
            out.push_str(&input[last..r.range.start]);
            match self.lookup(&r.name) {
                Some(v) if depth < MAX_DEPTH => {
                    out.push_str(&self.resolve_depth(v, depth + 1, unresolved, dynamic))
                }
                Some(v) => out.push_str(v),
                None => match crate::dynamic::generate(&r.name) {
                    Some(v) => {
                        *dynamic = true;
                        out.push_str(&v);
                    }
                    None => {
                        unresolved.insert(r.name.clone());
                        out.push_str(&input[r.range.clone()]);
                    }
                },
            }
            last = r.range.end;
        }
        out.push_str(&input[last..]);
        out
    }

    /// Names referenced in `input` that no scope defines.
    pub fn unresolved_in(&self, input: &str) -> Vec<String> {
        self.resolve(input).unresolved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> VarContext {
        VarContext::new()
            .with_scope(&[
                KeyValue::new("host", "api.example.com"),
                KeyValue::new("token", "env-token"),
                KeyValue::new("off", "x").disabled(),
            ])
            .with_scope(&[
                KeyValue::new("token", "global-token"),
                KeyValue::new("base", "https://{{host}}/v1"),
                KeyValue::new("loop", "{{loop}}"),
            ])
    }

    #[test]
    fn finds_variable_tokens() {
        let v = find_vars("a {{x}} b {{ y }} {{}} {{z");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].name, "x");
        assert_eq!(v[0].range, 2..7);
        assert_eq!(v[1].name, "y");
    }

    #[test]
    fn substitutes_with_scope_priority_and_nesting() {
        let r = ctx().resolve("{{base}}/users?t={{token}}");
        assert_eq!(r.text, "https://api.example.com/v1/users?t=env-token");
        assert!(r.unresolved.is_empty());
    }

    #[test]
    fn reports_unresolved_and_ignores_disabled() {
        let r = ctx().resolve("{{missing}}-{{off}}-{{missing}}");
        assert_eq!(r.text, "{{missing}}-{{off}}-{{missing}}");
        assert_eq!(r.unresolved, vec!["missing".to_string(), "off".to_string()]);
    }

    #[test]
    fn self_reference_terminates() {
        let r = ctx().resolve("{{loop}}");
        assert_eq!(r.text, "{{loop}}");
    }

    #[test]
    fn dynamic_variables_resolve_fresh_each_time() {
        let c = ctx().with_scope(&[KeyValue::new("id", "{{$guid}}")]);
        let input = "{{$guid}}|{{$randomUUID}}|{{$timestamp}}|{{$isoTimestamp}}|{{$randomInt}}|{{$randomEmail}}|{{id}}";
        let a = c.resolve(input);
        let b = c.resolve(input);
        assert!(a.unresolved.is_empty() && a.dynamic, "{a:?}");
        let parts: Vec<&str> = a.text.split('|').collect();
        assert_eq!(parts.len(), 7);
        for uuid in [parts[0], parts[1], parts[6]] {
            assert!(
                uuid::Uuid::parse_str(uuid).is_ok_and(|u| u.get_version_num() == 4),
                "{uuid}"
            );
        }
        let ts: i64 = parts[2].parse().unwrap();
        assert!((ts - chrono::Utc::now().timestamp()).abs() < 5);
        assert!(
            chrono::DateTime::parse_from_rfc3339(parts[3]).is_ok() && parts[3].ends_with('Z'),
            "{}",
            parts[3]
        );
        assert!(parts[4].parse::<u32>().is_ok_and(|n| n <= 1000));
        let (user, domain) = parts[5].split_once('@').unwrap();
        assert!(!user.is_empty() && domain.contains('.'));
        // Fresh per resolution: the UUIDs differ between calls.
        assert_ne!(a.text.split('|').next(), b.text.split('|').next());
        assert!(c.is_defined("$guid") && !c.is_defined("$nope"));
        // A defined variable of the same name wins; unknown $names stay unresolved.
        let o = VarContext::new()
            .with_scope(&[KeyValue::new("$guid", "fixed")])
            .resolve("{{$guid}} {{$nope}}");
        assert_eq!(o.text, "fixed {{$nope}}");
        assert_eq!(o.unresolved, vec!["$nope".to_string()]);
        assert!(!o.dynamic);
    }

    #[test]
    fn nested_braces_use_innermost() {
        let r = ctx().resolve("{{ {{host}}");
        assert_eq!(r.text, "{{ api.example.com");
    }
}

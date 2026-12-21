//! Postman-style dynamic variables such as `{{$guid}}` and `{{$timestamp}}`.
//!
//! They need no definition and produce a fresh value every time they are
//! resolved, so each send (and each load-test iteration) gets new values.

/// Supported dynamic variables and what they produce.
pub const DYNAMIC_VARS: [(&str, &str); 6] = [
    ("$guid", "a random v4 UUID"),
    ("$timestamp", "the current Unix time in seconds"),
    (
        "$isoTimestamp",
        "the current UTC time in ISO 8601 with milliseconds",
    ),
    ("$randomInt", "a random integer between 0 and 1000"),
    ("$randomUUID", "a random v4 UUID"),
    ("$randomEmail", "a random e-mail address"),
];

/// Description of a dynamic variable, or `None` when `name` is not one.
pub fn describe(name: &str) -> Option<&'static str> {
    DYNAMIC_VARS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, d)| *d)
}

pub fn is_dynamic(name: &str) -> bool {
    describe(name).is_some()
}

/// 128 random bits (uuid's v4 generator is backed by the OS RNG).
fn random_u128() -> u128 {
    uuid::Uuid::new_v4().as_u128()
}

const FIRST: [&str; 16] = [
    "alex", "maria", "sam", "linh", "jordan", "nina", "omar", "chen", "lucas", "emma", "minh",
    "sara", "noah", "mai", "leo", "ava",
];
const LAST: [&str; 16] = [
    "nguyen", "smith", "tran", "garcia", "le", "brown", "pham", "kim", "jones", "hoang", "lopez",
    "wang", "miller", "vo", "davis", "dang",
];
const DOMAINS: [&str; 4] = [
    "example.com",
    "example.net",
    "example.org",
    "mail.example.com",
];

/// Generates a fresh value for a dynamic variable.
pub fn generate(name: &str) -> Option<String> {
    Some(match name {
        "$guid" | "$randomUUID" => uuid::Uuid::new_v4().to_string(),
        "$timestamp" => chrono::Utc::now().timestamp().to_string(),
        "$isoTimestamp" => chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        "$randomInt" => (random_u128() % 1001).to_string(),
        "$randomEmail" => {
            let r = random_u128();
            let first = FIRST[(r & 0xf) as usize];
            let last = LAST[((r >> 4) & 0xf) as usize];
            let domain = DOMAINS[((r >> 8) & 0x3) as usize];
            let n = (r >> 16) % 100;
            format!("{first}.{last}{n}@{domain}")
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_variable_generates() {
        for (name, _) in DYNAMIC_VARS {
            assert!(generate(name).is_some_and(|v| !v.is_empty()), "{name}");
        }
        assert!(generate("$nope").is_none());
        assert!(!is_dynamic("guid"));
    }
}

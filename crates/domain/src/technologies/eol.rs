//! An answer of the end-of-life source (RFC 0008 §6.3, threat T8):
//! `GET {eol_url}/api/v1/products/{product}` of endoflife.date [R8]. Read
//! strictly: 512 KiB at most, a `schema_version` of major `1` or nothing,
//! 512 releases at most, every kept string bounded.

use jiff::civil::Date;
use serde::Deserialize;

/// Largest answer read (rust's is about 40 KiB with its hundred releases).
pub const MAX_BYTES: usize = 512 * 1024;
pub const MAX_RELEASES: usize = 512;
const MAX_CYCLE: usize = 32;

/// One cycle of a product, as the source says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EolRelease {
    /// The cycle (`1.84`, `26`, `3.12`).
    pub name: String,
    pub is_eol: bool,
    pub eol_from: Option<Date>,
    pub is_maintained: bool,
    /// Its latest version (`1.84.1`).
    pub latest: Option<String>,
}

/// Why an answer is refused: `runtime-eol` is then « inconnu ».
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EolError {
    #[error("answer larger than {MAX_BYTES} bytes")]
    TooLarge,
    #[error("unexpected answer")]
    Shape,
    #[error("schema_version {0:?} is not 1.x")]
    Schema(String),
}

#[derive(Deserialize)]
struct Answer {
    schema_version: String,
    result: Product,
}

#[derive(Deserialize)]
struct Product {
    releases: Vec<Release>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Release {
    name: String,
    is_eol: bool,
    #[serde(default)]
    eol_from: Option<String>,
    #[serde(default)]
    is_maintained: bool,
    #[serde(default)]
    latest: Option<Latest>,
}

#[derive(Deserialize)]
struct Latest {
    name: String,
}

pub fn parse(bytes: &[u8]) -> Result<Vec<EolRelease>, EolError> {
    if bytes.len() > MAX_BYTES {
        return Err(EolError::TooLarge);
    }
    let answer: Answer = serde_json::from_slice(bytes).map_err(|_| EolError::Shape)?;
    if answer.schema_version.split('.').next() != Some("1") {
        return Err(EolError::Schema(
            answer.schema_version.chars().take(16).collect(),
        ));
    }
    Ok(answer
        .result
        .releases
        .into_iter()
        .filter(|r| !r.name.is_empty() && r.name.len() <= MAX_CYCLE)
        .take(MAX_RELEASES)
        .map(|r| EolRelease {
            // An unreadable date is no date: the cycle is still known.
            eol_from: r.eol_from.as_deref().and_then(|d| d.parse().ok()),
            latest: r
                .latest
                .map(|l| l.name)
                .filter(|n| n.len() <= MAX_CYCLE * 2),
            name: r.name,
            is_eol: r.is_eol,
            is_maintained: r.is_maintained,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUST: &str = include_str!("../../tests/fixtures/eol-rust.json");

    #[test]
    fn the_recorded_rust_answer_parses() {
        let r = parse(RUST.as_bytes()).unwrap();
        let c = r.iter().find(|r| r.name == "1.84").unwrap();
        assert!(c.is_eol && !c.is_maintained);
        assert_eq!(c.eol_from, Some("2025-02-20".parse().unwrap()));
        assert_eq!(c.latest.as_deref(), Some("1.84.1"));
    }

    /// T8: invalid, giant or `2.x` answers are refused, never guessed.
    #[test]
    fn a_lying_or_hostile_answer_is_refused() {
        assert_eq!(parse(b"{not json"), Err(EolError::Shape));
        assert_eq!(parse(b"[]"), Err(EolError::Shape));
        let v2 = RUST.replacen("\"1.2.1\"", "\"2.0.0\"", 1);
        assert_eq!(parse(v2.as_bytes()), Err(EolError::Schema("2.0.0".into())));
        let big = format!("{RUST}{}", " ".repeat(MAX_BYTES));
        assert_eq!(parse(big.as_bytes()), Err(EolError::TooLarge));
        let no_flag = r#"{"schema_version":"1.2.1","result":{"releases":[{"name":"1.84"}]}}"#;
        assert_eq!(parse(no_flag.as_bytes()), Err(EolError::Shape));
        let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
        assert_eq!(parse(deep.as_bytes()), Err(EolError::Shape));
    }

    #[test]
    fn releases_and_strings_are_bounded() {
        let many: Vec<String> = (0..600)
            .map(|i| format!(r#"{{"name":"1.{i}","isEol":true}}"#))
            .collect();
        let json = format!(
            r#"{{"schema_version":"1.2.1","result":{{"releases":[{},{{"name":"{}","isEol":false}}]}}}}"#,
            many.join(","),
            "x".repeat(40)
        );
        let r = parse(json.as_bytes()).unwrap();
        assert_eq!(r.len(), MAX_RELEASES);
    }
}

//! The Prometheus text exposition format, as Uptime Kuma's `/metrics`
//! serves it (RFC 0019 §6.2, [R10]): `name{label="value",…} value
//! [timestamp]`, `#` lines skipped. Bounded before anything is read
//! (1 MiB, 10 000 lines, 64 labels a sample), never trusted: a line that
//! does not parse makes the whole answer refused (threat T7). Fuzzed
//! (`prometheus_text`).

use std::collections::BTreeMap;

pub const MAX_BYTES: usize = 1024 * 1024;
pub const MAX_LINES: usize = 10_000;

/// One sample: its metric name, its labels, its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub name: String,
    pub labels: BTreeMap<String, String>,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PromError {
    #[error("answer larger than {MAX_BYTES} bytes")]
    TooLarge,
    #[error("answer longer than {MAX_LINES} lines")]
    TooLong,
    #[error("unexpected answer")]
    Shape,
}

fn name_ok(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b':')
        && !s.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

/// `label="value",…}` → the labels and what follows the `}`.
fn labels(mut rest: &str) -> Result<(BTreeMap<String, String>, &str), PromError> {
    let mut out = BTreeMap::new();
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix('}') {
            return Ok((out, after));
        }
        let (key, after) = rest.split_once('=').ok_or(PromError::Shape)?;
        let key = key.trim();
        if !name_ok(key) || out.len() >= crate::alerts::MAX_LABELS {
            return Err(PromError::Shape);
        }
        let mut chars = after
            .strip_prefix('"')
            .ok_or(PromError::Shape)?
            .char_indices();
        let mut value = String::new();
        let end = loop {
            match chars.next().ok_or(PromError::Shape)? {
                (i, '"') => break i,
                (_, '\\') => match chars.next().ok_or(PromError::Shape)?.1 {
                    'n' => value.push('\n'),
                    c @ ('\\' | '"') => value.push(c),
                    _ => return Err(PromError::Shape),
                },
                (_, c) => value.push(c),
            }
        };
        out.insert(key.to_owned(), value);
        // After the closing quote of a value that started one byte in.
        rest = after.get(end.saturating_add(2)..).ok_or(PromError::Shape)?;
        rest = rest.trim_start();
        rest = rest.strip_prefix(',').unwrap_or(rest);
    }
}

/// Every sample of an answer, or why it is refused.
pub fn parse(body: &[u8]) -> Result<Vec<Sample>, PromError> {
    if body.len() > MAX_BYTES {
        return Err(PromError::TooLarge);
    }
    let text = std::str::from_utf8(body).map_err(|_| PromError::Shape)?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if n >= MAX_LINES {
            return Err(PromError::TooLong);
        }
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let split = line.find(['{', ' ', '\t']).ok_or(PromError::Shape)?;
        let (name, rest) = line.split_at(split);
        if !name_ok(name) {
            return Err(PromError::Shape);
        }
        let (labels, rest) = match rest.strip_prefix('{') {
            Some(r) => labels(r)?,
            None => (BTreeMap::new(), rest),
        };
        let value = rest
            .split_whitespace()
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .ok_or(PromError::Shape)?;
        out.push(Sample {
            name: name.to_owned(),
            labels,
            value,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_read_with_their_labels() {
        let text = "# HELP monitor_status x\n# TYPE monitor_status gauge\nmonitor_status{monitor_name=\"team-weebo/weebo-portail\",monitor_url=\"https://a\\\"b\"} 0\nup 1 1700000000\n";
        let s = parse(text.as_bytes()).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].name, "monitor_status");
        assert_eq!(s[0].labels["monitor_name"], "team-weebo/weebo-portail");
        assert_eq!(s[0].labels["monitor_url"], "https://a\"b");
        assert_eq!(s[0].value, 0.0);
        assert!(s[1].labels.is_empty());
    }

    /// T7: bounded before reading; a broken line refuses the answer.
    #[test]
    fn a_broken_or_huge_answer_is_refused() {
        assert_eq!(parse(&vec![b'#'; MAX_BYTES + 1]), Err(PromError::TooLarge));
        assert_eq!(
            parse("up 1\n".repeat(MAX_LINES + 1).as_bytes()),
            Err(PromError::TooLong)
        );
        for bad in [
            "x{a=\"1\" 0",
            "x{a=1} 0",
            "x{a=\"\\q\"} 0",
            "x{=\"1\"} 0",
            "1x 0",
            "x not-a-number",
            "x",
            "<html>",
        ] {
            assert_eq!(parse(bad.as_bytes()), Err(PromError::Shape), "{bad}");
        }
        let many: String = (0..70).map(|i| format!("l{i}=\"v\",")).collect();
        assert_eq!(
            parse(format!("x{{{many}}} 1").as_bytes()),
            Err(PromError::Shape)
        );
        assert_eq!(parse(&[0xff, 0xfe]), Err(PromError::Shape));
    }
}

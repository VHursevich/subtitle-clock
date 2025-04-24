//! Subtitle timeline editing with integer milliseconds.
pub mod alignment;
pub mod audit;
pub mod document;
pub mod timeline;
fn parse(s: &str) -> Result<i64, &'static str> {
    let b = s.as_bytes();
    if b.len() != 12 || b[2] != b':' || b[5] != b':' || b[8] != b',' || !s.is_ascii() {
        return Err("time format");
    }
    let digits = |part: &str| -> Result<i64, &'static str> {
        if !part.bytes().all(|c| c.is_ascii_digit()) {
            return Err("expected digits");
        }
        part.parse().map_err(|_| "invalid number")
    };
    let (h, m, sec, ms) = (
        digits(&s[..2])?,
        digits(&s[3..5])?,
        digits(&s[6..8])?,
        digits(&s[9..])?,
    );
    if m >= 60 || sec >= 60 {
        return Err("range");
    }
    Ok(((h * 60 + m) * 60 + sec) * 1000 + ms)
}
fn format_ms(t: i64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        t / 3600000,
        t / 60000 % 60,
        t / 1000 % 60,
        t % 1000
    )
}
pub fn shift(s: &str, ms: i64) -> Result<Option<String>, &'static str> {
    let (a, b) = s.split_once(" --> ").ok_or("missing arrow")?;
    let add = |p: &str| parse(p)?.checked_add(ms).ok_or("overflow");
    let (a, b) = (add(a)?, add(b)?);
    if a >= b || b >= 360000000 {
        return Err("invalid interval");
    }
    if b <= 0 {
        return Ok(None);
    }
    Ok(Some(format!(
        "{} --> {}",
        format_ms(a.max(0)),
        format_ms(b)
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edge() {
        let s = "00:00:59,999 --> 00:01:00,001";
        assert_eq!(
            shift(s, 1).unwrap().unwrap(),
            "00:01:00,000 --> 00:01:00,002"
        );
        assert_eq!(shift(s, -60001), Ok(None));
    }
    #[test]
    fn roundtrip() {
        for n in [0, 1, 59999, 3600000, 359999999] {
            assert_eq!(parse(&format_ms(n)), Ok(n));
        }
    }
    #[test]
    fn bad() {
        assert!(parse("00:60:09,021").is_err());
        assert!(shift("x", 3).is_err());
    }
}

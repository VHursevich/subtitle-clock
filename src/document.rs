//! A deliberately small subtitle interchange format.
//!
//! Preserve line breaks and cue payloads. Refuse metadata we cannot keep so
//! converting formats never silently drops styling or positioning directives.
use crate::{format_ms, parse};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Srt,
    Vtt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub start: i64,
    pub end: i64,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Document {
    pub format: Format,
    pub cues: Vec<Cue>,
}

fn stamp(input: &str, format: Format) -> Result<i64, &'static str> {
    match format {
        Format::Srt => parse(input),
        Format::Vtt => {
            if input.contains(',') {
                return Err("use a dot in WebVTT timestamps");
            }
            let full = match input.len() {
                9 => format!("00:{input}"),
                12 => input.to_owned(),
                _ => return Err("expected [HH:]MM:SS.mmm"),
            };
            parse(&full.replace('.', ","))
        }
    }
}

fn cue(block: &[(usize, &str)], format: Format) -> Result<Cue, String> {
    let (line, first) = block[0];
    let timing = if format == Format::Srt {
        if !first.bytes().all(|c| c.is_ascii_digit()) {
            return Err(format!("line {line}: expected a numeric SRT cue number"));
        }
        1
    } else {
        if !first.contains("-->") {
            return Err(format!(
                "line {line}: named cues, notes and style blocks are unsupported"
            ));
        }
        0
    };
    let (where_at, time) = *block
        .get(timing)
        .ok_or_else(|| format!("line {line}: missing interval"))?;
    let fields: Vec<_> = time.split_whitespace().collect();
    if fields.len() != 3 || fields[1] != "-->" {
        return Err(format!(
            "line {where_at}: expected START --> END without cue settings"
        ));
    }
    let at = |s| stamp(s, format).map_err(|why| format!("line {where_at}: {why}"));
    let start = at(fields[0])?;
    let end = at(fields[2])?;
    if end <= start {
        return Err(format!("line {where_at}: cue must have positive duration"));
    }
    let lines = &block[timing + 1..];
    if lines.is_empty() {
        return Err(format!("line {where_at}: missing caption text"));
    }
    for &(number, text) in lines {
        if text.contains("-->") {
            return Err(format!(
                "line {number}: unexpected arrow in text, missing blank line?"
            ));
        }
    }
    Ok(Cue {
        start,
        end,
        text: lines.iter().map(|(_, s)| *s).collect::<Vec<_>>().join("\n"),
    })
}

impl Document {
    pub fn read(input: &str) -> Result<Self, String> {
        let input = input.strip_prefix('\u{feff}').unwrap_or(input);
        if input.contains('\0') {
            return Err("expected UTF-8 subtitle text".into());
        }
        let mut lines = input
            .lines()
            .enumerate()
            .map(|(i, l)| (i + 1, l))
            .peekable();
        let format = match lines.peek() {
            Some((_, "WEBVTT")) => {
                lines.next();
                if let Some((line, text)) = lines.next() {
                    if !text.trim().is_empty() {
                        return Err(format!("line {line}: expected a blank line after WEBVTT"));
                    }
                }
                Format::Vtt
            }
            _ => Format::Srt,
        };
        let mut cues = Vec::new();
        let mut block = Vec::new();
        for (number, line) in lines {
            if line.trim().is_empty() {
                if !block.is_empty() {
                    cues.push(cue(&block, format)?);
                    block.clear();
                }
            } else {
                block.push((number, line));
            }
        }
        if !block.is_empty() {
            cues.push(cue(&block, format)?);
        }
        if cues.is_empty() {
            return Err("no cues".into());
        }
        Ok(Self { format, cues })
    }

    pub fn render(&self, format: Format) -> String {
        let show = |ms| match format {
            Format::Srt => format_ms(ms),
            Format::Vtt => format_ms(ms).replace(',', "."),
        };
        let mut output = String::new();
        if format == Format::Vtt {
            output.push_str("WEBVTT\n\n");
        }
        for (idx, cue) in self.cues.iter().enumerate() {
            if idx > 0 {
                output.push('\n');
            }
            if format == Format::Srt {
                output.push_str(&format!("{}\n", idx + 1));
            }
            output.push_str(&format!(
                "{} --> {}\n{}\n",
                show(cue.start),
                show(cue.end),
                cue.text
            ));
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bom_crlf_and_unicode_round_trip() {
        let text="\u{feff}7\r\n00:00:00,000 --> 00:01:00,000\r\nÇa va ?\r\nДа.\r\n\r\n12\r\n00:01:00,000 --> 00:01:03,005\r\nSí.";
        let doc = Document::read(text).unwrap();
        assert_eq!(doc.cues[0].text, "Ça va ?\nДа.");
        let vtt = doc.render(Format::Vtt);
        assert!(vtt.starts_with("WEBVTT\n\n00:00:00.000"));
        assert_eq!(Document::read(&vtt).unwrap().cues, doc.cues);
        let srt = doc.render(Format::Srt);
        assert!(srt.starts_with("1\n"));
        assert_eq!(Document::read(&srt).unwrap().cues, doc.cues);
    }
    #[test]
    fn short_vtt() {
        let doc = Document::read("WEBVTT\n\n00:34.120 --> 01:00.500\nFerry").unwrap();
        assert_eq!(doc.cues[0].start, 34120);
    }
    #[test]
    fn reject_lossy_parses() {
        for text in [
            "",
            "1",
            "1\n00:00:00,000 --> 00:00:01,000",
            "WEBVTT\n\nNOTE first\nhello",
            "WEBVTT\n\n00:00.000 --> 00:02.000 align:left\nHi",
            "1\n00:00:00,000 --> 00:00:02,000\nhello\n2\n00:00:03,000 --> 00:00:04,000\nworld",
            "WEBVTT\n\n00:34.120 --> 00:34.120\nFerry",
        ] {
            assert!(Document::read(text).is_err(), "{text}");
        }
    }
}

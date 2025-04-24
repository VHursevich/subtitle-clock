use std::{
    env, fs,
    io::{self, Read, Write},
    process,
};
use subtitle_clock::{
    alignment, audit,
    document::{Document, Format},
    timeline::{retime, Clock},
};

const USAGE: &str = "Usage:
  subtitle-clock edit FILE [--offset MS | --anchors FILE] [--clip FROM TO] [--to srt|vtt]
  subtitle-clock align FILE REFERENCE [--drift PERCENT]
  subtitle-clock lint FILE [--cps N] [--width N]

Use - for subtitle input on stdin. All times are integer milliseconds.
Output goes to stdout. Exit 1 indicates lint findings and 2 means invalid input.";

fn read(path: &str) -> Result<String, String> {
    if path == "-" {
        let mut text = String::new();
        io::stdin()
            .read_to_string(&mut text)
            .map_err(|e| e.to_string())?;
        Ok(text)
    } else {
        fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
    }
}

fn emit(output: &str) -> Result<(), String> {
    match io::stdout().lock().write_all(output.as_bytes()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn run() -> Result<i32, String> {
    let mut args = env::args().skip(1);
    let cmd = args.next().ok_or(USAGE)?;
    if cmd == "--help" || cmd == "-h" {
        println!("{USAGE}");
        return Ok(0);
    }
    if cmd == "align" {
        let source = args.next().ok_or(USAGE)?;
        let target = args.next().ok_or(USAGE)?;
        if source == "-" && target == "-" {
            return Err("only one input can use stdin".into());
        }
        let drift = match args.next().as_deref() {
            Some("--drift") => args
                .next()
                .ok_or(USAGE)?
                .parse()
                .map_err(|_| "expected integer drift percentage")?,
            None => 10,
            _ => return Err(USAGE.into()),
        };
        if args.next().is_some() {
            return Err(USAGE.into());
        }
        let original = Document::read(&read(&source)?)?;
        let reference = Document::read(&read(&target)?)?;
        let result = alignment::infer(&original, &reference, drift)?;
        eprintln!(
            "{} anchors retained from {} candidate pairs",
            result.anchors.len(),
            result.candidates
        );
        emit(&result.table())?;
        return Ok(0);
    }
    if cmd != "edit" && cmd != "lint" {
        return Err(USAGE.into());
    }
    let path = args.next().ok_or(USAGE)?;
    let mut clock = None;
    let mut clip = None;
    let mut format = None;
    let mut cps = None;
    let mut width = None;
    while let Some(flag) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("missing value for {flag}"))
        };
        match (cmd.as_str(), flag.as_str()) {
            ("edit", "--anchors") if clock.is_none() => {
                let anchors = value()?;
                if anchors == "-" && path == "-" {
                    return Err("only one input can use stdin".into());
                }
                clock = Some(Clock::from_table(&read(&anchors)?)?);
            }
            ("edit", "--offset") if clock.is_none() => {
                clock = Some(Clock::offset(
                    value()?.parse().map_err(|_| "invalid offset")?,
                )?)
            }
            ("edit", "--clip") if clip.is_none() => {
                clip = Some((
                    value()?.parse().map_err(|_| "invalid clip start")?,
                    value()?.parse().map_err(|_| "invalid clip end")?,
                ))
            }
            ("edit", "--to") if format.is_none() => {
                format = Some(match value()?.as_str() {
                    "srt" => Format::Srt,
                    "vtt" => Format::Vtt,
                    _ => return Err("use --to srt or --to vtt".into()),
                })
            }
            ("lint", "--cps") if cps.is_none() => {
                cps = Some(
                    value()?
                        .parse::<u32>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or("cps must be positive")?,
                )
            }
            ("lint", "--width") if width.is_none() => {
                width = Some(
                    value()?
                        .parse::<usize>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or("width must be positive")?,
                )
            }
            _ => return Err(format!("invalid, conflicting or repeated option: {flag}")),
        }
    }
    let doc = Document::read(&read(&path)?)?;
    if cmd == "lint" {
        let findings = audit::inspect(&doc, cps.unwrap_or(20), width.unwrap_or(42));
        let report = findings
            .iter()
            .map(|f| format!("{}\t{}\t{}\n", f.cue, f.code, f.detail))
            .collect::<String>();
        emit(&report)?;
        eprintln!("{} cues, {} findings", doc.cues.len(), findings.len());
        return Ok(if findings.is_empty() { 0 } else { 1 });
    }
    let (new, edits) = retime(&doc, &clock.unwrap_or(Clock::offset(0)?), clip)?;
    eprintln!(
        "{} kept, {} clipped, {} outside, {} collapsed",
        new.cues.len(),
        edits.clipped,
        edits.dropped,
        edits.collapsed
    );
    if new.cues.is_empty() {
        return Err("no captions remain in the output interval".into());
    }
    emit(&new.render(format.unwrap_or(doc.format)))?;
    Ok(0)
}

fn main() -> process::ExitCode {
    match run() {
        Ok(code) => process::ExitCode::from(code as u8),
        Err(message) => {
            eprintln!("subtitle-clock: {message}");
            process::ExitCode::from(2)
        }
    }
}

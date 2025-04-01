//! Monotone, piecewise-linear clock mapping. All inputs are milliseconds.
use crate::document::{Cue, Document};

const LIMIT: i64 = 360_000_000;

#[derive(Debug, Clone)]
pub struct Clock {
    points: Vec<(i64, i64)>,
}

impl Clock {
    pub fn offset(ms: i64) -> Result<Self, String> {
        if ms <= -LIMIT || ms >= LIMIT {
            return Err("offset outside ±100 hours".into());
        }
        Ok(Self {
            points: vec![(0, ms)],
        })
    }
    pub fn from_table(input: &str) -> Result<Self, String> {
        let mut points = Vec::new();
        for (idx, row) in input.lines().enumerate() {
            let row = row.split('#').next().unwrap().trim();
            if row.is_empty() {
                continue;
            }
            let fail = || {
                format!(
                    "anchor line {}: expected two increasing millisecond columns in 0..{LIMIT}",
                    idx + 1
                )
            };
            let mut fields = row.split_whitespace();
            let mut number = || {
                fields
                    .next()?
                    .parse::<i64>()
                    .ok()
                    .filter(|t| (0..LIMIT).contains(t))
            };
            let (src, dst) = (number().ok_or_else(fail)?, number().ok_or_else(fail)?);
            if fields.next().is_some() || points.last().is_some_and(|&(x, y)| x >= src || y >= dst)
            {
                return Err(fail());
            }
            points.push((src, dst));
        }
        if points.is_empty() {
            return Err("no clock anchors supplied".into());
        }
        Ok(Self { points })
    }
    fn map(&self, t: i64) -> i64 {
        let cut = self.points.partition_point(|(x, _)| *x <= t);
        if cut == 0 || cut == self.points.len() {
            let (a, b) = self.points[cut.saturating_sub(1)];
            return t + b - a;
        }
        let (a, b) = self.points[cut - 1];
        let (c, d) = self.points[cut];
        // Interpolate endpoints independently, without accumulating frame error.
        b + ((t - a) * (d - b) + (c - a) / 2) / (c - a)
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Edits {
    pub dropped: usize,
    pub clipped: usize,
    pub collapsed: usize,
}

pub fn retime(
    doc: &Document,
    clock: &Clock,
    window: Option<(i64, i64)>,
) -> Result<(Document, Edits), String> {
    let (from, to) = window.unwrap_or((0, LIMIT));
    if from < 0 || to <= from || to > LIMIT {
        return Err("invalid extraction window".into());
    }
    let mut cues = Vec::new();
    let mut edits = Edits::default();
    for (number, input) in doc.cues.iter().enumerate() {
        if input.start < 0 || input.start >= input.end || input.end >= LIMIT {
            return Err(format!("cue {}: invalid source range", number + 1));
        }
        let start = clock.map(input.start);
        let end = clock.map(input.end);
        if end >= LIMIT && window.is_none() {
            return Err(format!(
                "cue {}: mapped end exceeds timestamp range",
                number + 1
            ));
        }
        if start == end {
            edits.collapsed += 1;
            continue;
        }
        if start >= to || end <= from {
            edits.dropped += 1;
            continue;
        }
        if start < from || end > to {
            edits.clipped += 1;
        }
        let end = end.min(to) - from;
        if end >= LIMIT {
            return Err("timestamp exceeds output range".into());
        }
        cues.push(Cue {
            start: start.max(from) - from,
            end,
            text: input.text.clone(),
        });
    }
    Ok((
        Document {
            format: doc.format,
            cues,
        },
        edits,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monotone_including_tails() {
        let c = Clock::from_table("10 5\n20 25 # reference\n60 30").unwrap();
        assert_eq!(
            [0, 10, 15, 20, 40, 60, 90].map(|x| c.map(x)),
            [-5, 5, 15, 25, 28, 30, 60]
        );
        for x in 0..90 {
            assert!(c.map(x) <= c.map(x + 1));
        }
    }
    #[test]
    fn reject_invalid_table() {
        for s in [
            "",
            "3 2 1",
            "1 0\n1 1",
            "1 3\n2 1",
            "-1 0",
            "0 360000000",
            "na 2",
        ] {
            assert!(Clock::from_table(s).is_err(), "{s}");
        }
    }
    #[test]
    fn clip_after_mapping() {
        let doc = Document::read("WEBVTT\n\n00:01.000 --> 00:04.000\nA").unwrap();
        let clock = Clock::offset(500).unwrap();
        let (d, e) = retime(&doc, &clock, Some((2000, 3000))).unwrap();
        assert_eq!(d.cues[0].start, 0);
        assert_eq!(d.cues[0].end, 1000);
        assert_eq!(e.clipped, 1);
        assert_eq!(retime(&doc, &clock, Some((0, 1500))).unwrap().1.dropped, 1);
        assert_eq!(
            retime(&doc, &clock, Some((4500, 6000))).unwrap().1.dropped,
            1
        );
    }
    #[test]
    fn submillisecond_cues_are_counted() {
        let d = Document::read("WEBVTT\n\n00:00.002 --> 00:00.003\nA").unwrap();
        let c = Clock::from_table("0 0\n100 1").unwrap();
        assert_eq!(retime(&d, &c, None).unwrap().1.collapsed, 1);
    }
    #[test]
    fn avoid_interpolation_overflow() {
        let c = Clock::from_table("0 0\n359999999 359999998").unwrap();
        assert_eq!(c.map(350000000), 349999999);
    }
}

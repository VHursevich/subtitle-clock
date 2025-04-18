//! Measure overlaps chronologically, then report problems in file order.
use crate::document::Document;

#[derive(Debug, Clone)]
pub struct Finding {
    pub cue: usize,
    pub code: &'static str,
    pub detail: String,
}

pub fn inspect(doc: &Document, cps: u32, width: usize) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut previous = 0;
    // A previous cue in file order may actually lie in the future.
    let mut sorted: Vec<_> = doc.cues.iter().enumerate().collect();
    sorted.sort_by_key(|(_, c)| c.start);
    let mut overlap = vec![0; sorted.len()];
    let mut furthest = 0;
    for (index, cue) in sorted {
        overlap[index] = (furthest.min(cue.end) - cue.start).max(0);
        furthest = furthest.max(cue.end);
    }
    for (i, cue) in doc.cues.iter().enumerate() {
        let mut add = |code, detail| {
            out.push(Finding {
                cue: i + 1,
                code,
                detail,
            })
        };
        if cue.start < previous {
            add(
                "order",
                format!("{} ms earlier than previous start", previous - cue.start),
            );
        }
        if overlap[i] > 0 {
            add("overlap", format!("{} ms", overlap[i]));
        }
        let duration = cue.end - cue.start;
        let counts: Vec<usize> = cue.text.lines().map(|line| line.chars().count()).collect();
        let chars: usize = counts.iter().sum();
        let longest = counts.iter().copied().max().unwrap_or(0);
        if longest > width {
            add("width", format!("{longest} characters"));
        }
        if counts.len() > 2 {
            add("lines", format!("{} lines", counts.len()));
        }
        if duration > 0 && (chars as u128) * 1000 > duration as u128 * cps as u128 {
            add(
                "speed",
                format!("{:.1} characters/s", chars as f64 * 1000. / duration as f64),
            );
        }
        previous = cue.start;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detect_nested_overlaps_and_backwards_cues() {
        let d=Document::read("WEBVTT\n\n00:00.000 --> 00:10.000\nA\n\n00:01.000 --> 00:02.000\nB\n\n00:03.000 --> 00:04.000\nC\n\n00:02.000 --> 00:03.000\nD").unwrap();
        let findings = inspect(&d, 20, 42);
        assert_eq!(
            findings.iter().map(|f| f.code).collect::<Vec<_>>(),
            ["overlap", "overlap", "order", "overlap"]
        );
    }
    #[test]
    fn disjoint_cues_out_of_order() {
        let d = Document::read("WEBVTT\n\n00:10.000 --> 00:11.000\nA\n\n00:01.000 --> 00:02.000\nB\n\n00:03.000 --> 00:04.000\nC").unwrap();
        let findings = inspect(&d, 20, 42);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code, "order");
    }
    #[test]
    fn count_scalars_not_bytes() {
        let d = Document::read("WEBVTT\n\n00:00.000 --> 00:01.000\nЧай").unwrap();
        assert!(inspect(&d, 3, 3).is_empty());
        assert_eq!(inspect(&d, 2, 2).len(), 2);
    }
}

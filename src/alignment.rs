//! Infer reviewable clock anchors from unique dialogue shared by two tracks.
//! Matching never changes the caption payloads or writes an edited document.
use crate::document::Document;
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub source: i64,
    pub target: i64,
    pub source_cue: usize,
    pub target_cue: usize,
}

#[derive(Debug)]
pub struct Alignment {
    pub candidates: usize,
    pub anchors: Vec<Anchor>,
}

impl Alignment {
    pub fn table(&self) -> String {
        let mut out = String::from("# subtitle_ms\tplayback_ms\t# source cue -> reference cue\n");
        for a in &self.anchors {
            writeln!(
                out,
                "{}\t{}\t# {} -> {}",
                a.source, a.target, a.source_cue, a.target_cue
            )
            .unwrap();
        }
        out
    }
}

fn phrase(text: &str) -> Option<String> {
    let dialogue = text.trim();
    if dialogue.starts_with('[') && dialogue.ends_with(']') {
        return None;
    }
    let words: Vec<_> = dialogue
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    if words.len() < 2 || words.iter().map(|w| w.chars().count()).sum::<usize>() < 8 {
        return None;
    }
    Some(words.join(" ").to_lowercase())
}

fn unique(document: &Document) -> BTreeMap<String, Option<usize>> {
    let mut keys = BTreeMap::new();
    for (cue, entry) in document.cues.iter().enumerate() {
        if let Some(key) = phrase(&entry.text) {
            keys.entry(key)
                .and_modify(|previous| *previous = None)
                .or_insert(Some(cue));
        }
    }
    keys
}

/// Transform a slope constraint into two nondecreasing coordinates.
/// For consecutive matches (s,t), the target step must fall between
/// (100-d)% and (100+d)% of the source step. Moving terms to opposite
/// sides gives one monotonicity condition for each end of the range.
fn chain(points: &mut Vec<Anchor>, percent: u8) -> Vec<Anchor> {
    let d = i128::from(percent);
    let convert = |a: &Anchor| {
        let (s, t) = (i128::from(a.source), i128::from(a.target));
        (
            100 * t - (100 - d) * s,
            (100 + d) * s - 100 * t,
            s,
            a.source_cue,
            a.target_cue,
        )
    };
    points.sort_unstable_by_key(convert);
    points.dedup_by_key(|a| (a.source, a.target));

    // The first coordinate is sorted. Keep the smallest terminal second
    // coordinate for each possible chain length. Equal slopes are allowed.
    let mut tails: Vec<usize> = vec![];
    let mut parent = vec![None; points.len()];
    for (i, p) in points.iter().enumerate() {
        let y = convert(p).1;
        let rank = tails.partition_point(|&idx| convert(&points[idx]).1 <= y);
        if rank > 0 {
            parent[i] = Some(tails[rank - 1]);
        }
        if rank == tails.len() {
            tails.push(i)
        } else {
            tails[rank] = i;
        }
    }
    let mut result = Vec::with_capacity(tails.len());
    let mut cursor = tails.last().copied();
    while let Some(i) = cursor {
        result.push(points[i]);
        cursor = parent[i];
    }
    result.reverse();
    result
}

/// Require at least three consistent matches and a strict majority of
/// distinct candidate time pairs. Review the result before using it.
pub fn infer(original: &Document, reference: &Document, percent: u8) -> Result<Alignment, String> {
    if percent > 50 {
        return Err("drift must be in 0..50 percent".into());
    }
    let target = unique(reference);
    let mut points = vec![];
    for (key, source) in unique(original) {
        if let (Some(a), Some(&Some(b))) = (source, target.get(&key)) {
            points.push(Anchor {
                source: original.cues[a].start,
                target: reference.cues[b].start,
                source_cue: a + 1,
                target_cue: b + 1,
            });
        }
    }
    let anchors = chain(&mut points, percent);
    let candidates = points.len();
    if anchors.len() < 3 || anchors.len() * 2 <= candidates {
        return Err(format!("only {} consistent anchors among {candidates} pairs, need at least three and a strict majority",anchors.len()));
    }
    Ok(Alignment {
        candidates,
        anchors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Cue, Format};
    use crate::timeline::Clock;

    fn track(lines: &[(&str, i64)]) -> Document {
        Document {
            format: Format::Srt,
            cues: lines
                .iter()
                .map(|&(s, t)| Cue {
                    start: t,
                    end: t + 500,
                    text: s.into(),
                })
                .collect(),
        }
    }
    #[test]
    fn words_across_line_breaks_and_unicode() {
        assert_eq!(phrase("ПЕРВЫЙ\nпоезд!"), phrase("Первый поезд"));
        assert_eq!(phrase("Talk again ... later"), phrase("talk AGAIN later"));
        assert_eq!(phrase("[brakes hiss]"), None);
        assert_eq!(phrase("go now"), None);
    }
    #[test]
    fn suppress_ambiguous_lines_and_reject_a_wrong_timestamp() {
        let a = track(&[
            ("Wait a moment", 0),
            ("Gate number twenty", 1000),
            ("This is unrelated", 1800),
            ("Take the stairs", 2000),
            ("Last train home", 4000),
            ("Wait a moment!", 5000),
        ]);
        let b = track(&[
            ("Wait a moment", 50),
            ("GATE NUMBER TWENTY", 1500),
            ("Take the\nstairs", 2500),
            ("Last train home?", 4500),
            ("This is unrelated", 9000),
        ]);
        let result = infer(&a, &b, 0).unwrap();
        assert_eq!(result.candidates, 4);
        assert_eq!(result.anchors.len(), 3);
        assert_eq!(result.anchors[1].source_cue, 4);
        assert_eq!(result.anchors[1].target_cue, 3);
        Clock::from_table(&result.table()).unwrap();
        assert!(!result.table().contains("train"));
    }
    #[test]
    fn ties_are_not_a_majority() {
        let a = track(&[
            ("early station", 0),
            ("first stop", 1000),
            ("second stop", 2000),
            ("third stop", 3000),
            ("fourth stop", 4000),
            ("fifth stop", 5000),
        ]);
        let mut b = a.clone();
        for cue in &mut b.cues[3..] {
            cue.start += 500;
            cue.end += 500
        }
        assert!(infer(&a, &b, 0).is_err());
        assert!(infer(&a, &b, 51).is_err());
    }
    #[test]
    fn duplicate_pairs_cannot_inflate_the_match_count() {
        let a = track(&[
            ("early station", 0),
            ("first stop", 1000),
            ("second stop", 1000),
        ]);
        assert!(infer(&a, &a, 10).is_err());
    }

    fn compatible(a: Anchor, b: Anchor, p: u8) -> bool {
        let ds = b.source - a.source;
        let dt = b.target - a.target;
        ds > 0 && dt > 0 && 100 * (dt - ds).abs() <= i64::from(p) * ds
    }

    #[test]
    fn compare_chain_length_against_quadratic_search() {
        for seed in 0..120u32 {
            let points: Vec<_> = (0..35)
                .map(|i| {
                    let noise = (i as u32 + 91 * seed).wrapping_mul(1801801).rotate_left(11) % 450;
                    Anchor {
                        source: (i % 28 * 100) as i64,
                        target: (i * 100) as i64 + i64::from(noise),
                        source_cue: i,
                        target_cue: i,
                    }
                })
                .collect();
            for drift in [0, 1, 7, 10, 20, 50] {
                let mut ordered = points.clone();
                ordered.sort_by_key(|a| a.source);
                let mut lengths = vec![1; ordered.len()];
                for (i, &item) in ordered.iter().enumerate() {
                    for j in 0..i {
                        if compatible(ordered[j], item, drift) {
                            lengths[i] = lengths[i].max(lengths[j] + 1);
                        }
                    }
                }
                let actual = chain(&mut ordered, drift);
                assert!(actual.windows(2).all(|p| compatible(p[0], p[1], drift)));
                assert_eq!(actual.len(), *lengths.iter().max().unwrap());
            }
        }
    }
}

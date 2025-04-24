# subtitle-clock

The first line of dialogue is on time. By the last scene the captions arrive a few seconds late. Instead of shifting every cue by the same amount, record where a handful of lines actually begin and use those pairs to adjust both ends of each caption.

## Cut a subtitled clip

The [sample track](examples/platform.srt) has five captions. The train announcement drifts between two clocks. In [align.tsv](examples/align.tsv), 3 seconds on the subtitle clock corresponds to 2.9 seconds in the recording, and 8 seconds corresponds to 8.15.

```sh
cargo build --locked
target/debug/subtitle-clock edit examples/platform.srt \
    --anchors examples/align.tsv --clip 2100 8400 --to vtt > clip.vtt
diff -u examples/excerpt.vtt clip.vtt
```

The cut is in **playback milliseconds**. The first and last cues fall outside it. Two others cross its edges and get trimmed. The middle cue keeps its two lines, now at 2.113–4.738 seconds in the [new file](examples/excerpt.vtt).

For a constant delay use `--offset` instead. A negative value advances the text.

```sh
target/debug/subtitle-clock edit - --offset -1500 < examples/platform.srt > early.srt
```

Use a fresh destination file. The shell truncates a redirected file before starting the program. Diagnostics and edit counts go to stderr.

## Derive anchors from another transcript

If another track has good start times but less complete dialogue, match its lines against the full track first.

```sh
target/debug/subtitle-clock align examples/platform.srt examples/reference.vtt > suggested.tsv
cat suggested.tsv
target/debug/subtitle-clock edit examples/platform.srt --anchors suggested.tsv > corrected.srt
target/debug/subtitle-clock lint corrected.srt
```

The [reference](examples/reference.vtt) has only the three spoken lines. The [suggested anchors](examples/inferred.tsv) pair them with cues 2, 3 and 4 of the source. Editing keeps the original dialogue, line breaks and sound captions. The anchor table contains start times and cue numbers only. Review it before applying it, particularly near edits or scene cuts.

The matcher compares a whole cue at a time. It lowercases Unicode text, treats punctuation and line breaks as word boundaries, and requires at least two words with eight alphanumeric characters in total. Fully bracketed sound descriptions and phrases repeated in either track are ignored. It cannot match translations, or a sentence split across several cues.

`--drift 10` allows 900–1,100 ms on the reference clock per 1,000 ms on the source clock between successive anchors. Use an integer percentage from 0 to 50. Zero requires a constant offset. The default is 10. Offsets may be large anywhere on the track. The matcher keeps a longest consistent sequence and requires at least three anchors covering a strict majority of candidate time pairs. Otherwise it exits 2 without writing anchors. In that case, pick landmarks by hand.

For a pair of start times `(s, t)` and tolerance `d`, the allowed slope is equivalent to requiring that both `100t − (100 − d)s` and `(100 + d)s − 100t` never decrease. [The algorithm](src/alignment.rs) sorts by the first quantity and finds a longest nondecreasing subsequence of the second, retaining predecessor indices for reconstruction. It handles n candidate pairs in O(n log n) time and O(n) storage. Tests compare it with a quadratic reference over generated candidate sets.

## Review a transcript

```console
$ target/debug/subtitle-clock lint examples/review.vtt
2       overlap 500 ms
2       speed   52.0 characters/s
3       lines   3 lines
3 cues, 3 findings
```

Stdout contains tab-separated cue number, issue and measurement. The last line above goes to stderr. Exit status 1 reports findings, 2 signals an error and 0 means success. For a different reading budget try `--cps 16 --width 36`. Defaults are 20 characters per second, 42 per line and at most two lines. Counts include spaces and any literal markup, exclude line breaks and measure Unicode scalars.

Overlap checks use chronological start order and the latest active end. The report stays in file order and flags backwards starts separately. Nothing is reordered in the exported track. Check the trimmed file too, since an otherwise readable line can become a flash of text after a cut.

## Timing rules

- An anchor is a pair of nonnegative integer milliseconds separated by whitespace. Both columns must increase strictly. Lines may contain `#` comments.
- Interpolate each endpoint separately between anchors. Round to the nearest millisecond, breaking ties up. Outside the table use the nearest anchor's constant offset. A single pair works as a fixed shift.
- Intersect with the half-open interval `[FROM, TO)` and subtract FROM. Without a cut, playback starts at zero. A cue that rounds to zero duration is counted as collapsed. An empty result fails before writing output.
- Plain UTF-8 SRT with numeric cue IDs and plain WebVTT with a bare `WEBVTT` header are supported. Output defaults to the input format. SRT is renumbered, line endings become LF and times end at 99:59:59.999. The reader rejects positioning, named cues and style blocks. Inline text is copied verbatim, so use plain dialogue for conversion.

The library exposes `document::Document`, `timeline::{Clock, retime}` and `audit::inspect`. The smaller `shift` helper works directly on a single SRT timing line. Run `cargo test --locked` for timestamp boundaries, parser errors, clock interpolation, CLI exits and byte-for-byte regression checks on the sample clip.

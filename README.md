# Subtitle clock

Move captions by a signed offset in milliseconds. Cues ending before playback disappear. A cue crossing zero keeps its visible portion.

```rust
use subtitle_clock::shift;
let cue = "00:00:01,100 --> 00:00:03,200";
assert_eq!(shift(cue,-1500).unwrap().as_deref(),
           Some("00:00:00,000 --> 00:00:01,700"));
```

The function handles one plain SRT time line at a time. Leave numbering and dialogue to the caller. It rejects trailing position metadata, inverted intervals and output beyond 99 hours, 59 minutes and 59.999 seconds. Run `cargo test` to check boundaries.

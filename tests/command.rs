use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn invoke(args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_subtitle-clock"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn example_is_reproducible() {
    let output = invoke(
        &[
            "edit",
            "examples/platform.srt",
            "--anchors",
            "examples/align.tsv",
            "--clip",
            "2100",
            "8400",
            "--to",
            "vtt",
        ],
        b"",
    );
    assert!(output.status.success());
    assert_eq!(output.stdout, include_bytes!("../examples/excerpt.vtt"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("3 kept, 2 clipped, 2 outside"));
}

#[test]
fn rebase_stdin_and_lint() {
    let edit = invoke(
        &["edit", "-", "--offset", "-1900"],
        include_bytes!("../examples/platform.srt"),
    );
    assert!(edit.status.success());
    assert!(String::from_utf8_lossy(&edit.stdout).starts_with("1\n00:00:00,000 --> 00:00:01,100"));
    let lint = invoke(&["lint", "-", "--cps", "50"], &edit.stdout);
    assert!(lint.status.success());
}

#[test]
fn lint_is_machine_readable() {
    let result = invoke(&["lint", "examples/review.vtt"], b"");
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(result.stdout).unwrap(),
        "2\toverlap\t500 ms\n2\tspeed\t52.0 characters/s\n3\tlines\t3 lines\n"
    );
}

#[test]
fn errors_never_write_a_partial_track() {
    for args in [
        vec!["edit", "-"],
        vec!["edit", "-", "--to", "txt"],
        vec!["edit", "-", "--offset", "10", "--offset", "20"],
    ] {
        let mut damaged = include_bytes!("../examples/platform.srt").to_vec();
        damaged.extend_from_slice(b"\n77\ninvalid");
        let output = invoke(&args, &damaged);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
    }
}

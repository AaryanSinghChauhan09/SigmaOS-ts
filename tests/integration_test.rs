//! CLI integration tests for sigmaos-ts.

use std::io::Write as _;
use std::process::{Command, Output, Stdio};

fn run(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sigmaos-ts"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn sigmaos-ts");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().expect("wait")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn prefixes_each_line() {
    let o = run(&["%Y"], "foo\nbar\n");
    assert!(o.status.success());
    let out = stdout(&o);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].starts_with(|c: char| c.is_ascii_digit()));
    assert!(lines[0].ends_with(" foo"));
    assert!(lines[1].ends_with(" bar"));
}

#[test]
fn blank_and_partial_lines() {
    let o = run(&["%Y"], "a\n\nb");
    let out = stdout(&o);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[1]
        .trim_end()
        .chars()
        .all(|c| c.is_ascii_digit() || c == ' '));
    assert!(out.ends_with('b'));
}

#[test]
fn empty_input() {
    let o = run(&[], "");
    assert!(o.status.success());
    assert!(stdout(&o).is_empty());
}

#[test]
fn default_format_shape() {
    let o = run(&[], "x\n");
    let out = stdout(&o);
    // "%b %d %H:%M:%S x" — e.g. "Dec 28 10:30:00 x"
    let line = out.trim_end();
    let parts: Vec<&str> = line.split_whitespace().collect();
    assert_eq!(parts.len(), 4);
    assert!(parts[2].contains(':'));
}

#[test]
fn incremental_mode() {
    let o = run(&["-i"], "a\nb\n");
    assert!(o.status.success());
    let out = stdout(&o);
    // default "%H:%M:%S" of elapsed durations (UTC)
    for l in out.lines() {
        let ts = l.split(' ').next().unwrap();
        assert!(ts.contains(':'));
    }
}

#[test]
fn since_start_mode() {
    let o = run(&["-s", "%s"], "a\n");
    assert!(o.status.success());
    let ts: i64 = stdout(&o).split(' ').next().unwrap().parse().unwrap();
    assert!(ts < 3600); // seconds since process start
}

#[test]
fn monotonic_flag_accepted() {
    let o = run(&["-m", "%Y"], "x\n");
    assert!(o.status.success());
}

#[test]
fn subsecond_format() {
    let o = run(&["%H:%M:%.S"], "x\n");
    let out = stdout(&o);
    // trailing " x" follows the 6-digit fraction
    let frac = out.trim().split('.').nth(1).unwrap();
    let digits: String = frac.chars().take_while(|c| c.is_ascii_digit()).collect();
    assert_eq!(digits.len(), 6);
}

#[test]
fn usage_errors() {
    for args in [
        vec!["-i", "-s"],
        vec!["-z"],
        vec!["a", "b"],
        vec!["--bogus"],
    ] {
        let o = run(&args, "x\n");
        assert!(!o.status.success(), "{args:?} should fail");
        assert!(String::from_utf8_lossy(&o.stderr).contains("usage:"));
    }
}

#[test]
fn help_and_version() {
    let o = run(&["--help"], "");
    assert!(o.status.success());
    assert!(stdout(&o).contains("usage:"));
    let o = run(&["-V"], "");
    assert!(stdout(&o).contains("sigmaos-ts"));
}

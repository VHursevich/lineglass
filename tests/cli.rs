use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(args: &[&str], input: &[u8], code: i32) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lineglass"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let result = child.wait_with_output().unwrap();
    assert_eq!(result.status.code(), Some(code), "{result:?}");
    result
}
#[test]
fn histogram_mode_still_accepts_plain_durations() {
    let output = run(&[], include_bytes!("../example.ms"), 0);
    assert!(String::from_utf8(output.stdout)
        .unwrap()
        .starts_with("n = 240    mean = 42.75 ms"));
}
#[test]
fn window_budget() {
    let output = run(
        &["windows", "1000", "100", "8000", "3"],
        include_bytes!("../examples/night.tsv"),
        1,
    );
    assert_eq!(output.stdout, include_bytes!("../examples/windows.tsv"));
}
#[test]
fn compare_changed_labels() {
    let output = run(
        &[
            "compare",
            "examples/day.tsv",
            "examples/night.tsv",
            "100",
            "500",
            "3",
        ],
        b"",
        1,
    );
    assert_eq!(output.stdout, include_bytes!("../examples/changes.tsv"));
}
#[test]
fn insufficient_data_is_distinct_from_pass() {
    let input = b"0 api 90\n0 api 100";
    run(&["windows", "100", "100", "10000", "2"], input, 0);
    run(&["windows", "100", "100", "10000", "3"], input, 3);
    for (count, code) in [("1", 0), ("100", 3)] {
        run(
            &[
                "compare",
                "examples/day.tsv",
                "examples/day.tsv",
                "100",
                "0",
                count,
            ],
            b"",
            code,
        );
    }
}
#[test]
fn errors_take_precedence_after_complete_windows() {
    let output = run(&["windows", "1", "0", "10000"], b"0 a 1\n1 a 1\n0 b 0", 2);
    assert!(String::from_utf8(output.stdout)
        .unwrap()
        .ends_with("miss\n"));
    assert!(String::from_utf8(output.stderr).unwrap().contains("line 3"));
}
#[test]
fn invalid_options() {
    for args in [
        &["windows", "0", "10", "0"][..],
        &["windows", "1", "10", "10001"],
        &["windows", "1", "10", "10000", "0"],
        &["compare", "a", "b", "1", "-1"],
        &["--uh"],
    ] {
        run(args, b"", 2);
    }
}

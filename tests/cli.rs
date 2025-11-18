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

#[test]
fn snapshot_command_roundtrip_and_bad_files() {
    let packed = run(&["pack"], include_bytes!("../example.ms"), 0);
    assert_eq!(packed.stdout.len(), lineglass::ENCODED_BYTES);
    let report = run(&["report", "-"], &packed.stdout, 0);
    assert!(String::from_utf8(report.stdout)
        .unwrap()
        .contains("p95\t120\t123"));
    let single = run(&["merge", "-"], &packed.stdout, 0);
    assert_eq!(single.stdout, packed.stdout);
    let mut damaged = packed.stdout;
    damaged.push(0);
    run(&["merge", "-"], &damaged, 2);
    run(&["report", "-"], &damaged[..15], 2);
    let bad = run(&["pack"], b"3\n1\nx\n", 2);
    assert!(bad.stdout.is_empty());
}

#[test]
fn two_files_give_the_same_bytes_as_one_stream() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("lineglass-tests-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let a = dir.join("a");
    let b = dir.join("b");
    fs::write(&a, run(&["pack"], b"0\n13\n20\n", 0).stdout).unwrap();
    fs::write(&b, run(&["pack"], b"301\n100\n1\n", 0).stdout).unwrap();
    let merged = run(&["merge", a.to_str().unwrap(), b.to_str().unwrap()], b"", 0);
    let pooled = run(&["pack"], b"0\n13\n20\n301\n100\n1\n", 0);
    assert_eq!(merged.stdout, pooled.stdout);
    fs::remove_file(a).unwrap();
    fs::remove_file(b).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn window_bounds_keep_sub_octave_resolution() {
    let output = run(
        &["windows", "100", "100", "8000"],
        ("1 api 101\n".repeat(19) + "1 api 125\n").as_bytes(),
        1,
    );
    assert!(String::from_utf8(output.stdout)
        .unwrap()
        .contains("\t103\t125\t20\t4\tmiss"));
}

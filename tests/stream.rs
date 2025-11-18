//! Exercise the actual process boundary with a million observations.
//! A small repeated chunk keeps the test driver independent of stream size.
use lineglass::{Sketch, ENCODED_BYTES};
use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn one_million_pipe_records() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lineglass"))
        .arg("pack")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let chunk = "0\n16\n25\n100\n4294967295\n".repeat(200);
    {
        let mut pipe = child.stdin.take().unwrap();
        for _ in 0..1000 {
            pipe.write_all(chunk.as_bytes()).unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout.len(), ENCODED_BYTES);
    let sketch = Sketch::decode(&output.stdout).unwrap();
    assert_eq!(sketch.count(), 1_000_000);
    assert_eq!(sketch.sum(), (141 + u32::MAX as u128) * 200_000);
    assert_eq!(sketch.quantile(5000), Some((25, 25)));
}

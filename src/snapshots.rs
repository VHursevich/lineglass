//! A snapshot represents one complete duration stream, no group keys.
//! Merge one file at a time so memory does not grow with sample count.
use crate::events::invalid;
use lineglass::{Sketch, ENCODED_BYTES};
use std::fs::File;
use std::io::{self, Read, Write};

fn decode(mut reader: impl Read) -> io::Result<Sketch> {
    // Bound a bad file without reading its entire contents.
    let mut bytes = [0u8; ENCODED_BYTES];
    reader.read_exact(&mut bytes)?;
    if reader.read(&mut [0])? > 0 {
        return Err(invalid("trailing bytes in snapshot"));
    }
    Sketch::decode(&bytes).map_err(invalid)
}

pub fn read(paths: &[String]) -> io::Result<Sketch> {
    if paths.iter().filter(|s| s.as_str() == "-").count() > 1 {
        return Err(invalid("stdin may only appear once"));
    }
    let mut pooled = Sketch::default();
    for path in paths {
        let loaded = if path == "-" {
            decode(io::stdin().lock())
        } else {
            File::open(path).and_then(decode)
        };
        let sketch = loaded.map_err(|e| io::Error::new(e.kind(), format!("{path}: {e}")))?;
        pooled.merge(&sketch).map_err(invalid)?;
    }
    Ok(pooled)
}

pub fn report(sketch: &Sketch, mut out: impl Write) -> io::Result<()> {
    let (min, max) = sketch.range().ok_or_else(|| invalid("no observations"))?;
    writeln!(
        out,
        "n = {}    mean = {:.2} ms    min = {min} ms    max = {max} ms",
        sketch.count(),
        sketch.sum() as f64 / sketch.count() as f64
    )?;
    writeln!(out, "percentile\tlow_ms\thigh_ms")?;
    for (label, bp) in [
        ("p50", 5000),
        ("p90", 9000),
        ("p95", 9500),
        ("p99", 9900),
        ("p99.9", 9990),
        ("p99.99", 9999),
    ] {
        let (lo, hi) = sketch.quantile(bp).unwrap();
        writeln!(out, "{label}\t{lo}\t{hi}")?;
    }
    Ok(())
}

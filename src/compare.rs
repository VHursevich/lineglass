//! Compare complete traces by label. Match routes before computing rates,
//! since the mix of requests may change across two runs.
use crate::events::{scan, Groups, Series};
use crate::Verdict;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, BufReader, Write};

pub fn load(path: &str, limit: u32) -> io::Result<Groups> {
    let mut groups = Groups::new();
    let read = || {
        scan(BufReader::new(File::open(path)?), None, limit, |_, g| {
            groups = g;
            Ok(())
        })?;
        Ok::<_, io::Error>(groups)
    };
    read().map_err(|e| io::Error::new(e.kind(), format!("{path}: {e}")))
}

pub fn report(
    left: &Groups,
    right: &Groups,
    tolerance: u32,
    min: u64,
    mut out: impl Write,
) -> io::Result<u8> {
    let labels: BTreeSet<_> = left.keys().chain(right.keys()).collect();
    let mut verdict = Verdict::default();
    writeln!(
        out,
        "label\told_n\tnew_n\told_miss_bp\tnew_miss_bp\tdelta_bp\tstatus"
    )?;
    let count = |s: Option<&Series>| s.map_or(0, |s| s.latency.count());
    let rate = |s: Option<&Series>| s.map_or_else(|| "-".into(), |s| s.rate_bp().to_string());
    for label in labels {
        let (a, b) = (left.get(label), right.get(label));
        let (delta, status) = match (a, b) {
            (Some(old), Some(new)) => {
                verdict.eligible |= old.latency.count().min(new.latency.count()) >= min;
                let delta = new.rate_bp() as i32 - old.rate_bp() as i32;
                let status = if old.latency.count().min(new.latency.count()) < min {
                    "small"
                } else if delta > tolerance as i32 {
                    verdict.failed = true;
                    "more_misses"
                } else if delta < -(tolerance as i32) {
                    "fewer_misses"
                } else {
                    "within"
                };
                (format!("{delta:+}"), status)
            }
            (Some(_), None) => {
                verdict.failed = true;
                ("-".into(), "missing")
            }
            _ => ("-".into(), "new"),
        };
        writeln!(
            out,
            "{label}\t{}\t{}\t{}\t{}\t{delta}\t{status}",
            count(a),
            count(b),
            rate(a),
            rate(b)
        )?;
    }
    Ok(verdict.code())
}

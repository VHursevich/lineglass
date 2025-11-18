mod compare;
mod events;
mod histogram;
mod snapshots;
use events::{invalid, scan};
use std::io::{self, Write};
use std::{env, process};

const HELP: &str = "lineglass < durations.ms
lineglass pack < durations.ms > sample.lg
lineglass merge SHARD... > combined.lg
lineglass report SHARD...
Use - for a single snapshot on stdin.
lineglass windows WIDTH_MS LIMIT_MS SUCCESS_BP [MIN_N] < events.tsv
lineglass compare BEFORE AFTER LIMIT_MS TOLERANCE_BP [MIN_N]
Read TIMESTAMP_MS LABEL LATENCY_MS events (sort by timestamp for windows).
SUCCESS_BP is a target pass rate in basis points (9900 = 99%).
TOLERANCE_BP is the allowed change in miss rate (100 = 1 percentage point).
Exit 1 for missed targets, regressions or missing labels, 2 for errors,
3 if no series reaches MIN_N and no regressions have been recorded.";

fn number<T: std::str::FromStr>(input: &str, name: &str) -> io::Result<T> {
    input
        .parse()
        .map_err(|_| invalid(format!("invalid {name}: {input}")))
}
fn basis(input: &str) -> io::Result<u32> {
    let n = number(input, "basis points")?;
    if n > 10_000 {
        return Err(invalid("basis points exceed 10000"));
    }
    Ok(n)
}
fn minimum(args: &[String]) -> io::Result<u64> {
    let n = match args.first() {
        Some(s) => number(s, "minimum count")?,
        None => 1,
    };
    if n == 0 {
        return Err(invalid("minimum count must be positive"));
    }
    Ok(n)
}
#[derive(Default)]
struct Verdict {
    eligible: bool,
    failed: bool,
}
impl Verdict {
    fn code(self) -> u8 {
        if self.failed {
            1
        } else if !self.eligible {
            3
        } else {
            0
        }
    }
}
fn run() -> io::Result<u8> {
    let args: Vec<_> = env::args().skip(1).collect();
    let mut out = io::stdout().lock();
    match args.first().map(String::as_str) {
        None => histogram::read(io::stdin().lock())?.report(out)?,
        Some("--help" | "-h") => writeln!(out, "{HELP}")?,
        Some("pack") if args.len() == 1 => {
            let mut sketch = lineglass::Sketch::default();
            histogram::samples(io::stdin().lock(), |ms| sketch.record(ms).map_err(invalid))?;
            if sketch.count() == 0 {
                return Err(invalid("no observations"));
            }
            out.write_all(&sketch.encode())?;
        }
        Some("merge" | "report") if args.len() > 1 => {
            let sketch = snapshots::read(&args[1..])?;
            if args[0] == "merge" {
                out.write_all(&sketch.encode())?;
            } else {
                snapshots::report(&sketch, out)?;
            }
        }
        Some("windows") if (4..=5).contains(&args.len()) => {
            let width = number(&args[1], "width")?;
            let limit = number(&args[2], "limit")?;
            let target = basis(&args[3])?;
            let min = minimum(&args[4..])?;
            let mut verdict = Verdict::default();
            writeln!(
                out,
                "start_ms\tlabel\tn\tmean_ms\tp95_le_ms\tmax_ms\tmisses\tallowed\tstatus"
            )?;
            scan(io::stdin().lock(), Some(width), limit, |start, groups| {
                for (label, series) in groups {
                    let h = &series.latency;
                    let misses = series.misses;
                    let allowed = series.allowed(target);
                    verdict.eligible |= h.count() >= min;
                    let status = if h.count() < min {
                        "small"
                    } else if misses > allowed {
                        verdict.failed = true;
                        "miss"
                    } else {
                        "pass"
                    };
                    writeln!(
                        out,
                        "{start}\t{label}\t{}\t{:.2}\t{}\t{}\t{misses}\t{allowed}\t{status}",
                        h.count(),
                        h.sum() as f64 / h.count() as f64,
                        h.quantile(9500).unwrap().1,
                        h.range().unwrap().1
                    )?;
                }
                Ok(())
            })?;
            return Ok(verdict.code());
        }
        Some("compare") if (5..=6).contains(&args.len()) => {
            let limit = number(&args[3], "limit")?;
            let tolerance = basis(&args[4])?;
            let min = minimum(&args[5..])?;
            let before = compare::load(&args[1], limit)?;
            let after = compare::load(&args[2], limit)?;
            return compare::report(&before, &after, tolerance, min, out);
        }
        _ => return Err(invalid(HELP)),
    }
    Ok(0)
}
fn main() -> process::ExitCode {
    match run() {
        Ok(code) => process::ExitCode::from(code),
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lineglass: {e}");
            process::ExitCode::from(2)
        }
    }
}

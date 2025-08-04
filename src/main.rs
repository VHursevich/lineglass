mod events;
mod histogram;
use events::{invalid, scan};
use std::io::{self, Write};
use std::{env, process};

const HELP: &str = "lineglass < durations.ms
lineglass windows WIDTH_MS LIMIT_MS SUCCESS_BP [MIN_N] < events.tsv
Read TIMESTAMP_MS LABEL LATENCY_MS observations in chronological order.
SUCCESS_BP is a target pass rate in basis points (9900 = 99%).
Exit 1 for missed targets and 2 for errors.";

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
fn run() -> io::Result<bool> {
    let args: Vec<_> = env::args().skip(1).collect();
    let mut out = io::stdout().lock();
    match args.first().map(String::as_str) {
        None => histogram::read(io::stdin().lock())?.report(out)?,
        Some("--help" | "-h") => writeln!(out, "{HELP}")?,
        Some("windows") if (4..=5).contains(&args.len()) => {
            let width = number(&args[1], "width")?;
            let limit = number(&args[2], "limit")?;
            let target = basis(&args[3])?;
            let min = minimum(&args[4..])?;
            let mut failed = false;
            writeln!(
                out,
                "start_ms\tlabel\tn\tmean_ms\tp95_le_ms\tmax_ms\tmisses\tallowed\tstatus"
            )?;
            scan(io::stdin().lock(), Some(width), limit, |start, groups| {
                for (label, series) in groups {
                    let h = &series.latency;
                    let misses = series.misses;
                    let allowed = series.allowed(target);
                    let status = if h.total < min {
                        "small"
                    } else if misses > allowed {
                        failed = true;
                        "miss"
                    } else {
                        "pass"
                    };
                    writeln!(
                        out,
                        "{start}\t{label}\t{}\t{:.2}\t{}\t{}\t{misses}\t{allowed}\t{status}",
                        h.total,
                        h.sum as f64 / h.total as f64,
                        h.percentile_upper(95).unwrap(),
                        h.max
                    )?;
                }
                Ok(())
            })?;
            return Ok(failed);
        }
        _ => return Err(invalid(HELP)),
    }
    Ok(false)
}
fn main() -> process::ExitCode {
    match run() {
        Ok(failed) => process::ExitCode::from(u8::from(failed)),
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lineglass: {e}");
            process::ExitCode::from(2)
        }
    }
}

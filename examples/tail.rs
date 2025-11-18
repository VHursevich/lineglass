//! A deterministic, capped reciprocal tail. Verification retains exact
//! samples on purpose. The stream and replay modes generate one row at a time.
use lineglass::{Sketch, ENCODED_BYTES};
use std::io::{self, Write};
use std::mem::size_of;

struct Samples(u64);
impl Samples {
    fn latency(&mut self) -> u32 {
        // Fixed xorshift64* stream, high 32 bits used as the denominator.
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        let uniform = (x.wrapping_mul(2685821657736338717) >> 32) + 1;
        ((8u64 << 32) / uniform).min(u32::MAX as u64) as u32
    }
}

fn verify(n: usize, mut rng: Samples, mut out: impl Write) -> io::Result<()> {
    let mut exact = Vec::with_capacity(n);
    let mut shards: [Sketch; 8] = Default::default();
    let mut pooled = Sketch::default();
    for i in 0..n {
        let ms = rng.latency();
        exact.push(ms);
        pooled.record(ms).unwrap();
        shards[i % 8].record(ms).unwrap();
    }
    let mut merged = Sketch::default();
    for shard in shards.iter().rev() {
        let restored = Sketch::decode(&shard.encode()).unwrap();
        merged.merge(&restored).unwrap();
    }
    assert_eq!(pooled, merged);
    exact.sort_unstable();
    writeln!(
        out,
        "samples={n} shards=8 serialized_bytes={ENCODED_BYTES} in_memory_bytes={}",
        size_of::<Sketch>()
    )?;
    writeln!(
        out,
        "percentile\texact_ms\tlow_ms\thigh_ms\tupper_error_pct"
    )?;
    for (label, bp) in [
        ("p50", 5000u16),
        ("p90", 9000),
        ("p95", 9500),
        ("p99", 9900),
        ("p99.9", 9990),
        ("p99.99", 9999),
    ] {
        let rank = ((bp as u64 * n as u64 - 1) / 10000) as usize;
        let x = exact[rank];
        let (lo, hi) = merged.quantile(bp).unwrap();
        assert!(lo <= x && x <= hi);
        assert!(16 * (hi - x) < x);
        let err = 100.0 * (hi - x) as f64 / x as f64;
        writeln!(out, "{label}\t{x}\t{lo}\t{hi}\t{err:.3}")?;
    }
    Ok(())
}

fn execute() -> io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let out = io::stdout();
    let mut out = io::BufWriter::new(out.lock());
    let mut rng = Samples(947821013);
    let n = args
        .get(1)
        .and_then(|x| x.parse::<usize>().ok())
        .unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("verify") if args.len() == 2 && (1..=5_000_000).contains(&n) => {
            verify(n, rng, &mut out)?
        }
        Some("stream") if args.len() == 2 && n > 0 => {
            for _ in 0..n {
                writeln!(out, "{}", rng.latency())?;
            }
        }
        Some("replay") if args.len() == 1 => {
            // A burst on browse spans five seconds. The write route
            // slows later, with a different intensity and duration.
            for tick in 0..30u32 {
                for offset in 0..1000 {
                    let time = tick * 1000 + offset;
                    for route in ["browse", "write"] {
                        let scale = match route {
                            "browse" if (8..13).contains(&tick) => 6,
                            "write" if (18..21).contains(&tick) => 3,
                            _ => 1,
                        };
                        writeln!(
                            out,
                            "{time}\t{route}\t{}",
                            rng.latency().saturating_mul(scale)
                        )?;
                    }
                }
            }
        }
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected stream N, verify N (1..5000000) or replay",
            ))
        }
    }
    out.flush()
}
fn main() -> io::Result<()> {
    match execute() {
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

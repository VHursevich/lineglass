use std::io::{self, BufRead, Write};
use std::process;

#[derive(Default)]
struct Histogram {
    // One bin for zero and one per bit length of a positive u32.
    bins: [u64; 32],
    zero: u64,
    total: u64,
    sum: u128,
    max: u32,
}

impl Histogram {
    fn add(&mut self, ms: u32) {
        if ms == 0 {
            self.zero += 1;
        } else {
            self.bins[ms.ilog2() as usize] += 1;
        }
        self.sum += ms as u128;
        self.max = self.max.max(ms);
        self.total += 1;
    }

    fn ranges(&self) -> impl Iterator<Item = (u32, u32, u64)> + '_ {
        std::iter::once((0, 0, self.zero)).chain(self.bins.iter().enumerate().map(|(i, &n)| {
            let lo = 1u32 << i;
            (lo, lo + (lo - 1), n)
        }))
    }

    fn percentile_upper(&self, percent: u8) -> Option<u32> {
        if self.total == 0 || !(1..=100).contains(&percent) {
            return None;
        }
        let rank = (self.total as u128 * percent as u128 + 99) / 100;
        let mut count = 0;
        for (_, hi, n) in self.ranges() {
            count += n;
            if count as u128 >= rank {
                return Some(hi.min(self.max));
            }
        }
        None
    }

    fn report(&self, mut out: impl Write) -> io::Result<()> {
        if self.total == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "no observations",
            ));
        }
        writeln!(
            out,
            "n = {}    mean = {:.2} ms    max = {} ms",
            self.total,
            self.sum as f64 / self.total as f64,
            self.max
        )?;
        for p in [50, 95, 99] {
            write!(out, "p{p} <= {} ms    ", self.percentile_upper(p).unwrap())?;
        }
        writeln!(out, "\n")?;
        let peak = self.ranges().map(|(_, _, n)| n).max().unwrap();
        for (lo, hi, n) in self.ranges().filter(|r| r.2 > 0) {
            let width = ((n as u128 * 32 + peak as u128 - 1) / peak as u128) as usize;
            writeln!(out, "{lo:>6}..{hi:<6} ms  {} {n}", "▰".repeat(width))?;
        }
        Ok(())
    }
}

fn read(input: impl BufRead) -> io::Result<Histogram> {
    let mut h = Histogram::default();
    for (i, line) in input.lines().enumerate() {
        let line = line?;
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        let value = s.parse().map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("line {}: expected whole milliseconds in u32 range", i + 1),
            )
        })?;
        h.add(value);
    }
    Ok(h)
}
fn main() {
    if let Err(e) = read(io::stdin().lock()).and_then(|h| h.report(io::stdout().lock())) {
        if e.kind() != io::ErrorKind::BrokenPipe {
            eprintln!("lineglass: {e}");
            process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries() {
        let h = read(&b"0\n1\n2\n3\n4294967295"[..]).unwrap();
        assert_eq!(h.zero, 1);
        assert_eq!(h.bins[1], 2);
        assert_eq!(h.percentile_upper(100), Some(u32::MAX));
        assert_eq!(h.percentile_upper(50), Some(3));
    }
    #[test]
    fn nearest_ranks_are_never_understated() {
        let mut h = Histogram::default();
        for x in (0..1000).rev() {
            h.add(x);
        }
        for p in 1..=100 {
            let exact = 10 * p as u32 - 1;
            let upper = h.percentile_upper(p).unwrap();
            assert!(upper >= exact && upper < 2 * exact);
        }
    }
    #[test]
    fn comments_and_empty_streams() {
        let h = read(&b"# test\n\n"[..]).unwrap();
        assert_eq!(h.percentile_upper(50), None);
        assert!(h.report(Vec::new()).is_err());
    }
    #[test]
    fn reject_bad_data() {
        assert!(read(&b"1\n-2"[..]).is_err());
        assert!(read(&b"4294967296"[..]).is_err());
    }
}

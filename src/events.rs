//! Group latency observations without storing all the raw samples.
use lineglass::Sketch;
use std::collections::BTreeMap;
use std::io::{self, BufRead};

pub const GROUP_LIMIT: usize = 256;
pub type Groups = BTreeMap<String, Series>;

#[derive(Default)]
pub struct Series {
    pub latency: Sketch,
    pub misses: u64,
}

impl Series {
    pub fn rate_bp(&self) -> u32 {
        let n = self.latency.count() as u128;
        ((self.misses as u128 * 10_000 + n / 2) / n) as u32
    }
    pub fn allowed(&self, success_bp: u32) -> u64 {
        (self.latency.count() as u128 * (10_000 - success_bp) as u128 / 10_000) as u64
    }
}

pub fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

struct Event<'a> {
    time: u64,
    label: &'a str,
    ms: u32,
}

fn parse(line: &str) -> Option<Event<'_>> {
    let mut fields = line.split_whitespace();
    let time = fields.next()?.parse().ok()?;
    let label = fields.next()?;
    let ms = fields.next()?.parse().ok()?;
    if fields.next().is_some()
        || label.len() > 80
        || !label.as_bytes()[0].is_ascii_alphanumeric()
        || !label
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"/._-:".contains(&c))
    {
        return None;
    }
    Some(Event { time, label, ms })
}

/// Flush a completed time window to a caller-supplied sink. Without a
/// window, aggregate over the entire trace and accept any input order.
pub fn scan(
    mut input: impl BufRead,
    width: Option<u64>,
    limit: u32,
    mut emit: impl FnMut(u64, Groups) -> io::Result<()>,
) -> io::Result<()> {
    let mut groups = Groups::new();
    let mut last = 0;
    let mut start = 0;
    if width == Some(0) {
        return Err(invalid("window must be positive"));
    }
    let mut buffer = String::new();
    let mut number = 0u64;
    loop {
        buffer.clear();
        if input.read_line(&mut buffer)? == 0 {
            break;
        }
        number += 1;
        let line = buffer.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let err = |why: &str| invalid(format!("line {number}: {why}"));
        let event = parse(line).ok_or_else(|| err("expected timestamp_ms label latency_ms"))?;
        if let Some(window) = width {
            if event.time < last {
                return Err(err("timestamp went backwards"));
            }
            last = event.time;
            let tick = event.time - event.time % window;
            if start != tick {
                if !groups.is_empty() {
                    emit(start, std::mem::take(&mut groups))?;
                }
                start = tick;
            }
        }
        let full = groups.len() >= GROUP_LIMIT;
        let series = match groups.get_mut(event.label) {
            Some(existing) => existing,
            None if full => return Err(err("more than 256 labels")),
            None => groups.entry(event.label.to_owned()).or_default(),
        };
        series.latency.record(event.ms).map_err(invalid)?;
        series.misses += u64::from(event.ms > limit);
    }
    if groups.is_empty() {
        return Err(invalid("no observations"));
    }
    emit(start, groups)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_cutoff_inside_a_single_bin() {
        scan(&b"0 a 89\n1 a 90\n1 a 91"[..], None, 90, |_, g| {
            assert_eq!(g["a"].misses, 1);
            assert_eq!(g["a"].allowed(6667), 0);
            assert_eq!(g["a"].allowed(6666), 1);
            assert_eq!(g["a"].rate_bp(), 3333);
            Ok(())
        })
        .unwrap();
    }
    #[test]
    fn no_overflow_or_empty_ranges() {
        let mut rows = vec![];
        scan(
            &b"0 a 0\n99 b 1\n100 a 2\n18446744073709551615 b 3"[..],
            Some(100),
            2,
            |start, g| {
                rows.push((start, g.len()));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(rows, [(0, 2), (100, 1), (18446744073709551600, 1)]);
    }
    #[test]
    fn enforce_group_limit_per_window() {
        let events: String = (0..=GROUP_LIMIT).map(|i| format!("{i} x{i} 1\n")).collect();
        assert!(scan(events.as_bytes(), None, 1, |_, _| Ok(())).is_err());
        assert!(scan(events.as_bytes(), Some(10), 1, |_, _| Ok(())).is_ok());
    }
    #[test]
    fn malformed_rows() {
        for s in [
            "1 1",
            "2 label 1 4",
            "0 +formula 5",
            "0 x 4294967296",
            "#ignore",
            "2 a 3\n1 a 4",
        ] {
            assert!(
                scan(s.as_bytes(), Some(100), 1, |_, _| Ok(())).is_err(),
                "{s}"
            );
        }
    }
}

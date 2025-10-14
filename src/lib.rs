//! Fixed-size mergeable latency summaries for integer milliseconds.
//!
//! The nearest-rank quantile is reported as a closed interval. No
//! assumption is made about the distribution inside an occupied bucket.
//!
//! ```
//! use lineglass::Sketch;
//! let mut first = Sketch::default();
//! first.record(50)?;
//! first.record(101)?;
//! let mut second = Sketch::default();
//! second.record(105)?;
//! first.merge(&second)?;
//! assert_eq!(first.quantile(5000), Some((100, 103)));
//! assert_eq!(first.quantile(10000), Some((105, 105)));
//! # Ok::<(), &'static str>(())
//! ```

mod wire;

/// Values 0..15 plus 16 subdivisions per octave from 2^4 through 2^31.
pub const BUCKETS: usize = 16 + 28 * 16;
pub use wire::ENCODED_BYTES;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sketch {
    bins: [u64; BUCKETS],
    n: u64,
    sum: u128,
    min: u32,
    max: u32,
}

impl Default for Sketch {
    fn default() -> Self {
        Self {
            bins: [0; BUCKETS],
            n: 0,
            sum: 0,
            min: u32::MAX,
            max: 0,
        }
    }
}

fn index(x: u32) -> usize {
    let shift = 27u32.saturating_sub(x.leading_zeros());
    ((shift << 4) + (x >> shift)) as usize
}

fn edges(i: usize) -> (u32, u32) {
    let shift = ((i >> 4) as u32).saturating_sub(1);
    let lo = if i < 16 {
        i as u32
    } else {
        (16 + (i as u32 & 15)) << shift
    };
    (lo, lo + ((1 << shift) - 1))
}

impl Sketch {
    /// Record one observation. Overflow leaves the summary unchanged.
    pub fn record(&mut self, ms: u32) -> Result<(), &'static str> {
        self.n = self.n.checked_add(1).ok_or("sample count overflow")?;
        self.bins[index(ms)] += 1;
        self.min = self.min.min(ms);
        self.max = self.max.max(ms);
        self.sum += ms as u128;
        Ok(())
    }

    /// Combine disjoint inputs without introducing extra approximation.
    /// A successful count check also bounds each bucket and the u128 sum.
    pub fn merge(&mut self, other: &Self) -> Result<(), &'static str> {
        self.n = self.n.checked_add(other.n).ok_or("sample count overflow")?;
        for (dst, src) in self.bins.iter_mut().zip(&other.bins) {
            *dst += *src;
        }
        self.sum += other.sum;
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
        Ok(())
    }

    pub fn count(&self) -> u64 {
        self.n
    }
    pub fn sum(&self) -> u128 {
        self.sum
    }
    pub fn range(&self) -> Option<(u32, u32)> {
        (self.n > 0).then_some((self.min, self.max))
    }

    /// Nearest-rank percentile in basis points. 1 = p0.01 and
    /// 10000 = p100. Empty input and invalid requests return None.
    pub fn quantile(&self, bp: u16) -> Option<(u32, u32)> {
        if self.n == 0 || !(1..=10000).contains(&bp) {
            return None;
        }
        let rank = ((self.n as u128 * bp as u128 + 9999) / 10000) as u64;
        if rank == 1 {
            return Some((self.min, self.min));
        }
        if rank == self.n {
            return Some((self.max, self.max));
        }
        let mut cumulative = 0;
        for (i, &n) in self.bins.iter().enumerate() {
            cumulative += n;
            if cumulative >= rank {
                let (lo, hi) = edges(i);
                return Some((lo.max(self.min), hi.min(self.max)));
            }
        }
        unreachable!("histogram bin counts must sum to the total")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries_partition_all_unsigned_values() {
        let mut next = 0u64;
        for i in 0..BUCKETS {
            let (lo, hi) = edges(i);
            assert_eq!(lo as u64, next);
            assert_eq!(index(lo), i);
            assert_eq!(index(hi), i);
            assert!(lo == hi || (hi - lo) * 16 < lo);
            next = hi as u64 + 1;
        }
        assert_eq!(next, 1u64 << 32);
    }

    #[test]
    fn interval_encloses_exact_rank_for_every_supported_percentile() {
        let mut sketch = Sketch::default();
        let mut exact: Vec<_> = (0..10_010u32)
            .map(|i| i.wrapping_mul(949_243).rotate_right(i % 32))
            .collect();
        exact.extend([0, 0, 1, 16, 31, 32, u32::MAX]);
        for &v in &exact {
            sketch.record(v).unwrap();
        }
        exact.sort_unstable();
        for bp in 1..=10_000 {
            let value = exact[(bp as usize * exact.len() - 1) / 10_000];
            let (lo, hi) = sketch.quantile(bp).unwrap();
            assert!(lo <= value && value <= hi);
            assert!(value == 0 || (hi - value) * 16 < value);
        }
    }

    #[test]
    fn empty_and_small_counts() {
        let mut sketch = Sketch::default();
        assert_eq!(sketch.range(), None);
        assert_eq!(sketch.quantile(1), None);
        sketch.record(u32::MAX).unwrap();
        sketch.record(0).unwrap();
        assert_eq!(sketch.quantile(0), None);
        assert_eq!(sketch.quantile(10001), None);
        assert_eq!(sketch.quantile(5000), Some((0, 0)));
        assert_eq!(sketch.quantile(5001), Some((u32::MAX, u32::MAX)));
    }

    #[test]
    fn associative_and_commutative_across_partitions() {
        let mut shards: [Sketch; 7] = Default::default();
        let mut pooled = Sketch::default();
        for i in 0..300_000u32 {
            let ms = i.wrapping_mul(10103).rotate_left(17);
            pooled.record(ms).unwrap();
            shards[i as usize % 7].record(ms).unwrap();
        }
        let combine = |items: &[Sketch]| {
            let mut s = Sketch::default();
            for piece in items {
                s.merge(piece).unwrap();
            }
            s
        };
        assert_eq!(combine(&shards), pooled);
        shards.reverse();
        assert_eq!(combine(&shards), pooled);
        let mut joined = combine(&shards[0..4]);
        joined.merge(&combine(&shards[4..])).unwrap();
        assert_eq!(joined, pooled);
    }

    #[test]
    fn overflow_rejection_is_atomic() {
        let mut s = Sketch::default();
        s.record(u32::MAX).unwrap();
        let mut full = Sketch::default();
        for _ in 0..64 {
            full.merge(&s).unwrap();
            let copy = s.clone();
            let _ = s.merge(&copy);
        }
        assert_eq!(full.count(), u64::MAX);
        let before = full.clone();
        assert!(full.merge(&s).is_err());
        assert!(full.record(7).is_err());
        assert_eq!(full, before);
        assert_eq!(full.quantile(9999), Some((u32::MAX, u32::MAX)));
    }
}

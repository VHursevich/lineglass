//! Fixed-width little-endian snapshot. All fields are versioned together.
use super::{edges, index, Sketch, BUCKETS};

const MAGIC: &[u8; 8] = b"LGMS\x01\0\0\0";
pub const ENCODED_BYTES: usize = 40 + 8 * BUCKETS;

impl Sketch {
    /// Version 1 stores the magic, count, sum, minimum, maximum and bins.
    pub fn encode(&self) -> [u8; ENCODED_BYTES] {
        let mut bytes = [0; ENCODED_BYTES];
        bytes[..8].copy_from_slice(MAGIC);
        bytes[8..16].copy_from_slice(&self.n.to_le_bytes());
        bytes[16..32].copy_from_slice(&self.sum.to_le_bytes());
        bytes[32..36].copy_from_slice(&self.min.to_le_bytes());
        bytes[36..40].copy_from_slice(&self.max.to_le_bytes());
        for (chunk, n) in bytes[40..].chunks_exact_mut(8).zip(&self.bins) {
            chunk.copy_from_slice(&n.to_le_bytes());
        }
        bytes
    }

    /// Reject truncated, incompatible and internally inconsistent input.
    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() != ENCODED_BYTES || &bytes[..8] != MAGIC {
            return Err("wrong snapshot size or version");
        }
        let mut sketch = Self {
            n: u64::from_le_bytes(bytes[8..16].try_into().unwrap()),
            sum: u128::from_le_bytes(bytes[16..32].try_into().unwrap()),
            min: u32::from_le_bytes(bytes[32..36].try_into().unwrap()),
            max: u32::from_le_bytes(bytes[36..40].try_into().unwrap()),
            bins: [0; BUCKETS],
        };
        for (dst, chunk) in sketch.bins.iter_mut().zip(bytes[40..].chunks_exact(8)) {
            *dst = u64::from_le_bytes(chunk.try_into().unwrap());
        }
        if !sketch.valid() {
            return Err("inconsistent latency snapshot");
        }
        Ok(sketch)
    }

    fn valid(&self) -> bool {
        if self.n == 0 {
            return self == &Self::default();
        }
        if self.min > self.max
            || self.bins.iter().map(|&n| n as u128).sum::<u128>() != self.n as u128
        {
            return false;
        }
        // Reserve one observation at each recorded extreme. The rest can
        // take any integer in the intersection of its bin and the range.
        let mut low = 0u128;
        let mut high = 0u128;
        for (i, &n) in self.bins.iter().enumerate() {
            let mut remaining = n as u128;
            if i == index(self.min) {
                if remaining == 0 {
                    return false;
                }
                remaining -= 1;
                low += self.min as u128;
                high += self.min as u128;
            }
            if self.min != self.max && i == index(self.max) {
                if remaining == 0 {
                    return false;
                }
                remaining -= 1;
                low += self.max as u128;
                high += self.max as u128;
            }
            if remaining > 0 {
                let (a, b) = edges(i);
                if a > self.max || b < self.min {
                    return false;
                }
                low += remaining * a.max(self.min) as u128;
                high += remaining * b.min(self.max) as u128;
            }
        }
        (low..=high).contains(&self.sum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_extrema_in_one_or_many_buckets() {
        let mut s = Sketch::default();
        assert_eq!(Sketch::decode(&s.encode()), Ok(s.clone()));
        for value in [100, 102, 100, 103, 109, 0, u32::MAX] {
            s.record(value).unwrap();
            assert_eq!(Sketch::decode(&s.encode()), Ok(s.clone()));
        }
    }
    #[test]
    fn reject_bad_count_sum_and_extrema() {
        let mut s = Sketch::default();
        s.record(100).unwrap();
        s.record(103).unwrap();
        assert!(Sketch::decode(&s.encode()[1..]).is_err());
        for byte in [0, 4, 8, 16, 32, 36, 40] {
            let mut copy = s.encode();
            copy[byte] ^= 1;
            assert!(Sketch::decode(&copy).is_err(), "{byte}");
        }
    }
}

# Fixed-width duration sketches

The stream format is one unsigned duration per line in milliseconds. Use a snapshot per disjoint shard, then aggregate those snapshots. Multiple files can be passed straight to `report`. The two-step form below also preserves the pooled sketch for later use.

```sh
cargo build --release --locked
tool=target/release/lineglass
printf '10\n40\n110\n' | "$tool" pack > first.lg
printf '8\n5\n180\n' | "$tool" pack > second.lg
"$tool" merge first.lg second.lg > both.lg
"$tool" report both.lg
"$tool" pack < example.ms | "$tool" report -
```

These files contain pooled integer durations only. Route labels, timestamps and cutoff counts belong to the separate events workflow. A repeated file contributes its samples again. Use distinct output paths because shell redirection truncates the destination before starting the process.

## Where the error comes from

The first 32 millisecond values have exact bins. For larger x, let `k = floor(log2(x)) − 4`. Its bin has width 2ᵏ and begins at the preceding multiple of 2ᵏ. There are 16 bins in each octave, plus 16 extra bins for 0–15. In total the sketch carries 464 unsigned 64-bit counters, the count, sum and observed extrema.

To find the nearest-rank interval, select the first bin whose running total reaches `ceil(n × bp / 10000)`, where bp is the requested percentile in basis points. Intersect the interval with the sample range. Ranks one and n return exact extrema.

A non-singleton bin starts at or above 16 × 2ᵏ. Its upper endpoint can overstate a value by at most 2ᵏ − 1. For any positive value this is strictly less than 6.25% of that value. Zero stays exact. The bound concerns value error at the selected rank. It implies no guarantee about a population beyond the trace.

## Repeat the comparison against a sorted vector

```sh
cargo run --release --locked --example tail -- verify 1000000
```

The [generator](examples/tail.rs) draws a deterministic reciprocal tail. It divides 8 × 2³² by a pseudorandom integer in 1 through 2³², floors the result and caps it at the largest u32. The verification mode sorts all observations for an exact reference. It checks eight independently serialized shards merged in reverse order against one pass over the same samples.

| Rank | Exact ms | Sketch interval ms | Upper error |
|---|---:|---:|---:|
| p50 | 16 | 16–16 | 0% |
| p90 | 80 | 80–83 | 3.750% |
| p95 | 159 | 152–159 | 0% |
| p99 | 799 | 768–799 | 0% |
| p99.9 | 7,801 | 7,680–7,935 | 1.718% |
| p99.99 | 79,917 | 77,824–81,919 | 2.505% |

CI checks the [machine-readable results](examples/quantiles.tsv), the bounds of all 464 bins, all 10,000 supported ranks on a separate vector and byte equivalence between pooled and merged streams. Verification mode deliberately allocates the reference vector and limits it to five million samples.

## Stream without the reference vector

```sh
cargo build --release --locked --example tail
cargo build --release --locked
target/release/examples/tail stream 10000000 | target/release/lineglass pack > ten-million.lg
wc -c ten-million.lg
target/release/lineglass report ten-million.lg
```

The output occupies 3,752 bytes at ten observations or ten million. On one x86-64 Linux run with Rust 1.75 the in-memory sketch was 3,744 bytes. GNU time on the consumer alone measured 2,136 KiB peak resident memory for the ten-million-row pipe. The process also holds I/O buffers, its longest line and runtime state. A one-million-observation integration test writes repeated chunks through a real pipe and checks the decoded count, sum and median.

## Snapshot format, version 1

| Byte offset | Encoding | Meaning |
|---:|---|---|
| 0 | 8 bytes | ASCII LGMS, then 01 00 00 00 in hex |
| 8 | u64 LE | Count |
| 16 | u128 LE | Sum in ms |
| 32 | u32 LE | Minimum |
| 36 | u32 LE | Maximum |
| 40 | 464 × u64 LE | Counts in ascending bin order |

The empty library sketch has a minimum sentinel of u32::MAX, maximum zero and empty counts. The CLI rejects an empty text stream. A merge checks the combined count for overflow before changing either summary. Since every duration fits a u32, the sum of at most 2⁶⁴ − 1 observations always fits a u128.

The reader checks size, version, bin totals and whether the recorded extrema and sum can occur together. These consistency checks do not detect every possible file alteration.

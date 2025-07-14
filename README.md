# Lineglass

A latency histogram for the end of a shell pipeline. Read one duration per line, keep 33 counters, and see how far the tail extends.

```text
n = 240    mean = 42.75 ms    max = 457 ms
p50 <= 31 ms    p95 <= 127 ms    p99 <= 457 ms

     2..3      ms  ▰ 2
     4..7      ms  ▰▰▰▰▰▰▰▰▰▰▰ 22
     8..15     ms  ▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰ 68
    16..31     ms  ▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰ 63
    32..63     ms  ▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰ 42
    64..127    ms  ▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰ 31
   128..255    ms  ▰▰ 4
   256..511    ms  ▰▰▰▰ 8
```

## Pipe in a trace

Rust 1.67 or later provides the integer logarithm used to choose a bucket. No external crates are required. The sample below uses synthetic durations.

```sh
cargo run --release < example.ms
printf '0\n1\n2\n250\n' | target/release/lineglass
cargo test
```

Input is UTF-8 text with unsigned integer milliseconds (0–4,294,967,295). Blank lines and lines beginning with `#` are ignored. Invalid samples stop the run with a line number and exit code 2. A stream without observations also exits with 2.

## Read the bounds

Each nonzero sample goes into the bucket for its highest set bit. Zero has its own counter. Count, sum and maximum are tracked separately. Memory use is independent of the number of samples and includes the longest input line.

The 95th percentile of the example sits in the **64–127 ms** bucket. The tool reports the upper bound, capped at the observed maximum. It uses nearest ranks, so a bound at or below your target confirms the target was met on this trace. A higher bound can be inconclusive. Use a finer histogram or retain the original observations if you need an exact cutoff.

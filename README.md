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

The 95th percentile of the example sits in the **64–127 ms** bucket. The tool reports the upper bound, capped at the observed maximum. It uses nearest ranks, so a bound at or below your target confirms the target was met on this trace. A higher bound can be inconclusive. For a known cutoff, use the event reader below. It counts exact misses before binning each observation.

## Find the bad second

The [night trace](examples/night.tsv) is synthetic. Each line contains a timestamp in milliseconds, a route label and a duration in milliseconds. Suppose at least 80% of requests should finish within 100 ms. Evaluate each one-second window with at least three observations.

```sh
cargo build --release --locked
target/release/lineglass windows 1000 100 8000 3 < examples/night.tsv
```

```text
start_ms  label    n   mean_ms   p95_le_ms  max_ms  misses  allowed  status
0         browse   5     83.60         111     111       1        1  pass
0         play     2    113.00         143     143       1        0  small
1000      browse   5     98.60         125     125       2        1  miss
1000      play     3    100.33         108     108       1        0  miss
2000      browse   5     87.40          90      90       0        1  pass
2000      play     1     92.00          92      92       0        0  small
2000      search   1     40.00          40      40       0        0  small
```

Look at `browse` at 1000 ms. Its mean looks fine. Two of five requests missed the cutoff and it only had room for one. The command exits with 1. Its [actual output](examples/windows.tsv) uses tabs.

`windows WIDTH_MS LIMIT_MS SUCCESS_BP [MIN_N]` splits an ordered trace at multiples of WIDTH_MS starting at zero. An event on a boundary starts the next window. Empty windows are skipped, the last window is flushed at EOF, and labels are sorted within a window. A duration exactly at LIMIT_MS passes. The allowed miss count is the floor of `n × (10000 − SUCCESS_BP) / 10000`. The p95 column is still a histogram bound.

## Compare runs without mixing routes

```sh
target/release/lineglass compare examples/day.tsv examples/night.tsv 100 500 3
```

In this [comparison](examples/changes.tsv), the miss rate for `browse` climbs from 10% to 20%. The miss rate for `play` drops from 60% to 33.33%. The gate fails because the increase for `browse` exceeds five percentage points and because `feed` disappears. A new route has no baseline, so it only appears in the report.

`compare BEFORE AFTER LIMIT_MS TOLERANCE_BP [MIN_N]` reads two files in any order. It aggregates each label across its whole trace and rounds each miss rate to the nearest basis point (0.01 percentage points, ties up) before subtraction. An increase equal to the tolerance passes. This is a deterministic check on observations, with no inference about future requests.

Both commands expect three whitespace-separated fields. Timestamps fit u64 and durations fit u32. A label starts with an ASCII letter or digit and may also contain `/._-:`, up to 80 bytes total. Use stable labels, e.g. `album/:id`. The limit is 256 distinct labels per active window or per input file in comparison mode. The histogram state scales with that label count and the reader holds one input line.

| Exit | Meaning |
| --- | --- |
| 0 | All eligible rows passed |
| 1 | Budget missed, rate regressed or baseline label missing |
| 2 | Invalid input, arguments or read error. Discard any earlier streamed rows |
| 3 | No eligible rows reached MIN_N and no missing labels were found |

MIN_N defaults to 1. In comparisons both sides must meet it. A missing baseline label always fails, even when it had very few observations.

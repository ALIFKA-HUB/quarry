# Quarry v1.0 — Official 10,000-Document Benchmark Report

| Metric | Measured Value |
|---|---|
| **Corpus Size** | `10000` documents (`8.22 MiB` raw UTF-8 text & code) |
| **Indexing Time** | `2.04 s` (`4897 docs/sec`, `4.03 MiB/sec`) |
| **Index Footprint (`.qseg`)** | `10.17 MiB` (`123.7%` of raw corpus including LZ4 snippet store) |
| **Query Latency `p50`** | `3.51 ms` |
| **Query Latency `p95`** | `7.28 ms` |
| **Query Latency `p99`** | `8.66 ms` (Target: `< 15.00 ms`) |
| **CRC32 Crash-Truncation Guard** | `Verified (Corrupt tail rejected)` |

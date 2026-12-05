# Quarry v1.0 — Official 10,000-Document Benchmark Report

| Metric | Measured Value |
|---|---|
| **Corpus Size** | `10000` documents (`8.22 MiB` raw UTF-8 text & code) |
| **Indexing Time** | `2.09 s` (`4786 docs/sec`, `3.93 MiB/sec`) |
| **Index Footprint (`.qseg`)** | `10.17 MiB` (`123.7%` of raw corpus including LZ4 snippet store) |
| **Query Latency `p50`** | `3.43 ms` |
| **Query Latency `p95`** | `8.61 ms` |
| **Query Latency `p99`** | `12.97 ms` (Target: `< 15.00 ms`) |
| **CRC32 Crash-Truncation Guard** | `Verified (Corrupt tail rejected)` |

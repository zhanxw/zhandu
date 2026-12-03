## Linux x86_64

Median of warm-cache paired runs. Memory is median peak from three separate executions.

| Layout / mode | Before ms | After ms | Speedup | Before MiB | After MiB |
|---|---:|---:|---:|---:|---:|
| wide cli/1 | 58.2 | 52.0 | 1.12× | 16.54 | 14.92 |
| wide cli/4 | 34.7 | 32.1 | 1.08× | 16.73 | 15.25 |
| wide cli/8 | 35.0 | 31.9 | 1.10× | 16.74 | 15.16 |
| wide live-fresh/8 | 37.3 | 32.6 | 1.14× | 30.47 | 27.12 |
| wide live-cached/8 | 46.4 | 41.5 | 1.12× | 35.03 | 33.73 |
| siblings cli/1 | 53.5 | 46.7 | 1.15× | 15.12 | 14.00 |
| siblings cli/4 | 25.4 | 22.3 | 1.14× | 15.75 | 14.50 |
| siblings cli/8 | 26.1 | 22.5 | 1.16× | 16.12 | 14.88 |
| siblings live-fresh/8 | 27.0 | 22.7 | 1.19× | 24.56 | 22.72 |
| siblings live-cached/8 | 39.5 | 33.8 | 1.17× | 30.52 | 28.06 |
| nested cli/1 | 76.3 | 48.5 | 1.57× | 13.96 | 12.87 |
| nested cli/4 | 46.3 | 32.1 | 1.44× | 14.62 | 13.50 |
| nested cli/8 | 52.4 | 37.8 | 1.39× | 14.75 | 13.62 |
| nested live-fresh/8 | 60.5 | 39.5 | 1.53× | 25.62 | 23.25 |
| nested live-cached/8 | 81.2 | 48.8 | 1.66× | 29.70 | 28.60 |

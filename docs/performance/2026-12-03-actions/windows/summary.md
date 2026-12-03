## Windows AMD64

Median of warm-cache paired runs. Memory is median peak from three separate executions.

| Layout / mode | Before ms | After ms | Speedup | Before MiB | After MiB |
|---|---:|---:|---:|---:|---:|
| wide cli/1 | 909.0 | 910.4 | 1.00× | 16.23 | 15.57 |
| wide cli/4 | 439.1 | 445.1 | 0.99× | 16.77 | 16.40 |
| wide cli/8 | 438.0 | 440.4 | 0.99× | 16.75 | 15.87 |
| wide live-fresh/8 | 435.6 | 434.5 | 1.00× | 24.68 | 21.30 |
| wide live-cached/8 | 452.4 | 446.0 | 1.01× | 28.86 | 26.25 |
| siblings cli/1 | 924.4 | 926.6 | 1.00× | 15.59 | 14.33 |
| siblings cli/4 | 399.2 | 405.9 | 0.98× | 17.13 | 16.81 |
| siblings cli/8 | 397.3 | 399.8 | 0.99× | 16.53 | 15.20 |
| siblings live-fresh/8 | 404.1 | 401.8 | 1.01× | 23.95 | 21.41 |
| siblings live-cached/8 | 414.3 | 405.9 | 1.02× | 29.30 | 27.25 |
| nested cli/1 | 962.1 | 961.8 | 1.00× | 15.00 | 13.83 |
| nested cli/4 | 477.8 | 483.4 | 0.99× | 15.53 | 14.23 |
| nested cli/8 | 484.9 | 485.4 | 1.00× | 15.71 | 14.36 |
| nested live-fresh/8 | 489.2 | 485.9 | 1.01× | 22.76 | 20.45 |
| nested live-cached/8 | 512.2 | 496.1 | 1.03× | 27.88 | 25.37 |

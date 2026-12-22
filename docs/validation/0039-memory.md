# Memory against the reference apps (#39)

- Date: 2026-12-22
- Machine: one Fedora KDE laptop, 16 threads, Wayland.
- Versions: UniChat built from `main` (release), TuiMessenger `0.1.8-profiles-pins`, ZapFast 0.22.1.
- Tool: `scripts/measure-memory.py`.

## Conditions and boundaries

Each app idle for at least two minutes, showing its chat list with real accounts. Five samples over a minute; the median. Each entry is a process and its children, read from `/proc/*/smaps_rollup`. The figures are not of equal workloads: ZapFast holds one WhatsApp account, while the backend bridges WhatsApp and Telegram.

## Results

| Setup | Processes | RSS MB | PSS MB |
| --- | --- | --- | --- |
| UniChat and its backend service | 129 + 132 | 261 | 217 |
| ZapFast | 163 | 163 | 121 |
| TuiMessenger: backend, TUI and its terminal | 105 + 90 + 101 | 296 | 172 |

Idle CPU stayed between 0 and 0.2 % for all of them.

UniChat alone took 88 to 96 MB of PSS across the two runs. The backend took 74 to 129 MB: with the TUI open it shares the pages of the same program with it, so its figure depends on what else runs.

## What it says

UniChat's window is lighter than ZapFast, but with its backend the whole takes about 96 MB of PSS more. These are one machine and one day; treat differences under 20 MB as noise.

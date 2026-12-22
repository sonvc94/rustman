# Benchmarks: Rustman 0.1.0 and Postman 11.80.4

The numbers in the README's "Rustman vs Postman" table come from the runs on this page.

## Results

2026-12-22 09:24 +0700 · Mac18,5, Apple M6, 16 GB RAM · macOS 27.2.1 (26B131)  
Rustman 0.1.0 (x86_64+arm64) · Postman 11.80.4 (arm64)  
Load average 9.6 at start, 2.3 at end

| Median (raw runs) | Rustman | Postman |
| --- | --- | --- |
| Download (macOS), MB | **18.3** | **122.6** |
| Download (Windows x64 installer), MB | **12.3** | **147.8** |
| Installed size, MB | **39.9** | **319.2** |
| Cold start: window on screen, s | **0.49** (0.43, 0.51, 0.71, 0.49, 0.49) | **1.53** (1.57, 1.76, 1.53, 1.51, 1.45) |
| Cold start: finished loading, s | **0.60** (0.49, 0.62, 0.76, 0.60, 0.54) | **2.53** (2.84, 2.76, 2.53, 2.51, 2.46) |
| Warm start: window on screen, s | **0.17** (0.19, 0.14, 0.17, 0.18, 0.12) | **0.48** (0.90, 0.48, 0.48, 0.47, 0.49) |
| Warm start: finished loading, s | **0.23** (0.25, 0.19, 0.23, 0.24, 0.18) | **1.59** (2.13, 1.48, 1.59, 1.69, 1.50) |
| Idle memory (footprint), MB | **56** (56, 56, 56) | **493** (489, 493, 499) |
| Idle memory (RSS sum), MB | **108** (108, 108, 108) | **758** (758, 758, 768) |
| Processes | **1** (1, 1, 1) | **5** (5, 5, 5) |
| Idle CPU, % of one core | **0.00** (0.00, 0.00, 0.00) | **1.08** (1.19, 1.08, 0.85) |

"Installed size" is disk space used, as `du` reports it. MB is 1,000,000 bytes everywhere.

**Second run.** The script was run a second time from a clean shell to check that the numbers repeat. The README uses the first run.

2026-12-22 09:28 +0700 · Mac18,5, Apple M6, 16 GB RAM · macOS 27.2.1 (26B131)  
Rustman 0.1.0 (x86_64+arm64) · Postman 11.80.4 (arm64)  
Load average 2.2 at start, 3.6 at end

| Median (raw runs) | Rustman | Postman |
| --- | --- | --- |
| Download (macOS), MB | **18.3** | **122.6** |
| Download (Windows x64 installer), MB | **12.3** | **147.8** |
| Installed size, MB | **39.9** | **319.2** |
| Cold start: window on screen, s | **0.48** (0.48, 0.43, 0.48, 0.44, 0.48) | **1.53** (1.52, 1.53, 2.00, 1.73, 1.51) |
| Cold start: finished loading, s | **0.53** (0.54, 0.49, 0.54, 0.50, 0.53) | **2.74** (2.74, 2.55, 3.25, 2.95, 2.51) |
| Warm start: window on screen, s | **0.17** (0.16, 0.17, 0.17, 0.15, 0.18) | **0.45** (0.44, 0.47, 0.51, 0.45, 0.45) |
| Warm start: finished loading, s | **0.22** (0.22, 0.22, 0.23, 0.21, 0.23) | **1.46** (1.38, 1.48, 1.46, 1.51, 1.46) |
| Idle memory (footprint), MB | **56** (56, 56, 56) | **503** (503, 511, 486) |
| Idle memory (RSS sum), MB | **108** (108, 108, 108) | **771** (770, 778, 771) |
| Processes | **1** (1, 1, 1) | **5** (5, 5, 5) |
| Idle CPU, % of one core | **0.00** (0.00, 0.00, 0.00) | **1.18** (1.18, 0.83, 2.00) |

## Reproduce

```sh
scripts/bench-compare.py --dmg Rustman-0.1.0-macos-universal.dmg --json results.json
```

It needs macOS, the Xcode command line tools (`lipo`), Python 3.9 or newer and an installed Postman (`--postman` for another path). It takes about four minutes, opens and closes both apps many times, and should have the machine to itself. If the Windows installer lies next to the DMG, its size is reported too.

## Method

- **Same treatment for both apps.** Each runs as a copy in a temporary directory with its own empty home and data directory, signed out. The executable inside the bundle is started directly, and the apps take turns. One uncounted run per app creates its profile first.
- **"Window on screen"** is the time from starting the process until macOS lists a normal, visible window of that process that is at least 400 × 300 points. Both apps show their window only once it has content to paint, but that content may still be a loading state.
- **"Finished loading"** is the time from starting the process until the start of the first full second in which the whole process tree uses less than 10% of one CPU core. This catches work an app does after its window appears.
- **Cold start** is the first launch of a brand-new copy of the app (an APFS clone), so none of its files are in the file cache and macOS checks its signature again. It is not a start after a reboot: system libraries stay cached. **Warm start** launches the same copy again.
- **Idle memory** is the physical footprint, which Activity Monitor shows as "Memory", summed over every process of the app, 10 seconds after loading finished. The sum of resident sizes (RSS) is listed as well; it counts memory shared between processes more than once.
- **Idle CPU** is the CPU time of the whole process tree over the next 15 seconds. 100% is one core.
- **Download sizes.** Rustman: the size of the release files. Postman: the size its own download server reports for this version: [macOS arm64](https://dl.pstmn.io/download/version/11.80.4/osx_arm64) and [Windows x64](https://dl.pstmn.io/download/version/11.80.4/win64).

## Limitations

- One Mac, one day. Other machines will give other numbers.
- **Postman 11.80.4 is not the newest Postman.** It is the version that was installed on the test machine. On the day of the test, Postman's updater offered 11.119.3, which was not measured.
- Postman's self-updater was blocked during the runs. Without that, it downloads and installs the newer version in the middle of the test.
- Rustman's macOS build is universal (Apple Silicon and Intel), and Postman's is Apple Silicon only. This makes Rustman's download and installed size larger than an equivalent single-architecture build would be.
- Both apps were idle with an empty, signed-out profile. Real workspaces use more memory in both. Postman was online and could reach its servers.
- Apart from the installer sizes, nothing was measured on Windows.
- The benchmark was written by the Rustman project. The script is in the repository so that you can check it and run it yourself.

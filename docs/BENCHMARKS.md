# Benchmarks: Rustman 0.1.1 and Postman 12.42.1

The numbers in the README's "Rustman vs Postman" table come from the runs on this page.

## Results

2026-12-22 09:53 +0700 · Mac18,5, Apple M6, 16 GB RAM · macOS 27.2.1 (26B131)  
Rustman 0.1.1 (x86_64+arm64) · Postman 12.42.1 (arm64)  
Load average 4.5 at start, 3.3 at end

| Median (raw runs) | Rustman | Postman |
| --- | --- | --- |
| Download (macOS), MB | **18.3** | **211.8** |
| Download (Windows x64 installer), MB | **12.3** | **220.9** |
| Installed size, MB | **39.9** | **502.0** |
| Cold start: window on screen, s | **0.45** (0.45, 0.59, 0.44, 0.67, 0.43) | **1.76** (2.00, 1.73, 1.97, 1.76, 1.71) |
| Cold start: finished loading, s | **0.50** (0.50, 0.64, 0.49, 0.72, 0.48) | **2.64** (2.95, 2.62, 2.75, 2.64, 2.49) |
| Warm start: window on screen, s | **0.16** (0.16, 0.16, 0.14, 0.16, 0.14) | **0.37** (0.54, 0.34, 0.36, 0.37, 0.38) |
| Warm start: finished loading, s | **0.21** (0.22, 0.21, 0.20, 0.28, 0.20) | **1.17** (1.54, 1.18, 1.14, 1.11, 1.17) |
| Idle memory (footprint), MB | **77** (77, 123, 56) | **497** (497, 499, 492) |
| Idle memory (RSS sum), MB | **110** (111, 110, 108) | **854** (674, 854, 854) |
| Processes | **1** (1, 1, 1) | **5** (5, 5, 5) |
| Idle CPU, % of one core | **0.01** (0.01, 0.01, 0.00) | **0.76** (0.09, 0.94, 0.76) |

"Installed size" is disk space used, as `du` reports it. MB is 1,000,000 bytes everywhere.

**Second run.** The script was run a second time from a clean shell to check that the numbers repeat. The README uses the first run.

2026-12-22 09:57 +0700 · Mac18,5, Apple M6, 16 GB RAM · macOS 27.2.1 (26B131)  
Rustman 0.1.1 (x86_64+arm64) · Postman 12.42.1 (arm64)  
Load average 3.3 at start, 2.0 at end

| Median (raw runs) | Rustman | Postman |
| --- | --- | --- |
| Download (macOS), MB | **18.3** | **211.8** |
| Download (Windows x64 installer), MB | **12.3** | **220.9** |
| Installed size, MB | **39.9** | **502.0** |
| Cold start: window on screen, s | **0.48** (0.47, 0.45, 0.49, 0.48, 0.50) | **1.70** (1.68, 1.74, 1.70, 1.98, 1.70) |
| Cold start: finished loading, s | **0.53** (0.53, 0.51, 0.55, 0.53, 0.56) | **2.53** (2.61, 2.51, 2.47, 2.77, 2.53) |
| Warm start: window on screen, s | **0.17** (0.20, 0.14, 0.14, 0.17, 0.18) | **0.37** (0.35, 0.38, 0.38, 0.35, 0.37) |
| Warm start: finished loading, s | **0.24** (0.25, 0.25, 0.19, 0.22, 0.24) | **1.18** (1.24, 1.18, 1.16, 1.13, 1.21) |
| Idle memory (footprint), MB | **56** (77, 56, 56) | **495** (495, 493, 495) |
| Idle memory (RSS sum), MB | **108** (108, 108, 108) | **857** (857, 858, 857) |
| Processes | **1** (1, 1, 1) | **5** (5, 5, 5) |
| Idle CPU, % of one core | **0.00** (0.00, 0.00, 0.00) | **0.83** (0.83, 0.82, 0.88) |

## Reproduce

```sh
scripts/bench-compare.py --dmg Rustman-0.1.1-macos-universal.dmg --postman <path>/Postman.app --json results.json
```

It needs macOS, the Xcode command line tools (`lipo`), Python 3.9 or newer and a Postman app (`/Applications/Postman.app` unless `--postman` says otherwise). It takes about four minutes, opens and closes both apps many times, and should have the machine to itself. If the Windows installer lies next to the DMG, its size is reported too.

## Method

- **Same treatment for both apps.** Each runs as a copy in a temporary directory with its own empty home and data directory, signed out. The executable inside the bundle is started directly, and the apps take turns. One uncounted run per app creates its profile first.
- **"Window on screen"** is the time from starting the process until macOS lists a normal, visible window of that process that is at least 400 × 300 points. Both apps show their window only once it has content to paint, but that content may still be a loading state.
- **"Finished loading"** is the time from starting the process until the start of the first full second in which the whole process tree uses less than 10% of one CPU core. This catches work an app does after its window appears.
- **Cold start** is the first launch of a brand-new copy of the app (an APFS clone), so none of its files are in the file cache and macOS checks its signature again. It is not a start after a reboot: system libraries stay cached. **Warm start** launches the same copy again.
- **Idle memory** is the physical footprint, which Activity Monitor shows as "Memory", summed over every process of the app, 10 seconds after loading finished. The sum of resident sizes (RSS) is listed as well; it counts memory shared between processes more than once.
- **Idle CPU** is the CPU time of the whole process tree over the next 15 seconds. 100% is one core.
- **Download sizes.** Rustman: the size of the release files. Postman: the size of the file its own download server sends for this version: [macOS arm64](https://dl.pstmn.io/download/version/12.42.1/osx_arm64) and [Windows x64](https://dl.pstmn.io/download/version/12.42.1/win64).

## Limitations

- One Mac, one day. Other machines will give other numbers.
- **Postman 12.42.1 was the current stable version on 2026-12-22.** It was downloaded that day from <https://dl.pstmn.io/download/version/12.42.1/osx_arm64>; Postman's `latest` link gave the same version. An earlier version of this page measured Postman 11.80.4, an old version that was installed on the test Mac.
- Postman's self-updater was blocked during the runs. Without that, it could download and install a newer version in the middle of the test.
- Rustman's macOS build is universal (Apple Silicon and Intel), and Postman's is Apple Silicon only. This makes Rustman's download and installed size larger than an equivalent single-architecture build would be.
- Rustman's idle footprint varied between launches: 56 to 123 MB over the six launches above, while its resident size stayed at 108 to 111 MB. The README uses the median of the first run, 77 MB; the second run's median was 56 MB.
- Both apps were idle with an empty, signed-out profile. Real workspaces use more memory in both. Postman was online and could reach its servers.
- Apart from the installer sizes, nothing was measured on Windows.
- The benchmark was written by the Rustman project. The script is in the repository so that you can check it and run it yourself.

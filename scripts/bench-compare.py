#!/usr/bin/env python3
"""Measure Rustman against the Postman installed on this Mac (macOS only).

  scripts/bench-compare.py --dmg dist/Rustman-0.1.1-macos-universal.dmg

Reports download size, installed size, cold and warm startup, idle memory,
process count and idle CPU: raw runs plus medians, as Markdown (stdout) and,
with --json FILE, as JSON. docs/BENCHMARKS.md explains the method.

Safety: both apps run as throwaway copies in a temporary directory, with HOME,
CFFIXED_USER_HOME and the app's own data directory pointing there too. The
installed Postman and its profile are never started or written, and only
processes running from those copies (or started by them) are ever stopped.
Postman's self-updater is blocked in the copy: it would otherwise replace the
version under test, and download it, in the middle of the measurements.
Standard library only. Windows open on screen while it runs: leave the Mac
alone until it finishes.
"""
import argparse
import ctypes as C
import json
import os
import platform
import plistlib
import re
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import time
import urllib.request

MIN_W, MIN_H = 400, 300  # "main window": at least this big, in points
QUIET_CPU = 10.0  # % of one core: below this for QUIET_S = finished loading
QUIET_S = 1.0
START_TIMEOUT = 60.0

# --- macOS process and window information -----------------------------------

libc = C.CDLL("/usr/lib/libSystem.B.dylib", use_errno=True)
cf = C.CDLL("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")
cg = C.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")


class Rusage(C.Structure):  # struct rusage_info_v0
    _fields_ = [("uuid", C.c_uint8 * 16)] + [
        (n, C.c_uint64)
        for n in "user system idle_wkups int_wkups pageins wired resident footprint start exit".split()
    ]


class Timebase(C.Structure):
    _fields_ = [("numer", C.c_uint32), ("denom", C.c_uint32)]


class Rect(C.Structure):
    _fields_ = [(n, C.c_double) for n in "xywh"]


_tb = Timebase()
libc.mach_timebase_info(C.byref(_tb))
TICK = _tb.numer / _tb.denom / 1e9  # mach time units -> seconds

for fn, res, args in [
    (cf.CFArrayGetCount, C.c_long, [C.c_void_p]),
    (cf.CFArrayGetValueAtIndex, C.c_void_p, [C.c_void_p, C.c_long]),
    (cf.CFDictionaryGetValue, C.c_void_p, [C.c_void_p, C.c_void_p]),
    (cf.CFNumberGetValue, C.c_bool, [C.c_void_p, C.c_long, C.c_void_p]),
    (cf.CFRelease, None, [C.c_void_p]),
    (cg.CGWindowListCopyWindowInfo, C.c_void_p, [C.c_uint32, C.c_uint32]),
    (cg.CGRectMakeWithDictionaryRepresentation, C.c_bool, [C.c_void_p, C.c_void_p]),
    (cg.CGMainDisplayID, C.c_uint32, []),
    (cg.CGDisplayIsAsleep, C.c_uint32, [C.c_uint32]),
]:
    fn.restype, fn.argtypes = res, args
K_PID, K_LAYER, K_ALPHA, K_BOUNDS = (
    C.c_void_p.in_dll(cg, n)
    for n in ("kCGWindowOwnerPID", "kCGWindowLayer", "kCGWindowAlpha", "kCGWindowBounds")
)


def _num(d, key):
    ref, v = cf.CFDictionaryGetValue(d, key), C.c_double()
    if ref:
        cf.CFNumberGetValue(ref, 13, C.byref(v))  # 13 = kCFNumberDoubleType
    return v.value


def windows(pid):
    """Sizes of the normal, visible, on-screen windows owned by `pid`."""
    out, arr = [], cg.CGWindowListCopyWindowInfo(1 | 16, 0)  # on screen, no desktop
    if not arr:
        return out
    for i in range(cf.CFArrayGetCount(arr)):
        d = cf.CFArrayGetValueAtIndex(arr, i)
        if _num(d, K_PID) == pid and _num(d, K_LAYER) == 0 and _num(d, K_ALPHA) > 0:
            r = Rect()
            cg.CGRectMakeWithDictionaryRepresentation(cf.CFDictionaryGetValue(d, K_BOUNDS), C.byref(r))
            out.append((int(r.w), int(r.h)))
    cf.CFRelease(arr)
    return out


def rusage(pid):
    r = Rusage()
    return r if libc.proc_pid_rusage(pid, 0, C.byref(r)) == 0 else None


def exe_path(pid):
    buf = C.create_string_buffer(4096)
    return os.fsdecode(buf.value) if libc.proc_pidpath(pid, buf, 4096) > 0 else ""


def tree(main_pid, bundle):
    """The app's processes: everything running from its bundle, + descendants."""
    pids = (C.c_int * 8192)()
    n = libc.proc_listallpids(pids, C.sizeof(pids))
    parent, members = {}, {main_pid}
    info = (C.c_uint32 * 34)()  # struct proc_bsdinfo; [4] = parent pid
    for pid in pids[:n]:
        if libc.proc_pidinfo(pid, 3, C.c_uint64(0), C.byref(info), 136) == 136:
            parent[pid] = info[4]
            if exe_path(pid).startswith(bundle + "/"):
                members.add(pid)
    while True:
        more = {p for p, pp in parent.items() if pp in members} - members
        if not more:
            return {p for p in members if p in parent}
        members |= more


class CpuMeter:
    """CPU seconds used by a process tree since the last call."""

    def __init__(self, main_pid, bundle):
        self.args, self.seen = (main_pid, bundle), {}
        self.step()

    def step(self):
        used = 0.0
        for pid in tree(*self.args):
            r = rusage(pid)
            if r:
                total = (r.user + r.system) * TICK
                used += total - self.seen.get(pid, 0.0)
                self.seen[pid] = total
        return used


# --- the two apps -----------------------------------------------------------


def plist(bundle):
    with open(os.path.join(bundle, "Contents/Info.plist"), "rb") as f:
        return plistlib.load(f)


class App:
    def __init__(self, name, template, root):
        self.name, self.template = name, template
        self.home = os.path.join(root, name.lower() + "-home")
        self.data = os.path.join(self.home, "data")
        # In ~/Applications of the temporary home, as an installed app would be.
        self.bundle = os.path.join(self.home, "Applications", name + ".app")
        os.makedirs(self.data)
        os.makedirs(os.path.join(self.home, "Library", "Application Support"))
        os.makedirs(os.path.join(self.home, "Library", "Caches"))
        # A file where Postman's updater (Squirrel) needs a directory: it gives up.
        open(os.path.join(self.home, "Library", "Caches", "com.postmanlabs.mac.ShipIt"), "w").close()
        os.makedirs(os.path.dirname(self.bundle))
        info = plist(template)
        self.version = info["CFBundleShortVersionString"]
        self.exe = "Contents/MacOS/" + info["CFBundleExecutable"]
        self.archs = subprocess.check_output(
            ["lipo", "-archs", os.path.join(template, self.exe)], text=True
        ).split()

    def fresh_copy(self):
        """Replace the copy with a new APFS clone, whose files are not cached."""
        shutil.rmtree(self.bundle, ignore_errors=True)
        subprocess.run(["cp", "-c", "-R", "-p", self.template, self.bundle], check=True)

    def launch(self):
        env = {
            "HOME": self.home,
            "CFFIXED_USER_HOME": self.home,
            "TMPDIR": os.environ.get("TMPDIR", "/tmp"),
            "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
            "LANG": "en_US.UTF-8",
            "RUSTMAN_DATA_DIR": self.data,
            "SKIP_MOVE_PROMPT": "true",  # Postman: no "move to Applications?" box
        }
        args = [os.path.join(self.bundle, self.exe)]
        if self.name == "Postman":
            args += [
                "--user-data-path=" + self.data,
                "--user-data-dir=" + self.data,
                "--use-mock-keychain",  # leave the login keychain alone
            ]
        with open(os.path.join(self.home, "output.log"), "ab") as log:
            t0 = time.monotonic()
            proc = subprocess.Popen(
                args, env=env, cwd=self.home, stdin=subprocess.DEVNULL, stdout=log, stderr=log
            )
        return Run(self, proc, t0)


class Run:
    def __init__(self, app, proc, t0):
        self.app, self.proc, self.t0 = app, proc, t0

    def pids(self):
        return tree(self.proc.pid, self.app.bundle)

    def startup(self):
        """(seconds to the first main window, seconds until loading is over)."""
        while not any(w >= MIN_W and h >= MIN_H for w, h in windows(self.proc.pid)):
            if self.proc.poll() is not None:
                sys.exit(f"{self.app.name} exited with {self.proc.returncode} before showing a window")
            if time.monotonic() - self.t0 > START_TIMEOUT:
                sys.exit(f"{self.app.name} showed no window in {START_TIMEOUT:.0f} s")
            time.sleep(0.004)
        window = time.monotonic() - self.t0
        meter = CpuMeter(self.proc.pid, self.app.bundle)
        samples = [(time.monotonic(), 0.0)]
        while time.monotonic() - self.t0 < START_TIMEOUT:
            time.sleep(0.05)
            samples.append((time.monotonic(), meter.step()))
            recent = [s for s in samples if s[0] >= samples[-1][0] - QUIET_S]
            if samples[-1][0] - samples[0][0] >= QUIET_S:
                span = recent[-1][0] - recent[0][0]
                if 100 * sum(c for _, c in recent[1:]) / span < QUIET_CPU:
                    return window, recent[0][0] - self.t0
        return window, None

    def idle(self, wait, sample):
        time.sleep(wait)
        meter, t = CpuMeter(self.proc.pid, self.app.bundle), time.monotonic()
        time.sleep(sample)
        cpu = 100 * meter.step() / (time.monotonic() - t)
        use = [r for r in map(rusage, self.pids()) if r]
        return {
            "footprint_mb": sum(r.footprint for r in use) / 1e6,
            "rss_mb": sum(r.resident for r in use) / 1e6,
            "processes": len(use),
            "cpu_percent": cpu,
        }

    def stop(self):
        pids = self.pids()
        self.proc.terminate()
        try:
            self.proc.wait(5)
        except subprocess.TimeoutExpired:
            pass
        deadline = time.monotonic() + 2
        while (left := (pids & self.pids()) - {self.proc.pid}) and time.monotonic() < deadline:
            time.sleep(0.05)
        if self.proc.poll() is None:
            left.add(self.proc.pid)
        for pid in left:
            try:
                os.kill(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        self.proc.wait()


# --- sizes ------------------------------------------------------------------


def installed_mb(path):
    """Space on disk (allocated blocks), as `du` counts it."""
    return int(subprocess.check_output(["du", "-sk", path], text=True).split()[0]) * 1024 / 1e6


def download_bytes(url):
    req = urllib.request.Request(url, headers={"Range": "bytes=0-0", "User-Agent": "curl"})
    with urllib.request.urlopen(req, timeout=30) as r:
        if r.status == 206:
            return int(re.search(r"/(\d+)$", r.headers["Content-Range"]).group(1))
        # Range ignored and no length reported: read the whole file and count.
        size = 0
        while chunk := r.read(1 << 20):
            size += len(chunk)
        return size


# --- main -------------------------------------------------------------------


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--dmg", required=True, help="Rustman release DMG")
    ap.add_argument("--postman", default="/Applications/Postman.app")
    ap.add_argument("--runs", type=int, default=5, help="cold and warm starts per app")
    ap.add_argument("--idle-runs", type=int, default=3)
    ap.add_argument("--idle-wait", type=float, default=10, help="s between startup and idle sample")
    ap.add_argument("--idle-sample", type=float, default=15, help="s of idle CPU sampling")
    ap.add_argument("--offline", action="store_true", help="skip Postman download sizes")
    ap.add_argument("--json", help="also write raw results here")
    opt = ap.parse_args()
    subprocess.run(["caffeinate", "-u", "-t", "2"])  # wake the display
    if cg.CGDisplayIsAsleep(cg.CGMainDisplayID()):
        sys.exit("the display is asleep: windows would never appear")

    root = os.path.realpath(tempfile.mkdtemp(prefix="rustman-bench-", dir="/private/tmp"))
    awake = subprocess.Popen(["caffeinate", "-di", "-w", str(os.getpid())])
    apps, result = [], {}
    run = None
    try:
        mnt, rm_app = os.path.join(root, "dmg"), os.path.join(root, "Rustman.app")
        os.mkdir(mnt)
        subprocess.run(
            ["hdiutil", "attach", "-quiet", "-readonly", "-nobrowse", "-mountpoint", mnt, opt.dmg], check=True
        )
        try:
            subprocess.run(["cp", "-R", "-p", mnt + "/Rustman.app", rm_app], check=True)
        finally:
            subprocess.run(["hdiutil", "detach", "-quiet", mnt], check=True)
        pm_app = os.path.join(root, "Postman.app")
        subprocess.run(["cp", "-c", "-R", "-p", opt.postman, pm_app], check=True)
        apps = [App("Rustman", rm_app, root), App("Postman", pm_app, root)]
        rm, pm = apps

        def out(*a):
            return subprocess.check_output(a, text=True).strip()

        result = {
            "date": time.strftime("%Y-%m-%d %H:%M %z"),
            "machine": f"{out('sysctl', '-n', 'hw.model')}, {out('sysctl', '-n', 'machdep.cpu.brand_string')}, "
            f"{int(out('sysctl', '-n', 'hw.memsize')) >> 30} GB RAM",
            "os": f"macOS {platform.mac_ver()[0]} ({out('sw_vers', '-buildVersion')})",
            "load_average_at_start": os.getloadavg()[0],
            "apps": {a.name: {"version": a.version, "archs": a.archs} for a in apps},
        }
        res = result["apps"]
        res["Rustman"]["download_mb"] = os.path.getsize(opt.dmg) / 1e6
        setup = opt.dmg.replace("-macos-universal.dmg", "-windows-x64-setup.exe")
        if setup != opt.dmg and os.path.exists(setup):  # built next to the DMG
            res["Rustman"]["download_windows_mb"] = os.path.getsize(setup) / 1e6
        if not opt.offline:
            url = f"https://dl.pstmn.io/download/version/{pm.version}/"
            res["Postman"]["download_mb"] = download_bytes(url + "osx_arm64") / 1e6
            res["Postman"]["download_windows_mb"] = download_bytes(url + "win64") / 1e6
        for a in apps:
            res[a.name].update(installed_mb=installed_mb(a.template), cold=[], warm=[], idle=[])

        # First run of each app creates its profile; not counted.
        for a in apps:
            a.fresh_copy()
            run = a.launch()
            run.startup()
            run.stop()
        # The apps take turns, so drift on the machine affects both.
        for i in range(opt.runs):
            for kind in ("cold", "warm"):
                for a in apps:
                    if kind == "cold":
                        a.fresh_copy()
                    time.sleep(0.5)
                    run = a.launch()
                    window, quiet = run.startup()
                    if kind == "warm" and i < opt.idle_runs:
                        res[a.name]["idle"].append(run.idle(opt.idle_wait, opt.idle_sample))
                    run.stop()
                    if (now := plist(a.bundle)["CFBundleShortVersionString"]) != a.version:
                        sys.exit(f"{a.name} updated itself to {now}: results are not usable")
                    res[a.name][kind].append({"window_s": window, "loaded_s": quiet})
                    print(f"{kind} {i + 1} {a.name}: window {window:.2f} s, loaded {quiet and round(quiet, 2)} s",
                          file=sys.stderr)
        run = None
        result["load_average_at_end"] = os.getloadavg()[0]
    finally:
        if run:
            run.stop()
        lsregister = (
            "/System/Library/Frameworks/CoreServices.framework/Frameworks/"
            "LaunchServices.framework/Support/lsregister"
        )
        for a in apps:  # forget the copies, so links never open them
            for path in (a.bundle, a.template):
                subprocess.run([lsregister, "-u", path], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        awake.terminate()
        shutil.rmtree(root, ignore_errors=True)

    if opt.json:
        with open(opt.json, "w") as f:
            json.dump(result, f, indent=1)
            f.write("\n")
    report(result)


ROWS = [
    ("Download (macOS), MB", lambda a: [a.get("download_mb")], 1),
    ("Download (Windows x64 installer), MB", lambda a: [a.get("download_windows_mb")], 1),
    ("Installed size, MB", lambda a: [a["installed_mb"]], 1),
    ("Cold start: window on screen, s", lambda a: [r["window_s"] for r in a["cold"]], 2),
    ("Cold start: finished loading, s", lambda a: [r["loaded_s"] for r in a["cold"]], 2),
    ("Warm start: window on screen, s", lambda a: [r["window_s"] for r in a["warm"]], 2),
    ("Warm start: finished loading, s", lambda a: [r["loaded_s"] for r in a["warm"]], 2),
    ("Idle memory (footprint), MB", lambda a: [r["footprint_mb"] for r in a["idle"]], 0),
    ("Idle memory (RSS sum), MB", lambda a: [r["rss_mb"] for r in a["idle"]], 0),
    ("Processes", lambda a: [r["processes"] for r in a["idle"]], 0),
    ("Idle CPU, % of one core", lambda a: [r["cpu_percent"] for r in a["idle"]], 2),
]


def report(result):
    names = list(result["apps"])
    print(f"{result['date']} · {result['machine']} · {result['os']}")
    print(" · ".join(f"{n} {a['version']} ({'+'.join(a['archs'])})" for n, a in result["apps"].items()))
    print(f"Load average {result['load_average_at_start']:.1f} at start, {result['load_average_at_end']:.1f} at end\n")
    print("| Median (raw runs) | " + " | ".join(names) + " |")
    print("| --- |" + " --- |" * len(names))
    for label, get, digits in ROWS:
        cells = []
        for n in names:
            v = get(result["apps"][n])
            if not v or None in v:
                cells.append("not measured")
                continue
            cell = f"**{statistics.median(v):.{digits}f}**"
            if len(v) > 1:
                cell += " (" + ", ".join(f"{x:.{digits}f}" for x in v) + ")"
            cells.append(cell)
        print(f"| {label} | " + " | ".join(cells) + " |")


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    main()

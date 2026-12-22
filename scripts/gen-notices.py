#!/usr/bin/env python3
"""Regenerates THIRD_PARTY_NOTICES.txt.

Lists every Rust crate that is linked into the shipped binaries (normal
dependencies of the workspace, for the macOS, Windows and Linux release targets) with
its licence text, plus the fonts embedded in the app. Needs only python3 and
cargo; it reads the crate sources that cargo already downloaded.

    scripts/gen-notices.py           write THIRD_PARTY_NOTICES.txt
    scripts/gen-notices.py --check   fail if the file is out of date
"""
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "THIRD_PARTY_NOTICES.txt")
TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-gnu", "x86_64-unknown-linux-gnu"]
LICENSE_FILE = re.compile(r"^(licen[sc]e|copying|unlicense|notice|copyright)", re.I)
# Fonts compiled into the app, outside any crate's own licence files.
APP_FONTS = [
    ("Noto Sans and Noto Sans Mono, Vietnamese subsets (assets/fonts/)", "assets/fonts/Noto-OFL.txt"),
    ("Phosphor icon font (assets/fonts/, also in the egui-phosphor crate)", "assets/fonts/Phosphor-LICENSE.txt"),
]
# Fonts embedded by epaint_default_fonts (egui): file in the crate -> description.
EGUI_FONTS = [
    ("Ubuntu-Light (egui default proportional font)", "UFL.txt"),
    ("Hack (egui default monospace font, also used for symbols)", "Hack-Regular.txt"),
    ("Noto Emoji and the OFL licence it is under (egui default emoji font)", "OFL.txt"),
    ("emoji-icon-font (egui default icon font)", "emoji-icon-font-mit-license.txt"),
    ("egui-icons (egui default icon subset)", "egui-icons.txt"),
]


def metadata(target):
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
        cwd=ROOT, check=True, capture_output=True, text=True,
    ).stdout
    return json.loads(out)


def shipped_packages():
    """Packages reachable from the workspace through normal (non-dev, non-build) edges."""
    found = {}
    for target in TARGETS:
        meta = metadata(target)
        pkgs = {p["id"]: p for p in meta["packages"]}
        nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
        members = set(meta["workspace_members"])
        todo, seen = list(members), set()
        while todo:
            pid = todo.pop()
            if pid in seen:
                continue
            seen.add(pid)
            for dep in nodes[pid]["deps"]:
                if any(k["kind"] is None for k in dep["dep_kinds"]):
                    todo.append(dep["pkg"])
        for pid in seen - members:
            p = pkgs[pid]
            found[(p["name"], p["version"])] = p
    return found


def read(path):
    with open(path, "rb") as f:
        return f.read().decode("utf-8", "replace").replace("\r\n", "\n").strip("\n")


def licence_files(pkg):
    root = os.path.dirname(pkg["manifest_path"])
    names = [n for n in sorted(os.listdir(root)) if LICENSE_FILE.match(n) and os.path.isfile(os.path.join(root, n))]
    return [(n, read(os.path.join(root, n))) for n in names]


MIT_TEXT = """MIT License

Copyright (c) {holder}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""

BSD3_TEXT = """BSD 3-Clause License

Copyright (c) {holder}

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its contributors
   may be used to endorse or promote products derived from this software
   without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE."""

BSL_TEXT = """Boost Software License - Version 1.0 - August 17th, 2003

Copyright (c) {holder}

Permission is hereby granted, free of charge, to any person or organization
obtaining a copy of the software and accompanying documentation covered by
this license (the "Software") to use, reproduce, display, distribute,
execute, and transmit the Software, and to prepare derivative works of the
Software, and to permit third-parties to whom the Software is furnished to
do so, all subject to the following:

The copyright notices in the Software and this entire statement, including
the above license grant, this restriction and the following disclaimer,
must be included in all copies of the Software, in whole or in part, and
all derivative works of the Software, unless such copies or derivative
works are solely in the form of machine-executable object code generated by
a source language processor.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE, TITLE AND NON-INFRINGEMENT. IN NO EVENT
SHALL THE COPYRIGHT HOLDERS OR ANYONE DISTRIBUTING THE SOFTWARE BE LIABLE
FOR ANY DAMAGES OR OTHER LIABILITY, WHETHER IN CONTRACT, TORT OR OTHERWISE,
ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE."""

TEMPLATES = {"MIT": MIT_TEXT, "BSD-3-Clause": BSD3_TEXT, "BSL-1.0": BSL_TEXT}
APACHE = re.compile(r"Apache License\s+Version 2\.0, January 2004")


def fallback_text(pkg, apache):
    """Crates whose published package has no licence file: the standard text for
    the licence they declare (MIT if offered), with the crate's authors as holder."""
    ids = [t for t in re.findall(r"[A-Za-z0-9.+-]+", pkg["license"] or "") if t not in ("OR", "AND", "WITH")]
    choice = "MIT" if "MIT" in ids else next((i for i in ids if i in TEMPLATES or i == "Apache-2.0"), None)
    if choice is None:
        sys.exit(f"no licence file and no standard text for {pkg['name']} ({pkg['license']})")
    authors = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in pkg["authors"]) or f"the {pkg['name']} authors"
    holder = f"{authors} ({pkg['repository'] or 'crates.io/crates/' + pkg['name']})"
    if choice == "Apache-2.0":
        return f"Copyright {holder}\n\n{apache}"
    return TEMPLATES[choice].format(holder=holder)


def rule(ch="="):
    return ch * 78


def main():
    pkgs = shipped_packages()
    groups = {}  # text -> list of (name, version, license)
    files = {key: licence_files(p) for key, p in sorted(pkgs.items())}
    apaches = [t for fl in files.values() for _, t in fl if APACHE.search(t) and len(t) < 12000]
    if not apaches:
        sys.exit("no Apache-2.0 text found among the crates")
    apache = max(set(apaches), key=apaches.count)
    for (name, version), p in sorted(pkgs.items()):
        texts = [t for _, t in files[(name, version)]] or [fallback_text(p, apache)]
        for text in texts:
            groups.setdefault(text, []).append((name, version, p["license"] or "see crate"))

    out = []
    out.append("Rustman third-party notices")
    out.append(rule())
    out.append(
        "Rustman itself is licensed under the MIT License (see LICENSE). It is built\n"
        "from the open-source Rust crates and fonts listed below, each under its own\n"
        "licence. Where a crate is offered under several licences (for example\n"
        "\"MIT OR Apache-2.0\"), the texts shipped with that crate are included; for\n"
        "crates that ship none, the standard text of one offered licence (MIT if\n"
        "offered) is given with the crate's authors as copyright holder.\n"
        "Crates under MPL-2.0 are used unmodified; their source is available from\n"
        "https://crates.io under the name and version given.\n"
        "\n"
        "Generated by scripts/gen-notices.py from Cargo.lock. Do not edit by hand."
    )

    out += ["", rule(), "1. Fonts embedded in the app", rule(), ""]
    egui = next((p for (n, _), p in pkgs.items() if n == "epaint_default_fonts"), None)
    entries = []
    if egui:
        fdir = os.path.join(os.path.dirname(egui["manifest_path"]), "fonts")
        entries += [(d, os.path.join(fdir, f)) for d, f in EGUI_FONTS]
    entries += [(d, os.path.join(ROOT, f)) for d, f in APP_FONTS]
    for desc, path in entries:
        out += [rule("-"), desc, rule("-"), "", read(path), ""]

    out += [rule(), f"2. Rust crates ({len(pkgs)} packages)", rule(), ""]
    out.append("Packages:")
    for (name, version), p in sorted(pkgs.items()):
        out.append(f"  {name} {version}  [{p['license'] or 'see crate'}]")
    out.append("")
    ordered = sorted(groups.items(), key=lambda kv: (sorted((n, v) for n, v, _ in kv[1])[0], kv[0]))
    for text, users in ordered:
        names = sorted({(n, v) for n, v, _ in users})
        out += [rule("-"), "Licence text used by: " + ", ".join(f"{n} {v}" for n, v in names), rule("-"), "", text, ""]

    data = "\n".join(out).rstrip("\n") + "\n"
    if "--check" in sys.argv:
        cur = open(OUT, encoding="utf-8").read() if os.path.exists(OUT) else ""
        if cur != data:
            sys.exit("THIRD_PARTY_NOTICES.txt is out of date: run scripts/gen-notices.py")
        print("THIRD_PARTY_NOTICES.txt is up to date")
        return
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(data)
    print(f"wrote {OUT}: {len(pkgs)} packages, {len(groups)} distinct licence texts, {len(data)} bytes")


if __name__ == "__main__":
    main()

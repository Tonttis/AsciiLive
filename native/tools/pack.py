"""Stellt die Testversion zusammen: dist/AsciiLive-Rust mit Programm, ANGLE, Wallpapern, Galerie und Lizenzen, dazu ein ZIP."""
import json, pathlib, shutil, subprocess, sys
here = pathlib.Path(__file__).resolve().parent.parent; root = here.parent; out = root / "dist" / "AsciiLive-Rust"
shutil.rmtree(out, ignore_errors=True); out.mkdir(parents=True)
shutil.copy(here / "target/release/AsciiLive.exe", out)
subprocess.check_call([sys.executable, str(here / "tools/angle.py"), str(out)])
for d in ("wallpapers", "ui"): shutil.copytree(root / d, out / d)
shutil.copy(root / "LICENSE", out)
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"], cwd=here, encoding="utf-8"))
text = ["ascii live uses the following third-party software.\n", "ANGLE (av_libglesv2.dll, built by the Avalonia project): Copyright 2018 The ANGLE Project Authors, BSD-3-Clause, https://chromium.googlesource.com/angle/angle\nV8: Copyright 2006-2011 the V8 project authors, BSD-3-Clause, https://v8.dev\nICU: Unicode License, https://icu.unicode.org\nMicrosoft WebView2 loader: BSD-3-Clause\n"]
for p in sorted(meta["packages"], key=lambda p: p["name"]):
    if p["name"] == "asciilive": continue
    text.append(f"\n{'=' * 70}\n{p['name']} {p['version']} | {p['license']} | {p['repository']}\n")
    for f in sorted(pathlib.Path(p["manifest_path"]).parent.glob("LICENSE*")) + sorted(pathlib.Path(p["manifest_path"]).parent.glob("COPYING*")):
        if f.is_file() and f.stat().st_size < 60000: text.append(f.read_text("utf-8", "replace"))
(out / "THIRD-PARTY.txt").write_text("\n".join(text), "utf-8")
print(shutil.make_archive(str(root / "dist" / "AsciiLive-Rust-win-x64"), "zip", out))

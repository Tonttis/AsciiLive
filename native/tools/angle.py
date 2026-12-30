"""Holt ANGLE (av_libglesv2.dll, OpenGL ES auf Direct3D 11) vom Avalonia-Projekt und prüft die Prüfsumme. Aufruf: angle.py <Zielordner>"""
import hashlib, io, pathlib, sys, urllib.request, zipfile
VERSION, SHA = "2.1.27548.20260419", "76d67901097e9173d155efc4c2b7d2c8e3122f2c2e0415028eb0c88478a386f9"
out = pathlib.Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
data = urllib.request.urlopen(f"https://api.nuget.org/v3-flatcontainer/avalonia.angle.windows.natives/{VERSION}/avalonia.angle.windows.natives.{VERSION}.nupkg").read()
if hashlib.sha256(data).hexdigest() != SHA: sys.exit("ANGLE: Prüfsumme stimmt nicht")
with zipfile.ZipFile(io.BytesIO(data)) as z: (out / "av_libglesv2.dll").write_bytes(z.read("runtimes/win-x64/native/av_libglesv2.dll"))
print("ANGLE", VERSION)

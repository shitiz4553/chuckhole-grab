"""Writes THIRD-PARTY.txt: the licences of everything that's inside the program."""
import json, pathlib, subprocess
m = json.loads(subprocess.run(["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"], capture_output=True, encoding="utf8", check=True).stdout)
tree = subprocess.run(["cargo", "tree", "--locked", "-e", "normal", "--prefix", "none", "--target", "x86_64-pc-windows-msvc", "-f", "{p}"], capture_output=True, encoding="utf8", check=True).stdout
used = {tuple(l.split()[:2]) for l in tree.splitlines() if l.strip()}
out, seen = ["Chuckhole Grab has these in it. Thank you to everybody who made them.\n\nLilita One, the letters: Copyright (c) 2011 Juan Montoreano, SIL Open Font License 1.1, https://openfontlicense.org\n"], {}
for p in sorted(m["packages"], key=lambda p: p["name"]):
    if (p["name"], "v" + p["version"]) not in used or p["source"] is None: continue
    d = pathlib.Path(p["manifest_path"]).parent
    texts = sorted(f for f in d.iterdir() if f.is_file() and f.name.lower().startswith(("license", "licence", "copying", "notice")))
    texts = [f for f in texts if "apache" not in f.name.lower()] or texts
    out.append(f"\n{'=' * 70}\n{p['name']} {p['version']}: {p['license']}\n")
    for f in texts:
        t = f.read_text(encoding="utf8", errors="replace").strip()
        if t in seen: out.append(f"The same text as for {seen[t]}.\n")
        else: seen[t] = p["name"]; out.append(t + "\n")
pathlib.Path("THIRD-PARTY.txt").write_text("\n".join(out), encoding="utf8")
print(len(used) - 1, "parts")

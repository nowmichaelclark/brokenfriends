#!/usr/bin/env python3
"""Stores new fingerprints of the plain zones in fingerprint.rs.

Run it only after a change that moves a plain zone on purpose, and say so in
the commit message: tools/store-fingerprints.py
"""
import pathlib
import re
import subprocess

RUST = pathlib.Path(__file__).resolve().parent.parent / "rust"
FILE = RUST / "worldgen/src/fingerprint.rs"
PARTS = "heights riverbed lakebed water falls caves obstacles scatter".split()

text = FILE.read_text()
start = text.index("    const EXPECTED: ")
end = text.index("    ];\n", start)
block = text[start:end]
changed = []
for m in re.finditer(r"            (\d+),\n            \[\n(.*?)            \],", block, re.S):
    seed = m[1]
    run = ["cargo", "run", "-q", "--release", "-p", "bf-worldgen", "--example", "preview"]
    run += ["--", "--fingerprint", "--seed", seed]
    out = subprocess.run(run, cwd=RUST, check=True, capture_output=True, text=True).stdout
    new = dict(re.findall(r"^  (\w+)\s+([0-9a-f]{16})", out, re.M))
    rows = [f"0x{'_'.join(re.findall('....', new[p]))}" for p in PARTS]
    old = re.findall(r"0x[0-9a-f_]+", m[2])
    changed += [f"seed {seed}: {p}" for p, a, b in zip(PARTS, old, rows) if a != b]
    body = "".join(f"                {r},\n" for r in rows)
    block = block.replace(m[2], body)
FILE.write_text(text[:start] + block + text[end:])
print("\n".join(changed) or "nothing changed")

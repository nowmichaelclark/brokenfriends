#!/usr/bin/env python3
"""List the places where Markdown prose breaks the plain style.

The style is about 80% Simplified Technical English (see SKILL.md). The
scanner reads only prose. It skips the frontmatter, code blocks, tables,
headings and HTML comments. It reports:

- long: a sentence over 25 words (over 20 words in a numbered step),
- wordy: a word or a phrase that has a simpler form ("utilize"),
- semicolon: one sentence joined to another with ";",
- passive: "is done", "was made" (only with --passive; a guide, not a rule).

Run it:

  scan.py FILE.md ...              one line for each problem, then a summary
  scan.py --summary FILE.md ...    only the summary, one line for each file
  scan.py --limit 30 FILE.md ...   change the limit for a sentence
  scan.py --strict FILE.md ...     exit 1 if there is any problem

It needs no packages. It is a guide: a flag is not always a fault. If a
rule makes the text unclear, keep the text.
"""
import argparse
import re
import sys
from pathlib import Path

LIMIT = 25
STEP_LIMIT = 20

# (pattern, the simpler form). Whole words only, any case.
WORDY = [
    (r"utili[sz]e[sd]?|utili[sz]ing|utili[sz]ation", "use"),
    (r"initiate[sd]?|initiating", "start"),
    (r"commence[sd]?|commencing", "start"),
    (r"terminate[sd]?|terminating", "stop"),
    (r"carry out|carries out|carried out|carrying out", "do"),
    (r"set up|sets up|setting up", "make, install"),
    (r"leverag(?:e|es|ed|ing)", "use"),
    (r"facilitat(?:e|es|ed|ing)", "help, allow"),
    (r"in order to", "to"),
    (r"prior to", "before"),
    (r"subsequent(?:ly)?", "next, then"),
    (r"approximately", "about"),
    (r"sufficient(?:ly)?", "enough"),
    (r"additional(?:ly)?", "more, also"),
    (r"obtain(?:s|ed|ing)?", "get"),
    (r"perform(?:s|ed|ing)?", "do, run"),
    (r"require[sd]?|requiring", "need"),
    (r"ensure[sd]?|ensuring", "make sure (or say what to check)"),
    (r"in addition", "also"),
    (r"a number of", "some, or the number"),
    (r"due to the fact that", "because"),
    (r"regarding|with regard to", "about"),
    (r"via", "with, through"),
    (r"e\.g\.|i\.e\.|etc\.", "write it out: for example, that is"),
]
WORDY_RE = [(re.compile(rf"(?<![\w-])(?:{p})(?![\w-])", re.I), s) for p, s in WORDY]
PASSIVE = re.compile(r"\b(?:is|are|was|were|be|been|being)\s+\w+ed\b", re.I)
NUMBERED = re.compile(r"^\s*\d+[.)]\s+")
ITEM = re.compile(r"^\s*(?:[-*+]|\d+[.)])\s+")


def blocks(path):
    """Yield (first line number, is numbered step, text) for each prose block."""
    lines = Path(path).read_text(encoding="utf-8").splitlines()
    i = 0
    if lines and lines[0].strip() == "---":  # frontmatter
        i = 1
        while i < len(lines) and lines[i].strip() != "---":
            i += 1
        i += 1
    fence = False
    cur, start, step = [], 0, False

    def flush():
        nonlocal cur
        if cur:
            yield start, step, " ".join(cur)
        cur = []

    in_comment = False
    for n in range(i, len(lines)):
        raw = lines[n]
        s = raw.strip()
        if s.startswith("```") or s.startswith("~~~"):
            yield from flush()
            fence = not fence
            continue
        if fence:
            continue
        if in_comment or s.startswith("<!--"):
            in_comment = "-->" not in s
            continue
        if not s or s.startswith(("|", "#", "---", "===")):
            yield from flush()
            continue
        if ITEM.match(raw):
            yield from flush()
            start, step = n + 1, bool(NUMBERED.match(raw))
            cur = [ITEM.sub("", raw, count=1).strip()]
        else:
            if not cur:
                start, step = n + 1, False
            cur.append(s)
    yield from flush()


def clean(text):
    text = re.sub(r"`[^`]*`", "X", text)  # inline code
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", text)  # links
    text = re.sub(r"\*\*|__|\*|_(?=\w)", "", text)  # emphasis
    return text


def sentences(text):
    parts = re.split(r"(?<=[.!?])\s+(?=[A-Z\"(*])", text)
    return [p.strip() for p in parts if len(p.split()) > 1]


def scan(path, limit, passive):
    found, total, words = [], 0, 0
    for line, step, raw in blocks(path):
        for s in sentences(clean(raw)):
            n = len(s.split())
            total += 1
            words += n
            cap = min(limit, STEP_LIMIT) if step else limit
            short = s if len(s) <= 90 else s[:87] + "..."
            if n > cap:
                found.append((line, "long", f"{n} words (limit {cap}): {short}"))
            unquoted = re.sub(r'"[^"]*"|“[^”]*”', " ", s)  # a quoted word is an example
            for rx, simple in WORDY_RE:
                for m in rx.finditer(unquoted):
                    found.append((line, "wordy", f'"{m.group(0)}" -> {simple}'))
            if ";" in s:
                found.append((line, "semicolon", short))
            if passive:
                for m in PASSIVE.finditer(s):
                    found.append((line, "passive", f'"{m.group(0)}"'))
    return found, total, words


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("files", nargs="+")
    ap.add_argument("--limit", type=int, default=LIMIT)
    ap.add_argument("--summary", action="store_true")
    ap.add_argument("--passive", action="store_true")
    ap.add_argument("--strict", action="store_true")
    args = ap.parse_args()
    bad = 0
    print(f"{'file':52} {'sent':>5} {'avg':>5} {'long':>5} {'wordy':>6} {'semi':>5}")
    for path in args.files:
        found, total, words = scan(path, args.limit, args.passive)
        if not args.summary:
            for line, kind, msg in found:
                print(f"{path}:{line}  [{kind}] {msg}")
        count = lambda k: sum(1 for f in found if f[1] == k)
        avg = words / total if total else 0
        print(f"{path:52} {total:5} {avg:5.1f} {count('long'):5} "
              f"{count('wordy'):6} {count('semicolon'):5}")
        bad += len(found)
    if args.strict and bad:
        sys.exit(1)


if __name__ == "__main__":
    main()

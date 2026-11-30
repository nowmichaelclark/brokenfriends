#!/usr/bin/env python3
"""Check the size of each doc and the skills in .claude/skills/.

tools/check.sh runs it, after the plan check. It needs no packages. It
exits with an error and one line for each problem.

The docs stay small. A session reads them before it works, and a large
doc costs Mikey's usage. Each doc has a size limit. Over a limit, the fix
is to take what is finished out of the doc (to the wiki, to the archive
or to a commit message). Do not raise the limit. This idea is the same as
tools/check-docs.mjs in Ballad Falls.

  tools/check-docs.py          check the limits
  tools/check-docs.py --list   print the size of every checked doc too

A KB is 1024 bytes. The skill check looks at each .claude/skills/<name>/
SKILL.md: the frontmatter has a name (the same as the folder) and a
description, a session skill has a model, an effort and
disable-model-invocation, and each repo path that the skill names in
backticks exists. The same path check runs on CLAUDE.md for the paths in
.claude/ and plan/sessions/.
"""
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
KB = 1024

# File -> limit in KB.
LIMITS = {
    "CLAUDE.md": 5,
    "plan/QUEUE.md": 9,  # and 90 lines (tools/check-plan.py)
    "plan/rows.md": 36,
    "plan/decisions.md": 10,
    "plan/HANDOFF.md": 7,
    "plan/inbox.md": 15,
    "plan/play-notes.md": 10,
    "plan/tech.md": 14,
    "plan/diagnostics.md": 11,
    "plan/demo-2.md": 17,
    "plan/recipe.md": 29,
    "plan/looks.md": 6,  # the look review reads it for each tour (S-216)
    "plan/local-setup.md": 4,
    "tools/README.md": 6,
    # Every build worker reads the index in full. Keep it short: one line for
    # each part, and the play, build and test steps (Mikey, 2026-11-29).
    "game/README.md": 16,
    "game/assumed.md": 24,
}
DEFAULT_PLAN = 20  # any other plan/*.md
DEFAULT_RESEARCH = 12  # plan/research/*.md
SYSTEM = 16  # each game/systems/*.md; split a part that grows past it
SKILL_MD = 6  # each SKILL.md
SKILL_MD_OWN = {"cycle": 8}  # a SKILL.md that has a reason to be larger
SKILL_OTHER = 8  # each other file in a skill folder (not scripts)

SESSION_SKILLS = {"build", "fix", "tune", "hygiene", "research", "birdseye", "speed"}
PATH = re.compile(r"`((?:\.claude|plan|tools|game|rust)/[^`\s]*|CLAUDE\.md)`")

problems = []
rows = []


def check_size(path, limit_kb):
    size = path.stat().st_size
    rel = path.relative_to(ROOT)
    rows.append((str(rel), size, limit_kb))
    if size > limit_kb * KB:
        over = (size - limit_kb * KB) / KB
        problems.append(
            f"{rel} is {size / KB:.1f} KB (limit {limit_kb} KB, over by {over:.1f} KB)"
        )


def frontmatter(path):
    """The simple key: value lines of the frontmatter, or None."""
    lines = path.read_text(encoding="utf-8").splitlines()
    if not lines or lines[0].strip() != "---":
        return None
    meta = {}
    for line in lines[1:]:
        if line.strip() == "---":
            return meta
        m = re.match(r"([A-Za-z][\w-]*):\s*(.*)$", line)
        if m:
            meta[m.group(1)] = m.group(2).strip()
    return None


def ignored(p):
    """True if git ignores the path: a folder that a tool makes."""
    # A folder that is not there yet matches a "dir/" rule only with its "/".
    for q in (p, p.rstrip("/") + "/"):
        if subprocess.run(["git", "check-ignore", "-q", q], cwd=ROOT).returncode == 0:
            return True
    return False


def check_untracked_skills():
    """Every file of a skill must be in git, or a clone has no such skill."""
    r = subprocess.run(
        ["git", "ls-files", "--others", "--ignored", "--exclude-standard", ".claude/skills"],
        cwd=ROOT, capture_output=True, text=True,
    )
    for f in r.stdout.split():
        if "__pycache__" not in f:
            problems.append(f"{f} is ignored by git, so a clone does not have it (.gitignore)")


def check_paths(path, only_new=False):
    text = path.read_text(encoding="utf-8")
    for m in PATH.finditer(text):
        p = m.group(1).rstrip(".,:;")
        if re.search(r"[<*{]|NNN|\.\.\.|S-\d", p):
            continue  # a pattern or a row number, not a file
        if only_new and not p.startswith((".claude/", "plan/sessions/")):
            continue
        if not p.startswith(".claude/") and ignored(p):
            continue  # made by a tool (tools/.cache/, rust/target/), not in a clone
        if not (ROOT / p).exists():
            problems.append(f"{path.relative_to(ROOT)} names `{p}`, which does not exist")


# 1. Sizes of the docs.
for name, limit in LIMITS.items():
    path = ROOT / name
    if not path.exists():
        problems.append(f"{name} is missing")
    else:
        check_size(path, limit)
for path in sorted((ROOT / "game" / "systems").glob("*.md")):
    check_size(path, SYSTEM)
for path in sorted((ROOT / "plan").glob("*.md")):
    rel = str(path.relative_to(ROOT))
    if rel not in LIMITS and path.name != "MIKEY.md":
        check_size(path, DEFAULT_PLAN)
for path in sorted((ROOT / "plan" / "research").glob("*.md")):
    check_size(path, DEFAULT_RESEARCH)

# 2. The skills.
skills = ROOT / ".claude" / "skills"
for folder in sorted(p for p in skills.iterdir() if p.is_dir()):
    skill = folder / "SKILL.md"
    if not skill.exists():
        problems.append(f"{folder.relative_to(ROOT)} has no SKILL.md")
        continue
    check_size(skill, SKILL_MD_OWN.get(folder.name, SKILL_MD))
    for other in sorted(folder.rglob("*.md")):
        if other != skill:
            check_size(other, SKILL_OTHER)
    rel = skill.relative_to(ROOT)
    meta = frontmatter(skill)
    if meta is None:
        problems.append(f"{rel} has no frontmatter")
        continue
    if meta.get("name") != folder.name:
        problems.append(f"{rel}: name is '{meta.get('name')}', not '{folder.name}'")
    desc = meta.get("description", "")
    if not desc:
        problems.append(f"{rel} has no description")
    elif len(desc) > 400:
        problems.append(f"{rel}: the description has {len(desc)} characters (limit 400)")
    if folder.name in SESSION_SKILLS:
        if meta.get("disable-model-invocation") != "true":
            problems.append(f"{rel}: a session skill needs disable-model-invocation: true")
        for key in ("model", "effort"):
            if not meta.get(key):
                problems.append(f"{rel}: a session skill needs {key}")
    elif "disable-model-invocation" in meta:
        problems.append(f"{rel}: only the session skills disable model invocation")
    for md in sorted(folder.rglob("*.md")):
        check_paths(md)
check_paths(ROOT / "CLAUDE.md", only_new=True)
check_untracked_skills()
for name in ("plan/QUEUE.md", "plan/local-setup.md", "tools/README.md", "plan/rows.md"):
    check_paths(ROOT / name, only_new=True)

if "--list" in sys.argv:
    for name, size, limit in sorted(rows):
        print(f"{name:52} {size / KB:6.1f} KB  (limit {limit} KB)")
for p in problems:
    print(f"docs: {p}")
if problems:
    if any("limit" in p for p in problems):
        print("A doc is over its limit: take the finished parts out. Do not raise the limit.")
    sys.exit(1)
print(f"Doc check passed: {len(rows)} docs and {len(list(skills.iterdir()))} skills.")

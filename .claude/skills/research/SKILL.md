---
name: research
description: Use when Mikey starts a Research session. Researches a question before a new spec and writes what we know as articles in the Workshop Wiki. With lab, tests one idea with a prototype and a measurement. With scout, looks for new techniques, math and tools that could beat what the game does now. Changes no game code, so it can run in the cloud.
argument-hint: "[a question, scout [area], or lab [idea]]"
disable-model-invocation: true
model: claude-sonnet-5-5
effort: medium
---

# Research: the wiki and the next spec

Read `.claude/skills/cycle/SKILL.md` first (the rules of every session). The
Research session writes what we know in the Workshop Wiki (R26) and researches
before a new spec. It does the rows of the "Research" table in `QUEUE.md`.
It changes no game code.

## Scout mode

If Mikey starts the session with `scout` (`/research scout`, or
`/research scout <area>`), follow `.claude/skills/research/scout.md`
instead of the steps below. Read "Find what is new" first.

## Lab mode

If Mikey starts the session with `lab` (`/research lab`, with or without an
idea), follow `.claude/skills/research/lab.md` instead of the steps below.
A row or item whose name starts with "Lab:" or "Scout:" uses that mode.

## Steps

1. If the hub (the wiki's repo) is not at `~/dev/hub` (for example, in the cloud), clone
   it: `gh repo clone nowmichaelclark/hub ~/dev/hub`. Read the hub's
   `CLAUDE.md`. Then read `~/dev/hub/.claude/skills/write-article/SKILL.md`,
   and use it for step 3.
2. For a research row, use subagents to read external sources. Each one
   sends back a short summary: the method, the cost, the licence.
3. Write the article in `~/dev/hub/wiki/Broken Friends/`. Never invent a source.
   Link to background articles. Do not repeat them.
4. In this repo, keep only the result that a spec needs, with a link to the
   article.
5. Follow the wiki's `finish` skill
   (`~/dev/hub/.claude/skills/finish/SKILL.md`). Then commit and push this
   repo.

## Find what is new

Your training data stops months before today. Never trust memory for what
is current. Look at the sources themselves. Search results can be days
behind, so go to the place where news first appears:

- **Releases and changes.** Use `gh` for the projects that we use: Godot
  (`godotengine/godot`), godot-rust (`godot-rust/gdext`), Terrain3D
  (`TokisanGames/Terrain3D`) and the crates in `rust/Cargo.toml`. Godot's
  betas and release candidates are in `godotengine/godot-builds`. Read the
  newest releases, the merged pull requests and the open proposals:
  `gh release list -R <repo>`, `gh pr list -R <repo> --state merged`.
- **If `gh` fails** (a cloud session often has no access to other
  repos), use the public REST API with `curl`. It allows about 60 calls an
  hour, so keep them few:
  `https://api.github.com/repos/<owner>/<repo>/releases?per_page=5`, and
  `.../pulls?state=closed&sort=updated&direction=desc&per_page=30` (keep
  the ones with a recent `merged_at`). `git ls-remote --tags <url>` also
  works. Crates: `curl -A research https://crates.io/api/v1/crates/<name>`.
  Papers: `https://export.arxiv.org/api/query?search_query=cat:<cat>&sortBy=submittedDate&sortOrder=descending`.
- **The makers' own posts.** Read the Godot blog and the release notes.
  For a method, read the newest papers (arXiv, conference pages) and the
  talks and posts of the people who make it.
- **Recent code.** Search GitHub for new repos and commits that solve the
  same problem (`gh search repos <words> --sort updated`).
- **Fresh search.** Use extended web search with the year and the month
  in the query, and look at the date of each result.

Write the date of each new fact. A fact from a preprint, a pull request
or a blog post is new, not settled. Mark it `[unverified]` until a test in
this repo shows it. A new method goes to the spec only with a row that
tests it. Background articles in the wiki use settled sources only
(`write-article`). Put new findings in the project article, with dates.

## Rules

- The wiki has its own writing rules. The plain style of this repo
  (`/plain-style`) is for this repo only.
- Mark a statement about an engine, a crate or speed that nobody measured
  with `[unverified]`. `/verify` checks such marks later.
- Research serves a row or the direction of `plan/vision.md`. A new idea
  goes in `plan/inbox.md`, one line.
- If research shows that a spec is wrong, do not change the spec. Add a row
  to the Bird's-eye table.

## End

Follow "End" in `/cycle`. Name the articles that are new in
the commit message.

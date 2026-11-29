---
name: research
description: Use when Mikey starts a Research session. Researches before a new spec and writes what we know as articles in the Workshop Wiki. Changes no game code, so it can run in the cloud.
disable-model-invocation: true
model: claude-sonnet-5-5
effort: medium
---

# Research: the wiki and the next spec

Read `.claude/skills/cycle/SKILL.md` first (the rules of every lead). The
Research lead writes what we know in the Workshop Wiki (R26) and researches
before a new spec. It does the rows of the "Research" table in `STATE.md`.
It changes no game code.

## Steps

1. Read the wiki's `CLAUDE.md` (`~/dev/wiki/CLAUDE.md`). It has the writing
   rules and the check. A `write-article` skill will come there. When it
   exists, use it for step 3.
2. For a research row, use subagents to read external sources. Each one
   sends back a short summary: the method, the cost, the licence.
3. Write the article in `~/dev/wiki/Broken Friends/`. Never invent a source.
   Link to background articles. Do not repeat them.
4. In this repo, keep only the result that a spec needs, with a link to the
   article.
5. Run the wiki's check (its `CLAUDE.md` names it). Then commit and push the
   wiki. Then commit and push this repo.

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
`plan/HANDOFF.md`.

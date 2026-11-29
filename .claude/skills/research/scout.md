# Scout mode: look for better ways

Mikey starts it with `/research scout`, or `/research scout <area>` (for
example `/research scout water`). A normal research session answers one
question. A scout session has no question. It looks for new techniques,
math, tools and engine features that could solve the project's hardest
problems better than we do now. It changes no game code.

## Steps

1. **Find the hard problems.** Read `plan/vision.md`, the phase in
   `plan/STATE.md`, the speed numbers in `plan/play-notes.md`, the open Fix
   and Speed rows, and the Weak spots of the last 20 commits (`git log -20`).
   Pick three to five problems where a better method would matter most:
   frame time on the Intel GPU, the look, the feel of the bear, world
   generation, or our tools. With an area, pick the problems in that area.
2. **Read how we do it now.** For each problem, read its file in
   `game/systems/` and the code that it names. A candidate must beat this.
3. **Scout widely, in parallel.** Send one subagent for each problem. Tell
   each one to look in:
   - papers of the last two years: arXiv `cs.GR`, SIGGRAPH, HPG, I3D,
     Eurographics, and the talks of GDC and of game studios;
   - other engines and games that solved the same problem, and their
     write-ups;
   - open-source code: Godot modules, GDExtension projects, Rust crates
     (`gh search repos <words> --sort updated`, crates.io);
   - math from other fields that fits the problem (noise, distance fields,
     filters, solvers, sampling);
   - new features in Godot, godot-rust, Terrain3D and Rust that we do not
     use yet.
   Each subagent sends back candidates with the source URL and its date.
4. **Judge each candidate.** Write what it is, which problem it solves, and
   why it could beat what we do. Give its cost (frame time, memory, build
   time, our work), its licence, and its risk. Name one cheap test in this
   repo that would prove it, for example a benchmark scene or a preview
   image. Drop what the plan already tried or decided against
   (`plan/decisions.md`, `plan/inbox.md`, the wiki).
5. **Rank and keep five at most.** Rank by the gain for the cost. A
   surprise idea from outside the field is welcome if its test is cheap.
6. **Write the shortlist.** Add one line for each candidate to
   `plan/inbox.md`: `- Scout YYYY-MM-DD: <technique, or own idea> for <problem>
   (<source URL>, <date>). Test: <cheap test>. [unverified]`. If a
   technique needs explaining, write a wiki article with
   `~/dev/wiki/.claude/skills/write-article/SKILL.md`.
7. Follow "End" in `/cycle`. In the summary, give the ranked table: the
   problem, the candidate, the gain, the cost and the test.

## Rules

- Your training data is months old. A candidate from the field needs a
  source that you read in this session, with its date. Never present one
  from memory as current.
- Your own ideas are welcome: a new combination of methods, a trick that
  fits our sizes and limits, a piece of math that you work out. Mark such a
  candidate "own idea". Say the reasoning behind it, and name what you read
  that is close to it. An own idea always goes to lab mode first.
- A candidate is a proposal. It goes into the plan only when `/birdseye`
  makes a row for its test.
- Prefer a candidate that fits the budget of R15: a PS1-level detail
  budget at 1080p on integrated graphics.

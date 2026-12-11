---
name: plain-style
description: Use when you write or edit docs, explanations, session summaries, commit messages or doc comments. Gives the rules of about 80% Simplified Technical English and a scanner that lists long sentences, wordy words and semicolons in .md files.
---

# Writing style: about 80% Simplified Technical English

Write docs, explanations, session summaries and doc comments about 80% of
the way to ASD-STE100 (Simplified Technical English). The full
specification is very strict. Use its main rules. If a rule makes the text
unclear or unnatural, do not use that rule.

- Keep sentences short. Steps: 20 words at most. Descriptions: 25 words at
  most.
- Write one instruction in each sentence. Start an instruction with a verb:
  "Run the tests," not "The tests should be run."
- Use the active voice and the present tense when possible.
- Use simple, common words. Give each word one meaning only. Write "use,"
  not "utilize." Write "start," not "initiate."
- Use technical names (clipmap, SDF, MultiMesh) as they are. Explain a
  technical name the first time a doc uses it.
- Keep "the," "a" and "this." Do not write in note-style fragments.
- If a simple verb is possible, do not use a phrasal verb. Write "make,"
  not "set up." Write "do," not "carry out."
- Write about one topic in each paragraph. Use 6 sentences at most.
- Use a numbered list for steps that have an order. Use a bullet list for
  other lists.
- Put a warning or a condition before its instruction: "If the build fails,
  read the log."
- Do not join two sentences with a semicolon. Write two sentences.
- Use American English (Mikey, 2026-12-11). Do not rename identifiers or
  data fields for spelling: code and saved files depend on them.

This style is for prose only. It is not for code or for Mikey's own files.
It is not for the wiki, which has its own rules. When you edit an old doc,
write the parts that you change in this style.

## The scanner

`scan.py` reads Markdown files. It skips the frontmatter, code, tables and
headings. It lists each sentence over 25 words (over 20 in a numbered
step), each wordy word with its simpler form, and each semicolon.

```bash
python3 .claude/skills/plain-style/scan.py FILE.md ...
python3 .claude/skills/plain-style/scan.py --summary plan/*.md
```

Options: `--limit N` changes the sentence limit, `--passive` also lists
passive verbs, `--strict` exits with 1 if it finds a problem. The scanner is
a guide. A flag is not always a fault. It cannot see if a sentence is
unclear. Run it on each doc that you write or change a lot, and fix the
flags in the parts that you wrote.

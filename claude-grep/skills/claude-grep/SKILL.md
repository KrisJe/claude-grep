---
name: claude-grep
description: Keyword-search past Claude Code chat sessions (raw JSONL transcripts) and pull the matches back into context. Use when the user asks "did we discuss X before", "what did we decide about Y", "how did we solve Z", "recall an earlier session", "find where we talked about ...", or invokes /claude-grep. This is raw-transcript recall — the unfiltered history that was never written to MEMORY.md.
---

# claude-grep — cross-session recall

Claude Code's harness does **not** search old sessions. `/resume` replays one
session; nothing greps across all of them. This skill fills that gap: the
`claude-grep` CLI keyword-searches the raw JSONL transcripts under
`~/.claude/projects/<slug>/`, ranks and dedups the hits, scrubs secret-shaped
strings, and writes a compact digest for you to read back into context.

## Prerequisite

The `claude-grep` binary must be on `PATH`. If `claude-grep --help` fails, build it:

```bash
git clone https://github.com/KrisJe/claude-grep && cd claude-grep
cargo install --path .
```

[`ripgrep`](https://github.com/BurntSushi/ripgrep) (`rg`) is an optional pre-filter
— used if present, cleanly skipped if not.

## When to use

- The user references something from a **previous** conversation you don't have in
  the current context ("we already figured this out", "like last time", "the fix we
  did for the runner").
- The user asks to recall a past decision, bug, or approach.
- Explicit `/claude-grep <keywords>`.

Do **not** use for facts already in `MEMORY.md`/`CLAUDE.md` (they're loaded already),
or to dig credentials out of logs — the tool redacts secret-shaped strings on
purpose; get real secrets from `.env`/the secret manager, not transcripts.

## How to run

1. Pick keywords from the user's question — distinct, content-bearing terms
   (broker names, symbols, function names, error strings), not stopwords. More terms
   = broader OR-match; results rank by how many terms hit.
2. Run the CLI:

   ```bash
   claude-grep <keyword> <keyword> ...
   ```

   Flags: `--all` searches every project's sessions (default = current project only);
   `--limit N` caps results (default 40). Output dir is overridable with the
   `CLAUDE_GREP_DIR` env var.

3. The tool **overwrites** its `remember.md` and prints a one-line receipt ending in
   the absolute path it wrote (default `~/.claude/claude-grep/remember.md`). **Read
   that exact path** to bring the matches into context, then answer from them.

## Rules

- **Always re-run the CLI before reading `remember.md`.** It's query-scoped scratch,
  overwritten each run — a stale file is last question's answer.
- **Cite what you found** — quote the matched snippet and its date/session so the
  user can trust the recall, and say plainly when there were **no matches** rather
  than guessing.
- Keywords are literal substrings (case-insensitive). If recall misses, retry with
  synonyms or fewer/broader terms.
- Don't paste `remember.md`'s raw secret-adjacent contents anywhere shared.

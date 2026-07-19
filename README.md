# claude-grep

A **Claude Code plugin marketplace** providing the **claude-grep** skill —
keyword recall across your past Claude Code chat sessions.

## What is this?

Claude Code's harness does not search old sessions — `/resume` replays one, but
nothing greps across all of them. `claude-grep` fills that gap. It scans the raw
JSONL transcripts under `~/.claude/projects/<slug>/`, keeps only human + assistant
prose (skips thinking / tool calls / tool output), OR-matches your keywords, ranks
by how many distinct terms hit, dedups, **scrubs secret-shaped strings**, and writes
a compact digest to `~/.claude/claude-grep/remember.md` for the model to read back.

The repo ships two things:

- a small **Rust CLI** (`claude-grep`) that does the search, and
- a **Claude Code plugin** (`./claude-grep`) whose skill teaches Claude when and how
  to run it.

## Prerequisite: install the CLI

The plugin drives the `claude-grep` binary, which must be on your `PATH`:

```bash
git clone https://github.com/KrisJe/claude-grep
cd claude-grep
cargo install --path .        # installs `claude-grep` to ~/.cargo/bin
claude-grep --help
```

[`ripgrep`](https://github.com/BurntSushi/ripgrep) (`rg`) is an optional pre-filter —
used if present (skips files with zero hits before parsing), cleanly skipped if not.

## Install the plugin

```
/plugin marketplace add KrisJe/claude-grep
/plugin install claude-grep@claude-grep-marketplace
```

Or point Claude Code at a local clone's `.claude-plugin/marketplace.json`.

## Usage

Invoke the skill with `/claude-grep <keywords>`, or just ask ("did we discuss X
before?", "what did we decide about Y?"). Under the hood it runs:

```bash
claude-grep <keywords...>            # search the current project's sessions
claude-grep --all <keywords...>      # search every project's sessions
claude-grep --limit N <keywords...>  # cap results (default 40)
```

The tool overwrites `~/.claude/claude-grep/remember.md` (override with
`CLAUDE_GREP_DIR`) with the ranked matches — each dated, session- and branch-tagged —
and prints a one-line receipt ending in the absolute path it wrote.

## Layout

```
claude-grep/
  Cargo.toml  src/main.rs          # the Rust CLI
  .claude-plugin/marketplace.json  # marketplace manifest
  claude-grep/                     # the plugin
    .claude-plugin/plugin.json
    skills/claude-grep/SKILL.md
```

## Notes

- `remember.md` is **query-scoped scratch** — overwritten every run. Re-run before
  reading; a stale file is the previous question's answer.
- Secrets are redacted on a best-effort basis (Stripe/GitHub/Slack keys, JWTs, long
  hex, `token=`/`password=` pairs, PEM blocks). Do not treat it as a secret store.
- Matching is literal case-insensitive substring. If recall misses, retry with
  synonyms or fewer/broader terms.

## License

Apache-2.0.

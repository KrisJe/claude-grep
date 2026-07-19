# session-grep

Keyword-search your past **Claude Code** chat sessions and pull the matches back
into context.

Claude Code's harness does not search old sessions — `/resume` replays one, but
nothing greps across all of them. `session-grep` fills that gap: it scans the raw
JSONL transcripts under `~/.claude/projects/<slug>/`, keeps only human + assistant
prose (skips thinking / tool calls / tool output), OR-matches your keywords, ranks
by how many distinct terms hit, dedups, **scrubs secret-shaped strings**, and writes
a compact digest to that project's `memory/remember.md` for the model to read back.

## Build

```bash
cargo build --release
# binary: target/release/session-grep
```

Requires the Rust toolchain. [`ripgrep`](https://github.com/BurntSushi/ripgrep)
(`rg`) is used as an optional pre-filter — if present it skips files with zero
hits before the JSON parse; if absent the tool falls back to a full scan (same
results, slightly slower).

## Usage

```bash
session-grep <keywords...>            # search the current project's sessions
session-grep --all <keywords...>      # search every project's sessions
session-grep --limit N <keywords...>  # cap results (default 40)
```

The tool overwrites `~/.claude/projects/<slug>/memory/remember.md` with the ranked
matches (dated, session- and branch-tagged) and prints a one-line receipt.

## As a Claude Code skill

Drop a `SKILL.md` next to the binary (or point one at it) so the model invokes it on
prompts like "did we discuss X before", "what did we decide about Y", or an explicit
`/session-grep`. The model runs the binary, then reads `remember.md`.

## Notes

- `remember.md` is **query-scoped scratch** — overwritten every run. Re-run before
  reading; a stale file is the previous question's answer.
- Secrets are redacted on a best-effort basis (Stripe/GitHub/Slack keys, JWTs, long
  hex, `token=`/`password=` pairs, PEM blocks). Do not treat it as a secret store,
  and do not commit `remember.md` — it lives in the memory dir, outside any repo.
- Matching is literal case-insensitive substring. If recall misses, retry with
  synonyms or fewer/broader terms.

## License

Apache-2.0.

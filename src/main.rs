//! session-grep — keyword search across raw Claude Code chat transcripts.
//!
//! Reads the JSONL session logs under `~/.claude/projects/<slug>/`, keeps only
//! human + assistant prose (skips thinking / tool_use / tool_result), OR-matches
//! the given keywords, ranks by how many distinct terms hit, dedups, scrubs
//! secret-shaped strings, and writes a compact digest to the project's
//! `memory/remember.md` so it can be pulled back into context.
//!
//! Usage:
//!   session-grep <keywords...>              search current project's sessions
//!   session-grep --all <keywords...>        search every project's sessions
//!   session-grep --limit N <keywords...>    cap results (default 40)

use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;

use regex::Regex;
use serde_json::Value;

const MAX_SNIPPET: usize = 320; // chars per matched message
const DEFAULT_LIMIT: usize = 40; // max results written
const CTX: usize = 140; // chars of context on each side of first hit

/// A single matched message.
struct Hit {
    score: usize,
    ts: String,
    role: String,
    session: String,
    branch: String,
    text: String,
}

fn home() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn projects_dir() -> PathBuf {
    home().join(".claude").join("projects")
}

/// Claude Code encodes the cwd by replacing every "/" with "-".
fn slug_for(path: &Path) -> String {
    path.to_string_lossy().replace('/', "-")
}

// --- secret scrubbing: redact anything that looks like a credential ----------
fn secret_patterns() -> Vec<Regex> {
    [
        r"(?i)\bsk_(?:live|test)_[A-Za-z0-9]{10,}",
        r"(?i)\bwhsec_[A-Za-z0-9]{10,}",
        r"\bghp_[A-Za-z0-9]{20,}",
        r"\bxox[baprs]-[A-Za-z0-9-]{10,}",
        r"\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}", // JWT
        r"\b[A-Fa-f0-9]{32,}\b",                                            // 32+ hex
        r"(?i)\b(?:secret|token|password|passwd|api[_-]?key|access[_-]?key)\b\s*[:=]\s*\S+",
        r"-----BEGIN[^-]+PRIVATE KEY-----",
    ]
    .iter()
    .map(|p| Regex::new(p).expect("valid secret pattern"))
    .collect()
}

fn scrub(text: &str, pats: &[Regex]) -> String {
    let mut out = text.to_string();
    for pat in pats {
        out = pat.replace_all(&out, "[REDACTED]").into_owned();
    }
    out
}

/// Collect the candidate session files for the requested scope.
fn session_files(all_projects: bool, cwd: &Path) -> Vec<PathBuf> {
    let root = projects_dir();
    let mut out = Vec::new();
    if all_projects {
        if let Ok(entries) = fs::read_dir(&root) {
            for e in entries.flatten() {
                collect_jsonl(&e.path(), &mut out);
            }
        }
        return out;
    }
    let mut dir = root.join(slug_for(cwd));
    if !dir.is_dir() {
        // fall back to any project dir whose slug is a prefix (nested cwd)
        let target = slug_for(cwd);
        let mut best: Option<PathBuf> = None;
        if let Ok(entries) = fs::read_dir(&root) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if target.starts_with(&name)
                    && best.as_ref().map_or(true, |b| {
                        b.file_name().map(|n| n.len()).unwrap_or(0) < name.len()
                    })
                {
                    best = Some(e.path());
                }
            }
        }
        if let Some(b) = best {
            dir = b;
        }
    }
    collect_jsonl(&dir, &mut out);
    out
}

fn collect_jsonl(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().map_or(false, |x| x == "jsonl") {
                out.push(p);
            }
        }
    }
}

/// Narrow the file list to those ripgrep says contain a term. Falls back to the
/// full list if rg is unavailable or errors — correctness never depends on rg.
fn prefilter(files: &[PathBuf], terms: &[String]) -> (Vec<PathBuf>, bool) {
    if files.is_empty() {
        return (files.to_vec(), false);
    }
    let pattern = terms
        .iter()
        .map(|t| regex::escape(t))
        .collect::<Vec<_>>()
        .join("|");
    let mut cmd = Command::new("rg");
    cmd.args(["-l", "-i", "-e", &pattern]);
    for f in files {
        cmd.arg(f);
    }
    let output = match cmd.output() {
        Ok(o) => o,
        Err(_) => return (files.to_vec(), false), // rg absent
    };
    // rg exits 1 when there are zero matches — a valid empty result.
    match output.status.code() {
        Some(0) | Some(1) => {}
        _ => return (files.to_vec(), false),
    }
    let hit: HashSet<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.to_string())
        .collect();
    let narrowed = files
        .iter()
        .filter(|f| hit.contains(&f.to_string_lossy().into_owned()))
        .cloned()
        .collect();
    (narrowed, true)
}

/// Extract prose text from a message: content is a string, or an array of blocks
/// (we keep only `text` blocks — thinking/tool_use/tool_result are dropped).
fn text_of(message: &Value) -> String {
    match message.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Collapse whitespace runs to single spaces.
fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Character-safe truncation to `n` chars (never splits a UTF-8 boundary).
fn take_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Build a context snippet around the first matching term (lowercased search).
fn snippet(text: &str, terms: &[String]) -> String {
    let low = text.to_lowercase();
    // byte position of the earliest term hit
    let pos = terms.iter().filter_map(|t| low.find(t.as_str())).min();
    let s = match pos {
        None => take_chars(text, MAX_SNIPPET),
        Some(bytepos) => {
            // convert byte pos to char index, then window by chars
            let char_idx = low[..bytepos].chars().count();
            let chars: Vec<char> = text.chars().collect();
            let start = char_idx.saturating_sub(CTX);
            let end = (start + MAX_SNIPPET).min(chars.len());
            let mut window: String = chars[start..end].iter().collect();
            if start > 0 {
                window.insert(0, '…');
            }
            window
        }
    };
    take_chars(&collapse_ws(&s), MAX_SNIPPET)
}

fn main() {
    // --- arg parse ----------------------------------------------------------
    let args: Vec<String> = env::args().skip(1).collect();
    let mut all_projects = false;
    let mut limit = DEFAULT_LIMIT;
    let mut terms: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--all" => all_projects = true,
            "--limit" if i + 1 < args.len() => {
                i += 1;
                limit = args[i].parse().unwrap_or(DEFAULT_LIMIT);
            }
            other => terms.push(other.to_lowercase()),
        }
        i += 1;
    }
    if terms.is_empty() {
        eprintln!("usage: session-grep [--all] [--limit N] <keywords...>");
        std::process::exit(2);
    }

    let cwd = env::current_dir().unwrap_or_default();
    let all_files = session_files(all_projects, &cwd);
    let (candidates, used_rg) = prefilter(&all_files, &terms);
    let pats = secret_patterns();

    // --- scan ---------------------------------------------------------------
    let mut hits: Vec<Hit> = Vec::new();
    let mut scanned = 0usize;
    for f in &candidates {
        let file = match fs::File::open(f) {
            Ok(fh) => fh,
            Err(_) => continue,
        };
        scanned += 1;
        for line in BufReader::new(file).lines().map_while(Result::ok) {
            let d: Value = match serde_json::from_str(&line) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let ty = d.get("type").and_then(Value::as_str).unwrap_or("");
            if ty != "user" && ty != "assistant" {
                continue;
            }
            let msg = match d.get("message") {
                Some(m) => m,
                None => continue,
            };
            let text = text_of(msg);
            if text.is_empty() {
                continue;
            }
            let low = text.to_lowercase();
            let score = terms.iter().filter(|t| low.contains(t.as_str())).count();
            if score == 0 {
                continue;
            }
            let session = d
                .get("sessionId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .chars()
                .take(8)
                .collect();
            hits.push(Hit {
                score,
                ts: d.get("timestamp").and_then(Value::as_str).unwrap_or("").to_string(),
                role: ty.to_string(),
                session,
                branch: d.get("gitBranch").and_then(Value::as_str).unwrap_or("").to_string(),
                text,
            });
        }
    }

    // --- rank: more distinct terms first, then newest -----------------------
    hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| b.ts.cmp(&a.ts)));

    // --- dedup by snippet text (newest kept), cap at limit ------------------
    let mut top: Vec<&Hit> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for h in &hits {
        let key = take_chars(&collapse_ws(&snippet(&h.text, &terms)).to_lowercase(), 200);
        if !seen.insert(key) {
            continue;
        }
        top.push(h);
        if top.len() >= limit {
            break;
        }
    }

    // --- output: a stable per-user dir, overridable via CLAUDE_GREP_DIR.
    // The receipt prints the absolute path so the caller reads whatever we wrote.
    let out_dir = match env::var_os("CLAUDE_GREP_DIR") {
        Some(d) => PathBuf::from(d),
        None => home().join(".claude").join("claude-grep"),
    };
    let _ = fs::create_dir_all(&out_dir);
    let out_dir = if out_dir.is_dir() { out_dir } else { cwd.clone() };
    let out = out_dir.join("remember.md");

    let mut md = String::new();
    md.push_str(&format!("# Recall: {}\n\n", terms.join(" ")));
    md.push_str(&format!(
        "_Generated · {} session file(s), {} parsed{} · {} match(es), showing {}._\n\n",
        all_files.len(),
        scanned,
        if used_rg { " (rg-prefiltered)" } else { "" },
        hits.len(),
        top.len(),
    ));
    md.push_str(
        "> Regenerated on every `/claude-grep` run. Query-scoped scratch — do not \
         trust stale contents; re-run before reading.\n\n",
    );
    if top.is_empty() {
        md.push_str("_No matches._\n");
    }
    for h in &top {
        let snip = scrub(&snippet(&h.text, &terms), &pats);
        let date = take_chars(&h.ts, 16).replace('T', " ");
        let br = if h.branch.is_empty() {
            String::new()
        } else {
            format!(" · {}", h.branch)
        };
        md.push_str(&format!(
            "- **{}** · {} · `{}`{}\n  {}\n",
            h.role, date, h.session, br, snip
        ));
    }

    if let Err(e) = fs::write(&out, &md) {
        eprintln!("failed to write {}: {e}", out.display());
        std::process::exit(1);
    }
    println!(
        "wrote {} — {} match(es), showing {} ({}/{} files parsed{})",
        out.display(),
        hits.len(),
        top.len(),
        scanned,
        all_files.len(),
        if used_rg { ", rg-prefiltered" } else { "" },
    );
}

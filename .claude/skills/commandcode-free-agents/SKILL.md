---
name: commandcode-free-agents
description: Runs the free Command Code models (Muse Ember, Stealth Glyph/Crux, Flint, Beam, SubQ) as read-only audit subagents from the terminal. Use when auditing the desktop or Android branches, when several independent findings are wanted, or before prompting Muse for a second opinion.
---

# Free Command Code agents

Run free Command Code models through the `commandcode` CLI for
independent read-only audits. Never route these models through Muse.
Never use a paid model or any `/extra` route; free models only. Stop
and report if `commandcode` is unavailable; do not substitute a paid
route.

## Hard rules

- Keep every run read-only (`--permission-mode plan`). Never let a
  free agent edit files, restart services, or replace the mapped
  loader. Never restart or replace the mapped loader during a voice
  call.
- Never print, paste, or commit invoke/dispatch frames, HTTP
  headers, tokens, screenshots, or private chat content. Send only
  short, sanitized `file:line` summaries. Never put a webhook URL or
  token in the repository, a skill, or a commit.
- Tell every agent to skip `discord/build`, `target`, `.research`,
  binaries, and generated trees. Otherwise the agent spends its turns
  walking hundreds of megabytes.

## Free model ids

- `meta/muse-ember-1.1:free` — slow, conversational; good for a broad
  second opinion, but headless runs often emit only progress lines
  before timeout.
- `stealth/glyph-cluster:free` — most reliable free auditor here;
  use first for consistency, dead-code, and security sweeps.
- `stealth/crux-alpha:free` — 1M context; good for comparing two
  implementations or reading long diffs.
- `recursive/flint-v1.1:free` — small and fast; good for a narrow
  perf pass.
- `reflection/beam-contributor:free` — good for a second
  security/ASVS pass.
- `subquadratic/subq-savant-1.4:free` — long context; good for binary
  trace questions when the evidence is already in files.

Verify each id still resolves before a long run; drop any id that no
longer reports as free instead of guessing a replacement.

## Invocation

```sh
cd <repo>
timeout 900 commandcode -p --skip-onboarding -t --no-session \
  --max-turns 25 -m stealth/glyph-cluster:free --permission-mode plan \
  "Read-only. <narrow task>. Do not edit. Finish with a ranked file:line list." \
  > /tmp/agent-name.out 2>&1
```

- Keep `--permission-mode plan` (read-only) and `-t` (trust project).
- Keep `--no-session` to avoid leaving transcripts.
- Run one agent per question. Wait for the group to finish before
  starting the next group so findings do not interleave.
- Ask for the final report, not progress. Free agents buffer output
  and `timeout` can kill them before the final turn; keep
  `--max-turns` low (15–30) and scope narrow.
- Budget 900–1200 s per pass. Expect 10–20 minutes. Read
  `/tmp/agent-name.out` only when the task notification arrives.

## Prompt shape

Write each prompt as:

1. One paragraph of context with the exact repo and branch.
2. A numbered, bounded checklist (3–6 items).
3. Files or functions to read, and directories to skip (see Hard rules).
4. `Do not edit files. Do not print tokens, headers, chat content or raw payloads.`
5. `Finish with a ranked file:line list and stop.`

## Reporting

Report sanitized findings only: `file:line`, severity, what, and why.
Quote no frames, headers, tokens, screenshots, or chat. Summarize
before acting on any finding; verify load-bearing claims in source
before passing them on as fact.

---
name: commandcode-free-agents
description: Run the free Command Code models (Muse Ember, Stealth Glyph/Crux, Flint, Beam, SubQ) as read-only audit subagents from the terminal. Use when auditing the desktop or Android branches, when several independent findings are wanted, or before prompting Muse.
---

# Free Command Code agents

These are the free models on Command Code. They are separate from the paid
Muse service; call them through the `commandcode` CLI, never through Muse.

## Free model ids

- `meta/muse-ember-1.1:free` — slow, conversational; good for a broad second
  opinion, but its headless runs often emit only progress lines before the
  timeout.
- `stealth/glyph-cluster:free` — the most reliable free auditor here; use it
  first for consistency, dead-code and security sweeps.
- `stealth/crux-alpha:free` — 1M context; good for comparing two
  implementations or reading long diffs.
- `recursive/flint-v1.1:free` — small and fast; good for a narrow perf pass.
- `reflection/beam-contributor:free` — good for a second security/ASVS pass.
- `subquadratic/subq-savant-1.4:free` — long context; good for binary
  trace questions when the evidence is already in files.

Do not use a paid model or any `/extra` route. Free models only.

## Invocation

```sh
cd <repo>
timeout 900 commandcode -p --skip-onboarding -t --no-session \
  --max-turns 25 -m stealth/glyph-cluster:free --permission-mode plan \
  "Read-only. <narrow task>. Do not edit. Finish with a ranked file:line list." \
  > /tmp/agent-name.out 2>&1
```

- `--permission-mode plan` keeps it read-only. `-t` trusts the project.
- `--no-session` avoids leaving transcripts.
- Run it with `run_in_background: true`; read `/tmp/agent-name.out` only when
  the task notification arrives.
- Always say which directories to skip: `discord/build`, `target`,
  `.research`, binaries, generated trees. Otherwise the agent spends its
  turns walking 400 MB trees.
- Ask for the final report, not progress. Free agents buffer output and can be
  killed by `timeout` before the final turn; keep `--max-turns` low (15–30)
  and the scope narrow.
- A 900–1200 s timeout is realistic. Expect 10–20 minutes per pass.

## Prompt shape that works

1. One paragraph of context, including the exact repo and branch.
2. A numbered, bounded checklist (3–6 items).
3. The files or functions to read, and the directories to skip.
4. "Do not edit files. Do not print tokens, headers, chat content or raw
   payloads."
5. "Finish with a ranked file:line list and stop."

Use one agent per question; wait for the group to finish before starting the
next group so findings do not interleave.

## Reporting

Keep findings sanitized: file:line, severity, what and why. Never paste
invoke/dispatch frames, HTTP headers, tokens, screenshots or private chat.
Send only short, sanitized summaries to the owner's webhook; never put the
webhook URL or token in the repository, a skill or a commit.

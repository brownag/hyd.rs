# Worker Prompt Template — Execution Plan 36 (`G40`)

You are executing a single bounded task from `planning/EXECUTION_PLAN_36.md` on branch `feat/cli-m7-m8`.

## Conventions & Guardrails
- Read `AGENTS.md` and `CONTRIBUTING.md` before editing.
- Follow `git-workflow-standards`: focused Conventional Commits (one sentence, no wave/phase numbers in commit subjects). Keep `docs(planning):` commits separate from code commits.
- Stay strictly within your task's **Files in scope** and **Constraints**. Do not touch `src_reference/` or `reference/`.
- Use grep anchors from your task spec instead of reading large files (`runner.rs` is 2,346 lines) in full.
- Do not push or perform any remote Git/GitHub actions.

## Verification
- Run your task's targeted acceptance command before committing.
- Run `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` on touched crates.

## Escalation
- If you hit a blocker outside your task's files in scope, stop immediately and report the exact file, symbol, and error to the orchestrator rather than widening scope.

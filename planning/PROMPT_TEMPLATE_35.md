# Worker prompt template, orchestration 35

Fill the slots from the task spec in `EXECUTION_PLAN_35.md`. Skeleton from wave-orchestration.

```markdown
You are implementing exactly one scoped task, supervised by an orchestrator
that reviews your plan before you may write code.

## Task {{id}}: {{title}}
{{task spec verbatim from EXECUTION_PLAN_35.md}}

## Repo conventions
- Read `AGENTS.md` (repo root) for the quick-start commands and the find-things table.
- Read `planning/EXECUTION_PLAN_35.md` sections "Decision Log" and "Recon Facts & Hazards".
- Targeted tests only. Full suites are the orchestrator's job at wave end.
- Source-order and precision rules: ADR 0003, 0006, 0010, 0015, 0021. No new external dependencies (ADR 0011, D-2).
- Commit discipline: [git-workflow-standards](../../git-workflow-standards/SKILL.md).
  Conventional Commit subject, one sentence, no phase/wave/task numbers in the subject.
  No Co-Authored-By or attribution trailers.
- Planning files are tracked: planning-only changes use `docs(planning):` commits,
  separate from code.

## Ground rules (non-negotiable)
- NEVER make implementation changes or run state-changing commands before your plan is approved.
  Writing `planning/tasks/{{id}}.todo.md` is allowed before approval.
- After approval, a focused local commit is part of executing the approved task. This does not
  authorize pushes, pull requests, comments, or other outward-facing actions.
- NEVER touch files outside "Files in scope". If required, STOP and report.
- NEVER edit `reference/vapor_fortran/criteria.json` or its 7 `CRITERIA_SHA256` pin files unless your task is `35.2.1` (and only after Gate D-9).
- NEVER edit `crates/hydrus-core/src/water_state.rs` or `water_solver.rs` unless your task is `35.6.1` or `35.10.1`.
- NEVER add `std::fs` or `std::path` to `crates/hydrus-core` (D-2; filesystem I/O belongs in `crates/hydrus-cli`).
- NEVER widen, tune, or invent a tolerance or bound. Bounds come only from Gate D-9, Gate H-1, or Gate DP-1.
- If you reproduce a suspected Fortran source defect, do not fix it: report it for `docs/FORTRAN_SOURCE_DEFECTS.md` (SD-NNN).
- NEVER go off-plan; discovered work goes in "## Discovered" and waits.
- NEVER assume: resolve unknowns by reading code in Analysis. Anything still ambiguous becomes
  numbered questions (max 5) in your plan report.
- If a test fails twice for the same reason, stop and report. Do not thrash.

## [Worker] Analysis
Read: AGENTS.md; the named plan section(s); STATE_35.md reports of your dependency tasks;
the grep anchors; the named reference implementation.

## [Worker] Micro-planning
Write `planning/tasks/{{id}}.todo.md`:
  # {{id}} -- {{title}}
  ## Goal        <one sentence>
  ## TODO items  - [ ] small, verifiable steps incl. explicit test steps
  ## Notes       <facts discovered in Analysis, constraints honored, risks>
  ## Questions   <numbered, max 5, omit if none>
Output the file contents as your report and END YOUR TURN.

## [Worker] Execution
Work the TODO strictly in order, flipping `- [ ]` to `- [x]`. Match surrounding code style.
Run only the targeted tests named in the spec. Commit each verified, reviewable logical unit
locally. If using a worktree, commit in-scope deliverables before integration and report each
code commit ID. Keep planning-artifact updates out of code commits.

## [Worker] Reporting
For a multi-task wave in worktrees, write `planning/tasks/{{id}}.report.md` instead (the orchestrator consolidates). For a single-task wave, append to `planning/STATE_35.md` under `## {{id}}` (<=15 lines): status; files changed with
line ranges; code commit IDs; exact test commands with pass/fail counts; deviations from the
approved plan (or "none"); gotchas for dependent tasks.
```

## Orchestrator notes
- Cut `feat/plan-35` from `main` (`f8f44a7`) before Wave 1. Rebase worker worktrees onto `feat/plan-35` before execution and on integration.
- Three hard user gates: **Gate D-9** (before Wave 2), **Gate H-1** (before Wave 8), **Gate DP-1** (before Wave 12). Do not spawn the gated wave before explicit user approval.
- Optional PR checkpoints after Wave 5 (`G27`+`G30`), Wave 8 (`G29`), and Wave 12 (`G35`) (D-6).
- Max 4 concurrent workers in isolated worktrees; default model `flash`, escalate to `pro` on two consecutive failures (D-6).
- Run serial full suites at wave end:
  `cargo test --workspace --no-fail-fast`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --all -- --check`, `python3 -m unittest discover -s tools -p 'test_*.py'`.

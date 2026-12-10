# State 35: G27 (Met Discrimination), G30 (Deck Reader & CLI), G29 (Hysteresis), G35 (Dual Porosity)

Plan: [EXECUTION_PLAN_35.md](EXECUTION_PLAN_35.md). Worker prompt: [PROMPT_TEMPLATE_35.md](PROMPT_TEMPLATE_35.md).
Branch: `feat/plan-35` (cut from `main` at `f8f44a7`, D-6). Optional PR checkpoints after Waves 5, 8, and 12.

## Baseline (before wave 1)

- [x] `cargo test --workspace --no-fail-fast`: green on `main` (`f8f44a7`, 2026-12-10).
- [x] `cargo clippy --workspace --all-targets -- -D warnings`: clean (`f8f44a7`, 2026-12-10).
- [x] `cargo fmt --all -- --check`: clean (`f8f44a7`, 2026-12-10).
- [ ] `python3 -m unittest discover -s tools -p 'test_*.py'`: run before Wave 1.
- [ ] Verify pinned `hydrus-reference` binary SHA-256 (`87969711f9241b836ad04e24c1987c46e58de2c035d09270ef5c0a33b0519638`) before Wave 3.
- Code head at baseline: `f8f44a7`.

## Wave board

| Wave | Task | Workstream | Status | Commit(s) |
| --- | --- | --- | --- | --- |
| 1 | 35.1.1 | G27 | pending | |
| 1 | 35.1.2 | G30 | pending | |
| 1 | 35.1.3 | G29 | pending | |
| 1 | 35.1.4 | G35 | pending | |
| gate | D-9 | G27 | pending | |
| 2 | 35.2.1 | G27 | pending | |
| 2 | 35.2.2 | G29 | pending | |
| 2 | 35.2.3 | G35 | pending | |
| 3 | 35.3.1 | G30 | pending | |
| 3 | 35.3.2 | G29 | pending | |
| 3 | 35.3.3 | G29 | pending | |
| 4 | 35.4.1 | G30 | pending | |
| 5 | 35.5.1 | G30 | pending | |
| checkpoint | PR-A | G27+G30 | optional | |
| 6 | 35.6.1 | G29 | pending | |
| 7 | 35.7.1 | G29 | pending | |
| gate | H-1 | G29 | pending | |
| 8 | 35.8.1 | G29 | pending | |
| checkpoint | PR-B | G29 | optional | |
| 9 | 35.9.1 | G35 | pending | |
| 9 | 35.9.2 | G35 | pending | |
| 10 | 35.10.1 | G35 | pending | |
| 11 | 35.11.1 | G35 | pending | |
| gate | DP-1 | G35 | pending | |
| 12 | 35.12.1 | G35 | pending | |

## Orchestrator log

- 2026-12-10: Plan 35 drafted via `plan-wave` (D-1..D-6). Awaiting user approval before cutting `feat/plan-35` and running Wave 1.

## Task reports

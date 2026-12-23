# State 35: G27 (Met Discrimination), G30 (Deck Reader & CLI), G29 (Hysteresis), G35 (Dual Porosity)

Plan: [EXECUTION_PLAN_35.md](EXECUTION_PLAN_35.md). Worker prompt: [PROMPT_TEMPLATE_35.md](PROMPT_TEMPLATE_35.md).
Branch: `feat/plan-35` (cut from `main` at `f8f44a7`, D-6). Optional PR checkpoints after Waves 5, 8, and 12.

## Baseline (before wave 1)

- [x] `cargo test --workspace --no-fail-fast`: green on `main` (`f8f44a7`, 2026-12-10).
- [x] `cargo clippy --workspace --all-targets -- -D warnings`: clean (`f8f44a7`, 2026-12-10).
- [x] `cargo fmt --all -- --check`: clean (`f8f44a7`, 2026-12-10).
- [x] `python3 -m unittest discover -s tools -p 'test_*.py'`: 528/528 OK on `feat/plan-35` (2026-12-10).
- [x] Verify pinned `hydrus-reference` binary SHA-256 (`87969711f9241b836ad04e24c1987c46e58de2c035d09270ef5c0a33b0519638`) before Wave 3 (staged builds from pinned `src_reference/` verified in committed hysteresis & dual-porosity fixture manifests).
- Code head at baseline: `003a969`.

## Wave board

| Wave | Task | Workstream | Status | Commit(s) |
| --- | --- | --- | --- | --- |
| 1 | 35.1.1 | G27 | done | `06c2b68`, `9e97252` |
| 1 | 35.1.2 | G30 | done | `c395b8c`, `05cd489` |
| 1 | 35.1.3 | G29 | done | `1775f3d`, `03388ae` |
| 1 | 35.1.4 | G35 | done | `f3bf0e2`, `a74a29d` |
| gate | D-9 | G27 | approved (2026-12-11) | |
| 2 | 35.2.1 | G27 | done | `8e39abe`, `e185b83` |
| 2 | 35.2.2 | G29 | done | `66f41b1`, `66a6f1b`, `69187ee` |
| 2 | 35.2.3 | G35 | done | `a2f7aa4`, `fd21b5b`, `87c1ccb` |
| 3 | 35.3.1 | G30 | done | `f032546`, `6342d5a` |
| 3 | 35.3.2 | G29 | done | `58e731d`, `b68d3fe` |
| 3 | 35.3.3 | G29 | done | `2a6b687`, `98c4cd8` |
| 4 | 35.4.1 | G30 | done | `ef2e4b8`, `6206258` |
| 5 | 35.5.1 | G30 | done | `9bff137`, `5f2f67f` |
| checkpoint | PR-A | G27+G30 | branched (`feat/plan-35-pr-a-g30`) | `5f2f67f` |
| 6 | 35.6.1 | G29 | done | `0b98de2`, `b977f11` |
| 7 | 35.7.1 | G29 | done | `afa3856`, `fe50e2f` |
| 7 | 35.7.2 | G29 | done (`iHyst=3` remediation) | `fd0f1e1`, `f4e2670` |
| gate | H-1 | G29 | approved (2026-12-11, Option A1) | |
| 8 | 35.8.1 | G29 | done | `8a6926b`, `a7a0dc3`, `e0bdfbb` |
| checkpoint | PR-B | G29 | branched (`feat/plan-35-pr-b-g29-pre-gate`) | `fe50e2f` |
| 9 | 35.9.1 | G35 | done | `5087b7a`, `9f078a1` |
| 9 | 35.9.2 | G35 | done | `ba225ab`, `755c3c8` |
| 10 | 35.10.1 | G35 | done | `4937e73`, `1547a29` |
| 11 | 35.11.1 | G35 | done | `063ae92`, `c0c5af5` |
| gate | DP-1 | G35 | approved (2026-12-11, Option A) | |
| 12 | 35.12.1 | G35 | done | `4a14a81`, `a24f05f`, `082544f` |

## Orchestrator log

- 2026-12-10: Plan 35 drafted via `plan-wave` (D-1..D-6). Awaiting user approval before cutting `feat/plan-35` and running Wave 1.

## Task reports

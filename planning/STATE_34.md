# State 34: surface energy balance on the met path (G20)

Plan: [EXECUTION_PLAN_34.md](EXECUTION_PLAN_34.md). Worker prompt: [PROMPT_TEMPLATE_34.md](PROMPT_TEMPLATE_34.md).
Branch: `feat/energy-balance` (stacked on `docs/goals-refresh-readme` at `123fd10`; rebase onto `main` after that branch merges, D-7). Tracked planning (D-8).

## Baseline (before wave 1)

- [ ] `cargo test --workspace --no-fail-fast`: pending.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`: pending.
- [ ] `cargo fmt --all -- --check`: pending.
- [ ] `python3 -m unittest discover -s tools -p 'test_*.py'`: pending.
- [ ] The 31.2.1 reference build exists and its `hydrus-reference` hash is `87969711f9241b836ad04e24c1987c46e58de2c035d09270ef5c0a33b0519638` (directory present 2026-12-08; hash not yet rechecked).
- [ ] D-11 baseline dump of every `MetRun`/`StepTrace` field for `vapor_met_bare_soil_on`, saved under `.development/34.0/`.
- Code head at baseline: `123fd10`.

## Wave board

| Wave | Task | Status | Commit(s) |
| --- | --- | --- | --- |
| 1 | 34.1.1 source audit | pending | |
| 1 | 34.1.2 runner `--meteo` mode | pending | |
| 2 | 34.2.1 ADR 0024 and contract | pending | |
| 2 | 34.2.2 enbal fixture, sidecar, grid check | pending | |
| gate | G-0 off-grid decision (conditional) | pending | |
| 3 | 34.3.1 f32 energy ports | pending | |
| 3 | 34.3.2 `lEnBal` heat boundary, `dtMaxT` | pending | |
| 3 | 34.3.3 `WatFlow` `vTop` | pending | |
| 4 | 34.4.1 driver integration | pending | |
| 5 | 34.5.1 trace, structural checks, measurement | pending | |
| gate | G-1 user bounds approval | pending | |
| 6 | 34.6.1 criteria v10, rebind, asserting tests | pending | |
| 7 | 34.7.1 record G20 done | pending | |

## Orchestrator log

## Task reports

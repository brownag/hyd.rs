# State 36 — G40: Wire M7 Hysteresis & M8 Dual-Porosity into `hydrus-cli`

Plan: [EXECUTION_PLAN_36.md](EXECUTION_PLAN_36.md). Worker prompt: [PROMPT_TEMPLATE_36.md](PROMPT_TEMPLATE_36.md).
Branch: `feat/cli-m7-m8` (to be cut from `main` at `93f4e8a`, D-3).

## Baseline (pre-wave 1)

- [x] `main` clean and fast-forwarded (`a1ac0c8` + `93f4e8a` `GOALS.md` update, 2026-12-23).
- [x] `cargo test --workspace --no-fail-fast`: green (verified 2026-12-19 on PR #4 head `7a7cd34`).
- [x] `cargo fmt --all -- --check`: clean.
- [x] `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- [x] `python3 -m unittest discover -s tools -p 'test_*.py'`: 558/558 OK.

## Wave Board

| Wave | Task | Title | Status | Commit(s) |
|---|---|---|---|---|
| 1 | 36.1.1 | Verify `deck_parser` on all 14 M7/M8 decks | done | `ce7f5c3` |
| 2 | 36.2.1 | Add `SimulationMode` variants and wire M7/M8 + water-only `NMat >= 1` in `hydrus-cli` | done | `319f9d6` |
| 3 | 36.3.1 | Add E2E CLI tests for all 14 M7/M8 cases & rejections | done | `deec66b` |
| 4 | 36.4.1 | Update `M10_DECK_CLI_ACCEPTANCE.md`, close `G40`, full checks | done | _(pending commit)_ |

## Task Reports

### 36.1.1
- **Status:** complete (`ce7f5c3`). All 14 M7/M8 decks parse cleanly with zero parser changes.
- **Checks:** `cargo test -p hydrus-core --test deck_parser` (9 passed, 0 failed); `cargo fmt --all -- --check` (clean).
- **Gotchas for 36.2.1:** `dp_1..dp_7` `PROFILE.DAT` sets `NS=1` with `lChem=f` (do not gate solute on `ProfileDeck.ns`); `dp_6_initw_layered` has `l_init_w=true` and `n_mat=2` (`h_old` holds initial water content `theta`).

### 36.2.1
- **Status:** complete (`319f9d6`). Wired `WaterHysteresis`, `WaterDualPorosity`, and water-only `NMat >= 1` (`l_init_w`).
- **Checks:** `cargo test -p hydrus-cli` (18 unit + 13 E2E passed); `fmt`/`clippy` clean; 14/14 M7/M8 decks exited 0 reaching `final_time == t_max`.
- **Gotchas for 36.3.1:** JSON field is `"mode"` (`"water_hysteresis"` / `"water_dual_porosity"`); `hyst_cycle_i3_air` relies on default adaptive mode (`retries: 8`); `dp_6_initw_layered` reports `"material_count": 2`.

### 36.3.1
- **Status:** complete (`deec66b`). Added E2E tests for all 14 committed M7/M8 decks and cross-physics exit-code-5 rejections.
- **Checks:** `cargo test -p hydrus-cli` (18 unit + 15 E2E passed); `fmt`/`clippy` clean.

### 36.4.1
- **Status:** complete. Updated `M10_DECK_CLI_ACCEPTANCE.md` and closed `G40` on `GOALS.md`. Full workspace verification passed.

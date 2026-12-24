# Execution Plan 36 — G40: Wire M7 Hysteresis & M8 Dual-Porosity into `hydrus-cli`

## Goal & Scope

- **Goal:** Enable `hydrus-cli` and `hydrus-core::deck` to run all 14 committed M7 hysteresis (`iHyst = 1, 2, 3`) and M8 dual-porosity (`iModel = 6, 7` / `iDualPor = 1, 2`, including `NMat > 1` layered profiles) case directories end to end with deterministic `hydrus-cli-summary-v1` JSON and table outputs, passing E2E tests and full workspace verification.
- **In scope:**
  - Verify `hydrus-core::deck` parses all 14 committed M7/M8 decks cleanly (`crates/hydrus-core/tests/deck_parser.rs`, fixing any parser gap if found).
  - Add `WaterHysteresis` (`"water_hysteresis"`) and `WaterDualPorosity` (`"water_dual_porosity"`) to `SimulationMode` in `crates/hydrus-cli/src/output.rs` (backwards-compatible `hydrus-cli-summary-v1`).
  - Lift `preflight_and_classify` restrictions for water-only `iHyst = 1..=3`, `iDualPor = 1..=2` (`raw_i_model = 6, 7`), and `NMat >= 1` in `crates/hydrus-cli/src/runner.rs`, and wire `HysteresisState` / `DualPorosityState` initialization and stepping.
  - Add E2E CLI tests covering all 14 committed M7/M8 decks plus negative cross-physics rejection cases (`crates/hydrus-cli/tests/cli_e2e.rs`).
  - Update `planning/master/M10_DECK_CLI_ACCEPTANCE.md` and close `G40` on `planning/GOALS.md`.
- **Out of scope:**
  - M5 solute (`lChem = t`) CLI support (`G41`).
  - `NMat > 1` for `heat_only` or `vapor_*` modes (remains exit code `5`).
  - New Fortran reference runs or fixture regeneration (all 14 M7/M8 fixtures are already committed and frozen).
  - External crate dependencies (ADR 0011: `hydrus-cli` remains zero-dependency beyond `hydrus-core`).
  - Cross-physics combinations (hysteresis + dual-porosity, hysteresis/dual-porosity + heat/vapor/solute, `iModel = 8`) remain rejected with exit code `5`.

## Decision Log

- **D-1 (2026-12-23):** Add distinct `SimulationMode` variants (`"water_hysteresis"`, `"water_dual_porosity"`) while keeping `hydrus-cli-summary-v1` backwards-compatible (`temp_min_c: null`, `energy_balance: null`).
- **D-2 (2026-12-23):** Lift `NMat == 1` for all water-only modes (`water_only`, `water_hysteresis`, `water_dual_porosity`); keep `heat_only` and `vapor_*` gated at `NMat == 1` (exit code `5`).
- **D-3 (2026-12-23):** Single feature branch `feat/cli-m7-m8` cut from `main` (one small, reviewable PR); max 2 concurrent workers on disjoint files; track `planning/{EXECUTION_PLAN_36,PROMPT_TEMPLATE_36,STATE_36}.md` in git via separate `docs(planning):` commits.

## Wave & Dependency Table

| Wave | Task | Title | Depends On | Files in Scope (Pairwise Disjoint per Wave) |
|---|---|---|---|---|
| 1 | 36.1.1 | Verify `deck_parser` on all 14 M7/M8 decks | — | `crates/hydrus-core/tests/deck_parser.rs` (and `crates/hydrus-core/src/deck/{selector.rs,profile.rs}` only if gap found) |
| 2 | 36.2.1 | Add `SimulationMode` variants and wire M7/M8 + water-only `NMat >= 1` in `hydrus-cli` | 36.1.1 | `crates/hydrus-cli/src/output.rs`, `crates/hydrus-cli/src/runner.rs` |
| 3 | 36.3.1 | Add E2E CLI tests for all 14 M7/M8 cases & rejections | 36.2.1 | `crates/hydrus-cli/tests/cli_e2e.rs` |
| 4 | 36.4.1 | Update `M10_DECK_CLI_ACCEPTANCE.md`, close `G40`, full checks | 36.3.1 | `planning/master/M10_DECK_CLI_ACCEPTANCE.md`, `planning/GOALS.md`, `planning/STATE_36.md` |

## Recon Hazards

- `crates/hydrus-cli/src/runner.rs` is 2,346 lines: use targeted grep anchors rather than whole-file reads; keep Wave 2 single-worker to avoid merge conflicts.
- `WLayer = false` atmospheric stepping in `run_water_only` already dispatches through `advance_atmospheric_step_with_runoff(..., sel.x_conv)` (commit `28e7951`) — preserve this for hysteretic atmospheric cases (`hyst_cycle_i1..i3`).
- `dp_6_initw_layered` uses `NMat = 2` and `lInitW = true` (initial water content instead of pressure head in `PROFILE.DAT`); match the initialization logic in `crates/hydrus-core/tests/dual_porosity_parity.rs`.
- `HysteresisState::new_lenhard` was removed in `8c15d4e`; use `HysteresisState::new_lenhard_with_initial_theta` for `iHyst = 3`.

---

## Task Specs

### Task 36.1.1 — Verify `deck_parser` on all 14 M7/M8 decks
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Files in scope:** `crates/hydrus-core/tests/deck_parser.rs` (and `crates/hydrus-core/src/deck/{selector.rs,profile.rs}` only if a parsing gap is discovered)
- **Depends on:** none
- **Spec:** Add integration assertions in `deck_parser.rs` explicitly verifying that all 7 `reference/hysteresis_fortran/cases/*` and all 7 `reference/dual_porosity_fortran/cases/*` decks parse cleanly, checking `i_hyst`, `i_kappa`, `raw_i_model`, `i_dual_por`, `n_mat`, `l_init_w`, and `par.len()` for each case.
- **Constraints:** Do not touch `crates/hydrus-cli/`, `src_reference/`, or `reference/`. Preserve zero `std::fs`/`std::path` surface in `hydrus-core`.
- **Grep anchors:** `crates/hydrus-core/src/deck/selector.rs:446` (`raw_i_model`), `crates/hydrus-core/tests/deck_parser.rs`
- **Acceptance:** `cargo test -p hydrus-core --test deck_parser` passes.

### Task 36.2.1 — Add `SimulationMode` variants and wire M7/M8 + water-only `NMat >= 1` in `hydrus-cli`
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Files in scope:** `crates/hydrus-cli/src/output.rs`, `crates/hydrus-cli/src/runner.rs`
- **Depends on:** 36.1.1
- **Reference implementations:** `crates/hydrus-core/tests/hysteresis_parity.rs` and `crates/hydrus-core/tests/dual_porosity_parity.rs`
- **Spec:**
  1. In `output.rs`, add `SimulationMode::WaterHysteresis` (`"water_hysteresis"`) and `SimulationMode::WaterDualPorosity` (`"water_dual_porosity"`) per D-1, keeping `hydrus-cli-summary-v1` backwards-compatible (`temp_min_c: null`, `energy_balance: null`), and add unit test assertions in `output::tests`.
  2. In `runner.rs`, update `preflight_and_classify` (`runner.rs:517-570`) to allow:
     - `i_hyst in 1..=3` with `i_dual_por == 0`, `i_model == 0`, water-only → `SimulationMode::WaterHysteresis`
     - `i_dual_por in 1..=2` (`raw_i_model in 6..=7`) with `i_hyst == 0`, water-only → `SimulationMode::WaterDualPorosity`
     - `n_mat >= 1` for water-only modes (`WaterOnly`, `WaterHysteresis`, `WaterDualPorosity`), while keeping `HeatOnly` and `Vapor*` rejected at `n_mat != 1` (exit code 5).
     - Keep `iModel = 8`, hysteresis + dual-porosity, and hysteresis/dual-porosity + heat/vapor/solute rejected with exit code 5.
  3. Wire `HysteresisState` (`new_kool_parker` / `new_lenhard_with_initial_theta`), `DualPorosityState`, `l_init_w` head conversion, and per-node `material_indices` into water-only execution in `runner.rs`, preserving `advance_atmospheric_step_with_runoff` for `WLayer = false`.
- **Constraints:** Do not modify `crates/hydrus-core/` solver equations or `crates/hydrus-cli/tests/cli_e2e.rs`.
- **Grep anchors:** `crates/hydrus-cli/src/output.rs` (`enum SimulationMode`), `crates/hydrus-cli/src/runner.rs:454` (`match mode`), `runner.rs:517` (`sel.n_mat != 1`), `runner.rs:552` (`i_dual_por`), `runner.rs:949` (`WaterProductConfig`), `runner.rs:1085` (`advance_atmospheric_step_with_runoff`)
- **Acceptance:** `cargo test -p hydrus-cli --bin hydrus-cli` passes and `cargo clippy -p hydrus-cli --all-targets -- -D warnings` is clean.

### Task 36.3.1 — Add E2E CLI tests for all 14 M7/M8 cases & rejections
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Files in scope:** `crates/hydrus-cli/tests/cli_e2e.rs`
- **Depends on:** 36.2.1
- **Spec:**
  1. Add E2E tests executing `hydrus-cli` against all 7 `reference/hysteresis_fortran/cases/*` directories (`"simulation_mode": "water_hysteresis"`, exit code `0`, deterministic JSON + tables).
  2. Add E2E tests executing `hydrus-cli` against all 7 `reference/dual_porosity_fortran/cases/*` directories (`"simulation_mode": "water_dual_porosity"`, exit code `0`, deterministic JSON + tables, including `dp_6_initw_layered` with `NMat = 2`).
  3. Update/add negative exit-code-5 tests verifying cross-physics rejections (hysteresis + heat, dual-porosity + heat, hysteresis + dual-porosity, `NMat > 1` with heat, `iModel = 8`).
- **Constraints:** Do not weaken existing E2E assertions.
- **Grep anchors:** `crates/hydrus-cli/tests/cli_e2e.rs` (`committed_heat_only_cases_run_end_to_end`, `unsupported_flags_and_boundaries_return_exit_code_5`)
- **Acceptance:** `cargo test -p hydrus-cli` passes (all unit + E2E tests).

### Task 36.4.1 — Update `M10_DECK_CLI_ACCEPTANCE.md`, close `G40`, full checks
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Files in scope:** `planning/master/M10_DECK_CLI_ACCEPTANCE.md`, `planning/GOALS.md`, `planning/STATE_36.md`
- **Depends on:** 36.3.1
- **Spec:** Update `M10_DECK_CLI_ACCEPTANCE.md` to document `water_hysteresis`, `water_dual_porosity`, and water-only `NMat >= 1` support (updating the Exceptions section accordingly), mark `G40` complete on `planning/GOALS.md`, mark all waves done on `planning/STATE_36.md`, and run the full workspace verification suite.
- **Acceptance:**
  - `cargo test --workspace --no-fail-fast`
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `python3 -m unittest discover -s tools -p 'test_*.py'`

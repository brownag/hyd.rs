# TODO

## Goal
Resolve the significant code-review findings on `feat/hysteresis` (CLI atmospheric runoff dispatch, Lenhard bounds hardening, unused wrapper cleanup, reference-parser deduplication, vapor `CRITERIA_SHA256` centralization, and `STATE_35.md` baseline checkbox).

## Tasks

### 1. CLI Atmospheric Runoff Fix (`hydrus-cli`)
- [x] Update `run_water_only` in `crates/hydrus-cli/src/runner.rs` to dispatch `AtmBC = true` (`!sel.flow.w_layer`) to `advance_atmospheric_step_with_runoff` using `x_conv` derived from `SELECTOR.IN` length units.
- [x] Add an E2E regression test in `crates/hydrus-cli/tests/cli_e2e.rs` for `AtmBC = true`, `WLayer = false` with intense rain followed by evaporation, verifying runoff is shed and `kod_top` transitions from `4` (`PondedHead`) to `-4` (`AtmosphericFlux`).
- [x] Verify with `cargo test -p hydrus-cli` and make a focused local commit.

### 2. Hysteresis Hardening & Cleanup (`hydrus-core`)
- [x] Guard `ipsw1` bounds (`ipsw1 >= 0 && (ipsw1 as usize) < LENHARD_IPATH`) in `commit_lenhard_node` (`crates/hydrus-core/src/hydraulics/hysteresis.rs`) before indexing `node.rhsw`/`node.rasw`, returning `HydraulicError::InvalidParameter` on out-of-range input, and add a unit test covering `ipsw = LENHARD_IPATH as i32`.
- [x] Remove the unused `HysteresisState::new_lenhard` wrapper from `crates/hydrus-core/src/hydraulics/hysteresis.rs`.
- [x] Verify with `cargo test -p hydrus-core --lib hydraulics::hysteresis` and `cargo test -p hydrus-core --test hysteresis_parity`, then make a focused local commit.

### 3. Standards Smell Refactors (`tools/` & `crates/hydrus-core/tests/`)
- [x] Extract shared HYDRUS-1D reference output parsers (`T_LEVEL.OUT`, `RUN_INF.OUT`, `BALANCE.OUT`) from `tools/run_dual_porosity_reference.py` and `tools/run_hysteresis_reference.py` — **skipped (provenance-pinned):** both producer scripts are SHA-256 pinned (`runner_sha256`) in all 14 committed fixture manifests under `reference/{dual_porosity,hysteresis}_fortran/fixtures/*.json`; left intact to preserve pinned fixture provenance without regenerating fixtures.
- [x] Centralize `CRITERIA_SHA256` for vapor parity tests into a shared helper module under `crates/hydrus-core/tests/`, update all 7 `vapor_*` parity test files to use it, verify with `cargo test -p hydrus-core --tests`, and commit.

### 4. Planning Hygiene & Final Verification
- [x] Verify the pinned `hydrus-reference` binary SHA-256 (`87969711f9241b836ad04e24c1987c46e58de2c035d09270ef5c0a33b0519638`) and check off the baseline gate in `planning/STATE_35.md` in a separate `docs(planning):` commit.
- [x] Run full workspace checks: `cargo test --workspace --no-fail-fast`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `python3 -m unittest discover -s tools -p 'test_*.py'`.

## Notes
- **Branch:** Work directly on `feat/hysteresis` (current branch).
- **Planning artifacts:** Track `TODO.md` and its archive (`planning/TODO_20261219-1.md`) in git using separate `docs(planning):` commits.
- **Remote boundary:** Local commits only; do not push or perform remote actions without explicit user instruction.

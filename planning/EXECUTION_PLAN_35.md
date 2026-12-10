# Execution Plan 35: Met Discrimination (G27), Legacy Deck Reader & CLI (G30), Hysteresis (G29), and Dual Porosity (G35)

## Goal & Scope

**Goal:** Deliver four milestones in a single dependency-ordered, file-disjoint wave plan on `feat/plan-35` (branched from `main` at `f8f44a7`): (1) add the approved met vapor-discrimination check to `criteria.json` (**G27**), (2) add a filesystem-free legacy HYDRUS-1D `&str` deck reader in `hydrus-core` plus a zero-dependency `crates/hydrus-cli` binary running supported M4 water and M6 met/vapor/energy-balance cases end to end (**G30**), (3) contract, implement, and validate water-only Lenhard/Kool-Parker hysteresis (`iHyst=1,2,3`, `iKappa=±1`) with rollback-safe reversal state (**G29**), and (4) contract, implement, and validate water-only mobile/immobile dual porosity (`iDualPor=1,2`) with rollback-safe immobile state and mass balance (**G35**).

**In scope:**
- **G27:** Met vapor-discrimination entry (`vapor_met_bare_soil_on` nonzero vapor fields) in `reference/vapor_fortran/criteria.json` (v10 → v11) and 7 hash-pin test updates after Gate D-9 approval.
- **G30:** `&str` legacy deck parsers in `crates/hydrus-core/src/deck/` (`SELECTOR.IN`, `PROFILE.DAT`, optional `ATMOSPH.IN`, `Meteo.in`), new workspace member `crates/hydrus-cli` (zero external dependencies, `std::env::args`), end-to-end execution of supported M4 water and M6 met/vapor/energy-balance case directories, deterministic JSON run summary + optional text profile/time-level tables, and typed rejection of unsupported deck flags.
- **G29 (M7 Hysteresis):** Fortran source audit of `HYSTER.FOR` / `MATERIAL.FOR` / `WATFLOW.FOR`, ADR + contract, pinned Fortran drainage/imbibition fixtures, `iHyst=1,2,3` (`iKappa=±1`) hydraulic kernels, rollback-safe reversal state in `water_state.rs` and `water_solver.rs`, parity measurement, Gate H-1 bounds approval, criteria & acceptance.
- **G35 (M8 Dual Porosity):** Fortran source audit of `WATFLOW.FOR` / `MATERIAL.FOR` dual-porosity branches, ADR + contract, pinned Fortran dual-porosity fixtures, `iDualPor=1,2` (water-content and head-based transfer) kernels, rollback-safe immobile state and dual-porosity mass balance in `water_state.rs` and `water_solver.rs`, parity measurement, Gate DP-1 bounds approval, criteria & acceptance.

**Out of scope (explicit deferrals):**
- `G22.2-C7` / `G34` (repository/worktree/branch cleanup — stays on the parallel no-code track).
- `G30` M5 solute CLI wiring (deferred; `solute_fortran_compat::deck_reader` stays separate).
- `G29` / `G35` cross-physics combinations (hysteresis + solute/heat/vapor/dual-porosity, dual-porosity + solute/heat/vapor/hysteresis) and dual-permeability (`iModel=6`) — all must be rejected with typed errors per ADR 0021.
- `G36` (remaining vapor water-flux boundary pairs), `G10` (Robin refinement), and deferred pool (`G22.5`, `G22.6`, `G23`, `G9`, `G31`).

**Verbatim user constraints:**
- `plan wave for all of [G27] / [G30] / [G29] / [G35] for the next coding plan (via plan-wave).`

---

## Decision Log

| ID | Date | Decision | Rationale |
|---|---|---|---|
| D-1 | 2026-12-10 | Single unified `EXECUTION_PLAN_35.md` covering G27, G30, G29, and G35. | User selected single mega-plan (Q1: B). |
| D-2 | 2026-12-10 | Keep `hydrus-core` filesystem-free (`&str` parsers); add workspace member `crates/hydrus-cli` with zero new external dependencies (`std::env::args`). | Preserves `public_contract_has_no_filesystem_surface` and complies with ADR 0011 (Q2: A). |
| D-3 | 2026-12-10 | `G30` supports M4 water and M6 met/vapor/energy-balance case directories, emitting deterministic JSON run summary + optional text profile/time-level tables, rejecting unsupported flags with typed errors. | Bounded M10 groundwork without pulling M5 solute into the same wave (Q3: A). |
| D-4 | 2026-12-10 | `G29` covers `iHyst=1,2,3` (`iKappa=±1`); `G35` covers `iDualPor=1,2`. Both are water-only and reject dual-permeability and cross-physics combinations with typed errors. | User selected broader water-only physics (Q4: B). |
| D-5 | 2026-12-10 | Interleave workstreams where file-disjoint: Waves 1–2 (`G27` + audits/contracts), Waves 3–5 (`G30` + `G29` kernels/fixtures), Waves 6–8 (`G29` solver/measurement/acceptance), Waves 9–12 (`G35` kernels/fixtures/solver/measurement/acceptance). | Maximizes parallelism while sequencing `water_state.rs` / `water_solver.rs` edits strictly (Q5: A). |
| D-6 | 2026-12-10 | Branch `feat/plan-35` off `main` (`f8f44a7`) with optional PR checkpoints after Wave 5 (`G27`+`G30`), Wave 8 (`G29`), and Wave 12 (`G35`). Max 4 concurrent workers in isolated worktrees; default model `flash` (escalate to `pro` on 2 consecutive failures); serial wave-end suites. | Balances incremental landing on `main` with low orchestration cost (Q6: A). |

---

## Recon Facts & Hazards

- **Baseline (`main` at `f8f44a7`):** `cargo test --workspace --no-fail-fast`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check` all green (verified 2026-12-10).
- **Key file sizes:** `water_solver.rs` (1,621 lines), `water_state.rs` (181 lines), `solute_fortran_compat/deck_reader.rs` (1,321 lines — reference pattern for `&str` parsing), `hydraulics/mod.rs` (92 lines), `reference/vapor_fortran/criteria.json` (612 lines).
- **Fortran reference sources (`src_reference/`):** `HYSTER.FOR` (23 KB), `INPUT.FOR` (61 KB), `MATERIAL.FOR` (26 KB), `WATFLOW.FOR` (45 KB), `HYDRUS.FOR` (42 KB), `OUTPUT.FOR` (49 KB).
- **Active ADRs to honor:** ADR 0003 (isolated/authenticated reference runs), ADR 0006 (per-field tolerances from source precision), ADR 0010 (source operation order & precision), ADR 0011 (no new dependencies without amendment), ADR 0021 (typed rejection of unsupported configurations).
- **Hazard — `water_state.rs` & `water_solver.rs` coupling:** Both `G29` and `G35` modify water state and solver rollback. They MUST NEVER run in the same wave (`G29` completes Wave 8 before `G35` touches `water_state.rs` in Wave 10).
- **Hazard — `criteria.json` hash pins:** 7 test files pin `CRITERIA_SHA256` for `reference/vapor_fortran/criteria.json`. Only task `35.2.1` may edit `reference/vapor_fortran/criteria.json` and those 7 pin constants.
- **Hazard — `hydrus-core` filesystem contract:** `crates/hydrus-core/tests/water_solver.rs` (`public_contract_has_no_filesystem_surface`) enforces no `std::fs` / `std::path` in `hydrus-core` public API. All filesystem I/O for `G30` belongs in `crates/hydrus-cli`.

---

## Wave & Dependency Table

| Wave | Task ID | Workstream | Title | Depends On | Files in Scope (Disjoint Within Wave) |
|---|---|---|---|---|---|
| 1 | `35.1.1` | G27 | Measure & propose met vapor discrimination entry | — | `planning/master/M6_VAPOR_G27_PROPOSAL.md` |
| 1 | `35.1.2` | G30 | Audit legacy deck formats & design `&str` parser + CLI contract | — | `planning/master/M10_DECK_CLI_CONTRACT.md` |
| 1 | `35.1.3` | G29 | Audit `HYSTER.FOR` / `MATERIAL.FOR` / `WATFLOW.FOR` for `iHyst=1,2,3` | — | `planning/master/M7_HYSTERESIS_AUDIT.md` |
| 1 | `35.1.4` | G35 | Audit `WATFLOW.FOR` / `MATERIAL.FOR` for `iDualPor=1,2` | — | `planning/master/M8_DUAL_POROSITY_AUDIT.md` |
| **Gate** | **D-9** | G27 | **User approves G27 discrimination entry for `criteria.json` v11** | `35.1.1` | — |
| 2 | `35.2.1` | G27 | Add G27 entry to `criteria.json` v11, rebind 7 pins, assert test | `35.1.1`, Gate D-9 | `reference/vapor_fortran/criteria.json`, 7 `vapor_*` test files |
| 2 | `35.2.2` | G29 | Author Hysteresis ADR (0025) & contract | `35.1.3` | `docs/decisions/0025-*.md`, `planning/master/M7_HYSTERESIS_CONTRACT.md` |
| 2 | `35.2.3` | G35 | Author Dual Porosity ADR (0026) & contract | `35.1.4` | `docs/decisions/0026-*.md`, `planning/master/M8_DUAL_POROSITY_CONTRACT.md` |
| 3 | `35.3.1` | G30 | Implement filesystem-free `&str` deck parsers in `hydrus-core/src/deck/` | `35.1.2` | `crates/hydrus-core/src/deck/*`, `crates/hydrus-core/src/lib.rs`, `crates/hydrus-core/tests/deck_parser.rs` |
| 3 | `35.3.2` | G29 | Build pinned Fortran hysteresis cases & fixtures (`iHyst=1,2,3`) | `35.2.2` | `tools/run_hysteresis_reference.py`, `tools/test_run_hysteresis_reference.py`, `reference/hysteresis_fortran/*` |
| 3 | `35.3.3` | G29 | Implement Lenhard/Kool-Parker hysteresis kernels in `hydraulics/hysteresis.rs` | `35.2.2` | `crates/hydrus-core/src/hydraulics/hysteresis.rs`, `crates/hydrus-core/src/hydraulics/mod.rs` |
| 4 | `35.4.1` | G30 | Add `crates/hydrus-cli` workspace member (runner, JSON summary, text tables) | `35.3.1` | `Cargo.toml`, `crates/hydrus-cli/*` |
| 5 | `35.5.1` | G30 | End-to-end CLI integration tests for M4 water & M6 met/vapor/enbal cases + docs | `35.4.1` | `crates/hydrus-cli/tests/*`, `planning/master/M10_DECK_CLI_ACCEPTANCE.md`, `README.md` |
| **Checkpoint** | **PR-A** | G27+G30 | *Optional PR checkpoint to land G27 + G30 on `main`* | `35.2.1`, `35.5.1` | — |
| 6 | `35.6.1` | G29 | Integrate rollback-safe hysteresis state into `water_state.rs` & `water_solver.rs` | `35.3.3` | `crates/hydrus-core/src/water_state.rs`, `crates/hydrus-core/src/water_solver.rs`, `crates/hydrus-core/src/error.rs` |
| 7 | `35.7.1` | G29 | Run hysteresis parity measurement & structural/rollback tests | `35.3.2`, `35.6.1` | `crates/hydrus-core/tests/hysteresis_parity.rs`, `planning/master/M7_HYSTERESIS_MEASUREMENT.md` |
| **Gate** | **H-1** | G29 | **User approves G29 hysteresis parity bounds** | `35.7.1` | — |
| 8 | `35.8.1` | G29 | Freeze `reference/hysteresis_fortran/criteria.json`, asserting tests, acceptance | `35.7.1`, Gate H-1 | `reference/hysteresis_fortran/criteria.json`, `crates/hydrus-core/tests/hysteresis_parity.rs`, `planning/master/M7_HYSTERESIS_ACCEPTANCE.md` |
| **Checkpoint** | **PR-B** | G29 | *Optional PR checkpoint to land G29 on `main`* | `35.8.1` | — |
| 9 | `35.9.1` | G35 | Build pinned Fortran dual-porosity cases & fixtures (`iDualPor=1,2`) | `35.2.3` | `tools/run_dual_porosity_reference.py`, `tools/test_run_dual_porosity_reference.py`, `reference/dual_porosity_fortran/*` |
| 9 | `35.9.2` | G35 | Implement dual-porosity transfer & retention kernels in `hydraulics/dual_porosity.rs` | `35.2.3` | `crates/hydrus-core/src/hydraulics/dual_porosity.rs`, `crates/hydrus-core/src/hydraulics/mod.rs` |
| 10 | `35.10.1` | G35 | Integrate rollback-safe immobile state & mass balance into `water_state.rs` & `water_solver.rs` | `35.9.2`, `35.8.1` | `crates/hydrus-core/src/water_state.rs`, `crates/hydrus-core/src/water_solver.rs`, `crates/hydrus-core/src/error.rs` |
| 11 | `35.11.1` | G35 | Run dual-porosity parity measurement & structural/rollback tests | `35.9.1`, `35.10.1` | `crates/hydrus-core/tests/dual_porosity_parity.rs`, `planning/master/M8_DUAL_POROSITY_MEASUREMENT.md` |
| **Gate** | **DP-1** | G35 | **User approves G35 dual-porosity parity bounds** | `35.11.1` | — |
| 12 | `35.12.1` | G35 | Freeze `reference/dual_porosity_fortran/criteria.json`, asserting tests, acceptance, update `GOALS.md` & `README.md` | `35.11.1`, Gate DP-1 | `reference/dual_porosity_fortran/criteria.json`, `crates/hydrus-core/tests/dual_porosity_parity.rs`, `planning/master/M8_DUAL_POROSITY_ACCEPTANCE.md`, `planning/GOALS.md`, `README.md`, `docs/decisions/README.md` |

---

## Task Specifications

### Wave 1

#### Task `35.1.1`: Measure & propose met vapor discrimination entry (G27)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** none
- **Files in scope:**
  - *Can create:* `planning/master/M6_VAPOR_G27_PROPOSAL.md`
  - *Temp/scratch:* `.development/35.1.1/`
- **Spec:** Inspect `reference/vapor_fortran/fixtures/vapor_met_bare_soil_on.json` and `reference/vapor_fortran/criteria.json` (v10). Quantify the nonzero vapor fields (`v_vapor`, `v_vap_term`, `con_vh`, `con_vt`, `vapor_content`) in `vapor_met_bare_soil_on` and draft a concrete Gate D-9 proposal for the new `checks.*` discrimination entry.
- **Constraints:** Read-only on `reference/` and `crates/`. Do not edit `criteria.json`.
- **Anchors:** `reference/vapor_fortran/criteria.json` (`checks`, `revision_note`); `crates/hydrus-core/tests/vapor_met_parity.rs`.
- **Acceptance:** `planning/master/M6_VAPOR_G27_PROPOSAL.md` exists with exact measured peaks, proposed threshold, and Gate D-9 decision table.

#### Task `35.1.2`: Audit legacy deck formats & design `&str` parser + CLI contract (G30)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** none
- **Files in scope:**
  - *Can create:* `planning/master/M10_DECK_CLI_CONTRACT.md`
  - *Temp/scratch:* `.development/35.1.2/`
- **Spec:** Audit `src_reference/INPUT.FOR`, existing M4/M6 case decks under `reference/vapor_fortran/cases/`, and `crates/hydrus-core/src/meteo/config.rs` + `solute_fortran_compat/deck_reader.rs`. Define the `&str` parser API in `hydrus-core::deck`, the `crates/hydrus-cli` CLI flags/subcommands (zero-dep `std::env::args`), JSON summary schema, optional text output tables, and typed rejection matrix for unsupported flags (D-2, D-3).
- **Constraints:** Planning-only; do not edit code.
- **Anchors:** `src_reference/INPUT.FOR`; `crates/hydrus-core/src/meteo/config.rs`; `crates/hydrus-core/src/solute_fortran_compat/deck_reader.rs`; `crates/hydrus-core/tests/support/vapor_met.rs`.
- **Acceptance:** `planning/master/M10_DECK_CLI_CONTRACT.md` covers all four input files, CLI interface, JSON schema, and typed rejections.

#### Task `35.1.3`: Audit `HYSTER.FOR` / `MATERIAL.FOR` / `WATFLOW.FOR` for `iHyst=1,2,3` (G29)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** none
- **Files in scope:**
  - *Can create:* `planning/master/M7_HYSTERESIS_AUDIT.md`
  - *Temp/scratch:* `.development/35.1.3/`
- **Spec:** Audit `src_reference/HYSTER.FOR`, `MATERIAL.FOR`, `WATFLOW.FOR`, and `HYDRUS.FOR` for `iHyst=1,2,3` and `iKappa=±1` (Kool-Parker / Lenhard, entrapped air, reversal detection, scanning-curve updates, call order relative to Picard iteration and step retry/rollback, and single-precision vs f64 behavior). Flag any suspected source defects for `docs/FORTRAN_SOURCE_DEFECTS.md` without fixing them.
- **Constraints:** Planning-only; cite exact `FILE.FOR:line` anchors for every formula and branch.
- **Anchors:** `src_reference/HYSTER.FOR`; `src_reference/WATFLOW.FOR` (`Hyster`, `iHyst`, `Kappa`); `src_reference/MATERIAL.FOR`.
- **Acceptance:** `planning/master/M7_HYSTERESIS_AUDIT.md` documents state variables, call order, reversal rules, and test-case requirements.

#### Task `35.1.4`: Audit `WATFLOW.FOR` / `MATERIAL.FOR` for `iDualPor=1,2` (G35)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** none
- **Files in scope:**
  - *Can create:* `planning/master/M8_DUAL_POROSITY_AUDIT.md`
  - *Temp/scratch:* `.development/35.1.4/`
- **Spec:** Audit `src_reference/WATFLOW.FOR`, `MATERIAL.FOR`, `HYDRUS.FOR`, and `OUTPUT.FOR` for `iDualPor=1,2` (mobile/immobile water content `ThNewIm`/`ThOldIm`, transfer term `Transfer`, `iModel=5` vs Durner `iModel=3` vs rejected dual-permeability `iModel=6`, mass-balance accounting, and step retry/rollback).
- **Constraints:** Planning-only; cite exact `FILE.FOR:line` anchors.
- **Anchors:** `src_reference/WATFLOW.FOR` (`lDualPor`, `Transfer`, `ThNewIm`); `src_reference/MATERIAL.FOR` (`iModel`).
- **Acceptance:** `planning/master/M8_DUAL_POROSITY_AUDIT.md` documents state variables, transfer equations, mass balance, and test-case requirements.

---

### Wave 2 (after Gate D-9)

#### Task `35.2.1`: Add G27 entry to `criteria.json` v11, rebind 7 pins, assert test
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.1.1`, Gate D-9
- **Files in scope:**
  - *Must edit:* `reference/vapor_fortran/criteria.json`, `crates/hydrus-core/tests/vapor_met_parity.rs`, `crates/hydrus-core/tests/vapor_fortran_parity.rs`, `crates/hydrus-core/tests/vapor_heat_boundary_parity.rs`, `crates/hydrus-core/tests/vapor_met_enbal_parity.rs`, `crates/hydrus-core/tests/vapor_met_tlevel_parity.rs`, `crates/hydrus-core/tests/vapor_nonuniform_parity.rs`, `crates/hydrus-core/tests/vapor_nonuniform_timestep_controller.rs`
- **Spec:** Add the Gate D-9 approved met vapor-discrimination entry to `reference/vapor_fortran/criteria.json` (bumping version to v11), update `CRITERIA_SHA256` in all 7 pin files (constant line only in the 6 non-met-parity files), and add the asserting test in `vapor_met_parity.rs`.
- **Constraints:** Never change any existing tolerance or fixture file.
- **Anchors:** `CRITERIA_SHA256` across `crates/hydrus-core/tests/vapor_*.rs`.
- **Acceptance:** `cargo test -p hydrus-core --release --test vapor_met_parity --test vapor_fortran_parity --test vapor_heat_boundary_parity --test vapor_met_enbal_parity --test vapor_met_tlevel_parity --test vapor_nonuniform_parity --test vapor_nonuniform_timestep_controller` passes 0 failed.

#### Task `35.2.2`: Author Hysteresis ADR (0025) & contract (G29)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.1.3`
- **Files in scope:**
  - *Can create:* `docs/decisions/0025-water-only-hysteresis-with-rollback-safe-reversal-state.md`, `planning/master/M7_HYSTERESIS_CONTRACT.md`
- **Spec:** Distill `35.1.3` into ADR 0025 (rollback-safe reversal state, precision/order, water-only scope per D-4) and `M7_HYSTERESIS_CONTRACT.md` (API types, `iHyst=1,2,3` equations, typed rejection list, fixture matrix).
- **Constraints:** Do not edit `docs/decisions/README.md` yet (deferred to Wave 12 to avoid Wave 2 collision with `35.2.3`).
- **Anchors:** `docs/decisions/0024-read-the-watflow-vtop-in-updateenergy.md`; `planning/master/M6_ENERGY_BALANCE_CONTRACT.md`.
- **Acceptance:** Both files exist and resolve all links cleanly.

#### Task `35.2.3`: Author Dual Porosity ADR (0026) & contract (G35)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.1.4`
- **Files in scope:**
  - *Can create:* `docs/decisions/0026-water-only-dual-porosity-with-immobile-storage-rollback.md`, `planning/master/M8_DUAL_POROSITY_CONTRACT.md`
- **Spec:** Distill `35.1.4` into ADR 0026 (mobile/immobile rollback, transfer formulation, distinct from Durner bimodal and rejected dual-permeability per D-4) and `M8_DUAL_POROSITY_CONTRACT.md`.
- **Constraints:** Do not edit `docs/decisions/README.md` yet (deferred to Wave 12).
- **Anchors:** `docs/decisions/0024-read-the-watflow-vtop-in-updateenergy.md`; `planning/master/M6_ENERGY_BALANCE_CONTRACT.md`.
- **Acceptance:** Both files exist and resolve all links cleanly.

---

### Wave 3

#### Task `35.3.1`: Implement filesystem-free `&str` deck parsers in `hydrus-core/src/deck/` (G30)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.1.2`
- **Files in scope:**
  - *Must edit:* `crates/hydrus-core/src/lib.rs`
  - *Can create:* `crates/hydrus-core/src/deck/mod.rs`, `crates/hydrus-core/src/deck/selector.rs`, `crates/hydrus-core/src/deck/profile.rs`, `crates/hydrus-core/src/deck/atmosph.rs`, `crates/hydrus-core/tests/deck_parser.rs`
- **Spec:** Implement `&str` parsers per `M10_DECK_CLI_CONTRACT.md` for `SELECTOR.IN`, `PROFILE.DAT`, and `ATMOSPH.IN`, reusing `meteo::config` for `Meteo.in`. Return typed errors for malformed or unsupported flags. Preserve `public_contract_has_no_filesystem_surface`.
- **Constraints:** Zero `std::fs` or `std::path` in `hydrus-core`. Zero new dependencies (ADR 0011).
- **Anchors:** `crates/hydrus-core/src/meteo/config.rs`; `crates/hydrus-core/tests/water_solver.rs` (`public_contract_has_no_filesystem_surface`).
- **Acceptance:** `cargo test -p hydrus-core --test deck_parser --test water_solver` passes.

#### Task `35.3.2`: Build pinned Fortran hysteresis cases & fixtures (`iHyst=1,2,3`) (G29)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.2.2`
- **Files in scope:**
  - *Can create:* `tools/run_hysteresis_reference.py`, `tools/test_run_hysteresis_reference.py`, `reference/hysteresis_fortran/*`
  - *Temp/scratch:* `.development/35.3.2/`
- **Spec:** Build a reference runner (pattern-matching `tools/run_vapor_reference.py`) and generate pinned Fortran drainage/imbibition reversal fixtures for `iHyst=1`, `iHyst=2`, and `iHyst=3` (`iKappa=-1` and `+1`) using the pinned reference executable (`hydrus-reference` SHA-256 verified per ADR 0003).
- **Constraints:** Preserve `src_reference/` and existing `reference/vapor_fortran/` untouched.
- **Anchors:** `tools/run_vapor_reference.py`; `reference/fortran_reference/README.md`.
- **Acceptance:** `python3 -m unittest tools.test_run_hysteresis_reference` passes and manifests verify executable SHA-256.

#### Task `35.3.3`: Implement Lenhard/Kool-Parker hysteresis kernels in `hydraulics/hysteresis.rs` (G29)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.2.2`
- **Files in scope:**
  - *Must edit:* `crates/hydrus-core/src/hydraulics/mod.rs`
  - *Can create:* `crates/hydrus-core/src/hydraulics/hysteresis.rs`
- **Spec:** Implement `iHyst=1,2,3` scanning curves, reversal detection, entrapped-air (`iHyst=3`) scaling, and unit tests matching `M7_HYSTERESIS_CONTRACT.md` and `HYSTER.FOR` source order (ADR 0010).
- **Constraints:** Do not edit `water_state.rs` or `water_solver.rs` in this task.
- **Anchors:** `crates/hydrus-core/src/hydraulics/van_genuchten.rs`; `crates/hydrus-core/src/hydraulics/mod.rs`.
- **Acceptance:** `cargo test -p hydrus-core --lib hydraulics::hysteresis` passes.

---

### Wave 4–5 (G30 Completion)

#### Task `35.4.1`: Add `crates/hydrus-cli` workspace member (G30)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.3.1`
- **Files in scope:**
  - *Must edit:* `Cargo.toml`
  - *Can create:* `crates/hydrus-cli/Cargo.toml`, `crates/hydrus-cli/src/main.rs`, `crates/hydrus-cli/src/runner.rs`, `crates/hydrus-cli/src/output.rs`
- **Spec:** Add `crates/hydrus-cli` depending only on `hydrus-core` (zero external crates, `std::env::args` per D-2). Read case directories, dispatch M4 water and M6 met/vapor/energy-balance runs, emit deterministic JSON summary + optional text profile/time-level tables, and exit nonzero with clear messages on typed rejections.
- **Constraints:** No new external dependencies in `Cargo.lock` (ADR 0011).
- **Anchors:** `Cargo.toml`; `crates/hydrus-core/tests/support/vapor_met.rs`.
- **Acceptance:** `cargo build -p hydrus-cli && cargo test -p hydrus-cli` passes.

#### Task `35.5.1`: End-to-end CLI integration tests & M10 acceptance (G30)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.4.1`
- **Files in scope:**
  - *Must edit:* `README.md`
  - *Can create:* `crates/hydrus-cli/tests/cli_e2e.rs`, `planning/master/M10_DECK_CLI_ACCEPTANCE.md`
- **Spec:** Add end-to-end CLI tests running committed M4 water cases and M6 met/vapor/energy-balance cases (`vapor_met_bare_soil_on`, `vapor_met_enbal_bare_soil_on`) plus negative tests for unsupported flags. Record acceptance in `M10_DECK_CLI_ACCEPTANCE.md` and update `README.md`.
- **Constraints:** Do not modify `reference/` fixtures.
- **Anchors:** `crates/hydrus-cli/src/main.rs`; `README.md`.
- **Acceptance:** `cargo test -p hydrus-cli --test cli_e2e` passes.

---

### Waves 6–8 (G29 Solver Integration, Measurement, Gate H-1, Acceptance)

#### Task `35.6.1`: Integrate rollback-safe hysteresis state into `water_state.rs` & `water_solver.rs` (G29)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.3.3`
- **Files in scope:**
  - *Must edit:* `crates/hydrus-core/src/water_state.rs`, `crates/hydrus-core/src/water_solver.rs`, `crates/hydrus-core/src/error.rs`
- **Spec:** Add optional hysteresis reversal state to `WaterState` (restored atomically on step retry/rollback), wire `iHyst=1,2,3` into `advance_water_step`, enforce zero inner-loop allocations, and reject cross-physics combinations with typed errors.
- **Constraints:** Non-hysteresis runs must remain bit-identical and allocation-free.
- **Anchors:** `crates/hydrus-core/src/water_state.rs`; `crates/hydrus-core/src/water_solver.rs`; `crates/hydrus-core/tests/allocation_contract.rs`.
- **Acceptance:** `cargo test -p hydrus-core --test water_solver --test water_transaction --test allocation_contract` passes.

#### Task `35.7.1`: Run hysteresis parity measurement & structural/rollback tests (G29)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.3.2`, `35.6.1`
- **Files in scope:**
  - *Can create:* `crates/hydrus-core/tests/hysteresis_parity.rs`, `planning/master/M7_HYSTERESIS_MEASUREMENT.md`
  - *Temp/scratch:* `.development/35.7.1/`
- **Spec:** Add structural, rollback, and `#[ignore]`d parity-measurement tests comparing Rust against `reference/hysteresis_fortran/` fixtures (`iHyst=1,2,3`). Write `M7_HYSTERESIS_MEASUREMENT.md` with measured errors and Gate H-1 bound options.
- **Constraints:** Measure only; do not invent or freeze bounds before Gate H-1.
- **Anchors:** `crates/hydrus-core/tests/vapor_met_enbal_parity.rs`; `planning/master/M6_ENERGY_BALANCE_MEASUREMENT.md`.
- **Acceptance:** `cargo test -p hydrus-core --release --test hysteresis_parity` passes structural tests and measurement report is complete.

#### Task `35.8.1`: Freeze hysteresis criteria, asserting tests & acceptance (G29)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.7.1`, Gate H-1
- **Files in scope:**
  - *Must edit:* `crates/hydrus-core/tests/hysteresis_parity.rs`
  - *Can create:* `reference/hysteresis_fortran/criteria.json`, `planning/master/M7_HYSTERESIS_ACCEPTANCE.md`
- **Spec:** Freeze Gate H-1 approved bounds in `reference/hysteresis_fortran/criteria.json`, pin its SHA-256 in `hysteresis_parity.rs`, enable asserting parity tests, and write `M7_HYSTERESIS_ACCEPTANCE.md`.
- **Constraints:** Bounds must match Gate H-1 verbatim.
- **Anchors:** `reference/vapor_fortran/criteria.json`; `planning/master/M6_ENERGY_BALANCE_ACCEPTANCE.md`.
- **Acceptance:** `cargo test -p hydrus-core --release --test hysteresis_parity` passes all asserting tests.

---

### Waves 9–12 (G35 Dual Porosity)

#### Task `35.9.1`: Build pinned Fortran dual-porosity cases & fixtures (`iDualPor=1,2`) (G35)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.2.3`
- **Files in scope:**
  - *Can create:* `tools/run_dual_porosity_reference.py`, `tools/test_run_dual_porosity_reference.py`, `reference/dual_porosity_fortran/*`
  - *Temp/scratch:* `.development/35.9.1/`
- **Spec:** Build a reference runner and generate pinned Fortran dual-porosity fixtures for `iDualPor=1` (water-content transfer) and `iDualPor=2` (head-based transfer) using the verified `hydrus-reference` binary (ADR 0003).
- **Constraints:** Preserve `src_reference/` and existing `reference/` directories untouched.
- **Anchors:** `tools/run_hysteresis_reference.py`; `reference/fortran_reference/README.md`.
- **Acceptance:** `python3 -m unittest tools.test_run_dual_porosity_reference` passes.

#### Task `35.9.2`: Implement dual-porosity transfer & retention kernels in `hydraulics/dual_porosity.rs` (G35)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.2.3`
- **Files in scope:**
  - *Must edit:* `crates/hydrus-core/src/hydraulics/mod.rs`
  - *Can create:* `crates/hydrus-core/src/hydraulics/dual_porosity.rs`
- **Spec:** Implement `iDualPor=1,2` mobile/immobile transfer and retention kernels per `M8_DUAL_POROSITY_CONTRACT.md` (distinct from Durner bimodal; reject dual-permeability) with unit tests.
- **Constraints:** Do not edit `water_state.rs` or `water_solver.rs` in this task.
- **Anchors:** `crates/hydrus-core/src/hydraulics/van_genuchten.rs`; `crates/hydrus-core/src/hydraulics/mod.rs`.
- **Acceptance:** `cargo test -p hydrus-core --lib hydraulics::dual_porosity` passes.

#### Task `35.10.1`: Integrate rollback-safe immobile state & mass balance into `water_state.rs` & `water_solver.rs` (G35)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.9.2`, `35.8.1`
- **Files in scope:**
  - *Must edit:* `crates/hydrus-core/src/water_state.rs`, `crates/hydrus-core/src/water_solver.rs`, `crates/hydrus-core/src/error.rs`
- **Spec:** Add optional immobile-domain state (`theta_immobile`, transfer flux) to `WaterState` with atomic rollback, wire `iDualPor=1,2` into `advance_water_step` and mass-balance tracking, enforce zero inner-loop allocations, and reject hysteresis+dual-porosity and cross-physics combinations with typed errors.
- **Constraints:** Single-domain and hysteresis runs must remain bit-identical and allocation-free.
- **Anchors:** `crates/hydrus-core/src/water_state.rs`; `crates/hydrus-core/src/water_solver.rs`; `crates/hydrus-core/tests/allocation_contract.rs`.
- **Acceptance:** `cargo test -p hydrus-core --test water_solver --test water_transaction --test allocation_contract --test hysteresis_parity` passes.

#### Task `35.11.1`: Run dual-porosity parity measurement & structural/rollback tests (G35)
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.9.1`, `35.10.1`
- **Files in scope:**
  - *Can create:* `crates/hydrus-core/tests/dual_porosity_parity.rs`, `planning/master/M8_DUAL_POROSITY_MEASUREMENT.md`
  - *Temp/scratch:* `.development/35.11.1/`
- **Spec:** Add structural, rollback, mass-balance, and `#[ignore]`d parity-measurement tests comparing Rust against `reference/dual_porosity_fortran/` fixtures (`iDualPor=1,2`). Write `M8_DUAL_POROSITY_MEASUREMENT.md` with measured errors and Gate DP-1 bound options.
- **Constraints:** Measure only; do not invent or freeze bounds before Gate DP-1.
- **Anchors:** `crates/hydrus-core/tests/hysteresis_parity.rs`; `planning/master/M7_HYSTERESIS_MEASUREMENT.md`.
- **Acceptance:** `cargo test -p hydrus-core --release --test dual_porosity_parity` passes structural tests and measurement report is complete.

#### Task `35.12.1`: Freeze dual-porosity criteria, asserting tests, acceptance & close G27/G30/G29/G35
- **Repo:** `/home/andrew/AI/hyd.rs`
- **Depends on:** `35.11.1`, Gate DP-1
- **Files in scope:**
  - *Must edit:* `crates/hydrus-core/tests/dual_porosity_parity.rs`, `planning/GOALS.md`, `README.md`, `docs/decisions/README.md`
  - *Can create:* `reference/dual_porosity_fortran/criteria.json`, `planning/master/M8_DUAL_POROSITY_ACCEPTANCE.md`
- **Spec:** Freeze Gate DP-1 approved bounds in `reference/dual_porosity_fortran/criteria.json`, pin its SHA-256 in `dual_porosity_parity.rs`, enable asserting parity tests, write `M8_DUAL_POROSITY_ACCEPTANCE.md`, register ADRs 0025 and 0026 in `docs/decisions/README.md`, and mark G27, G30, G29, and G35 complete in `planning/GOALS.md` and `README.md`.
- **Constraints:** Bounds must match Gate DP-1 verbatim.
- **Anchors:** `planning/GOALS.md`; `docs/decisions/README.md`; `README.md`.
- **Acceptance:** `cargo test -p hydrus-core --release --test dual_porosity_parity` passes and all relative links in updated docs resolve.

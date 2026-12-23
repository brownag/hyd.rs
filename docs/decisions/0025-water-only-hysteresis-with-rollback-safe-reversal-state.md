---
id: "0025"
title: "Water-only hysteresis with rollback-safe reversal state"
status: "Accepted"
date: 2026-12-10
authors:
  - "Andrew G. Brown"
supersedes: null
superseded_by: null
source_context: "planning/EXECUTION_PLAN_35.md D-4 (task 35.2.2); planning/master/M7_HYSTERESIS_AUDIT.md; planning/master/M7_HYSTERESIS_CONTRACT.md"
---

# 25. Water-only hysteresis with rollback-safe reversal state

## Context and Problem Statement

Goal G29 (M7) adds soil-water retention and conductivity hysteresis (`iHyst = 1, 2, 3`, `IKappa = ±1`) to `hydrus-core`. As documented in `planning/master/M7_HYSTERESIS_AUDIT.md`, the pinned Fortran (`src_reference/`) implements two separate hysteresis engines under `iModel = 0`:

1. **Kool & Parker (`iHyst = 1, 2`)** in `WATFLOW.FOR:SetMat` (`:469-475, 549-558`) and `WATFLOW.FOR:Hyster` (`:778-842`), where `iHyst = 1` scales retention only (`AKW = 1`, `AKS = 1`, `ConR = 0`) and `iHyst = 2` scales both retention and conductivity. `Hyster` runs at `Iter == 2` (`WATFLOW.FOR:70-73`) and mutates nodal reversal state (`Kappa`, `KappaO`, `AThS`, `ThRR`, `AKS`, `ConR`). On a step retry (`dt/3`, `WATFLOW.FOR:136-141`), Fortran restores `Kappa(i) = KappaO(i)` (`:137`) **without restoring `AThS`, `ThRR`, `AKS`, or `ConR`**, and overwrites `ConO` at `Iter == 0` (`:558`).
2. **Lenhard (`iHyst = 3`)** in `HYSTER.FOR` (`Hyst`, `HysterIni`, `PATH`, `HAWPATH`, `DRAIN`, `DRY`, `WET`, `UPDATEHYST`), which bypasses `SetMat` and `Hyster` (`WATFLOW.FOR:63-77, 164-166`). Trial evaluations (`iKod = 2`) read `common /glob/` without mutating the 7-path scanning stack or entrapped-air state (`RHSW`, `RASW`, `RSWAW`, `SARW`, `JJH`, `IPSW`, `MPSW`), committing only in `UpdateHyst` (`iKod = 3`) after Picard convergence.

Rust's transactional water solver (`crates/hydrus-core/src/water_state.rs`, `water_solver.rs`) guarantees atomic rollback on step retries and failures (`NonConverged`) with zero inner-loop heap allocations (`tests/water_transaction.rs`, `tests/allocation_contract.rs`). Before writing hysteresis kernels and solver wiring, three architectural choices must be fixed: (1) physics scope and cross-physics rejection, (2) rollback semantics for `iHyst = 1, 2` vs `iHyst = 3`, and (3) arithmetic precision and Picard call order.

## Decision Drivers

- **Water-only scope (Plan 35 D-4):** G29 covers water-only hysteresis (`iHyst = 1, 2, 3`, `iKappa = ±1`, `iModel = 0`). Cross-physics combinations (solute, heat, vapor, meteo, dual porosity) and dual permeability (`iModel = 6` / `8`) are out of scope and must fail with typed errors rather than running silently (ADR 0021).
- **Transactional solver invariant:** `WaterState` and `WaterWorkspace::snapshot`/`restore` must guarantee that retried or failed steps never leave partial mutations in accepted or reversal state, and non-hysteretic (`iHyst = 0`) runs remain bit-identical and allocation-free.
- **Source operation order (ADR 0010):** `hydrus-core`'s `van_genuchten.rs` and `water_solver.rs` operate analytically in `f64`, while preserving Fortran's Picard call order (`Iter == 2` reversal, `Iter >= 3` exit gate, `0.1 * hTemp + 0.9 * hNew` vs `hNew` evaluation points, and `iKod = 1, 2, 3` commit timing). Parity tolerances against pinned Fortran fixtures are set only after empirical measurement (ADR 0006, Gate H-1).
- **No new dependencies (ADR 0011):** All hysteresis kernels and state live in `hydrus-core` with zero external crates.

## Considered Options

1. **Water-only scope, atomic rollback of all reversal state, and analytical `f64` kernels in Fortran call order (chosen).** Rejects cross-physics and non-van-Genuchten modes with typed errors; snapshots/restores all `iHyst = 1, 2` and `iHyst = 3` reversal state atomically in `WaterWorkspace`; evaluates `iHyst = 1, 2, 3` analytically in `f64` using Fortran's exact step/Picard call order.
2. **Literal reproduction of Fortran `WATFLOW.FOR:137` partial rollback.** Rejected. Leaving `AThS`, `ThRR`, `AKS`, and `ConR` un-restored across `dt/3` retries or `NonConverged` failures violates `WaterState`'s transactional rollback contract and corrupts subsequent steps when a retry or aborted attempt occurs.
3. **Allow cross-physics hysteresis or force `f32`/table-lookup parity.** Rejected. Cross-physics combinations are deferred out of Plan 35 (D-4), and `water_solver.rs` already evaluates analytical `VanGenuchtenModel` in `f64` (`f32`-vs-`f64` deltas are measured in `35.7.1` before Gate H-1).

## Decision Outcome

Chosen option: 1.

- **Water-only scope and typed rejections (Plan 35 D-4).** Hysteresis supports `iHyst = 1, 2, 3` and `IKappa ∈ {-1, +1}` strictly on single-domain, water-only `iModel = 0` (van Genuchten) configurations. All cross-physics combinations (`lChem`, `lTemp`, `lVapor`, `lMeteo`, `iDualPor > 0`), dual-permeability (`iModel = 6` or `8`), non-van-Genuchten `iModel != 0`, invalid `iHyst`, and invalid `IKappa` are rejected with typed `WaterStepError` / `HydraulicError` values per `planning/master/M7_HYSTERESIS_CONTRACT.md` (`## Typed Rejections`).
- **Atomic rollback-safe reversal state.**
  - `WaterState` carries an optional `HysteresisState` (pre-sized to `node_count >= 3`, supporting arbitrary `node_count >= 3` without Fortran's static `1001`-node array limit). `WaterWorkspace` preallocates matching snapshot and trial hysteresis buffers at workspace initialization so `advance_water_step` performs zero inner-loop allocations.
  - For `iHyst = 1, 2`, `WaterWorkspace::snapshot` / `restore` saves and restores **all** reversal fields (`kappa`, `kappa_old`, `a_th_s`, `th_rr`, `a_ks`, `con_r`, `con_o`) atomically on every `dt` retry and on `NonConverged` failure, rather than reproducing Fortran's partial-rollback defect (`WATFLOW.FOR:137`).
  - For `iHyst = 3`, Picard iterations (`iKod = 2`) evaluate read-only against the accepted `tOld` state (`rhsw`, `rasw`, `rswaw`, `sarw`, `jjh`, `ipsw`, `mpsw`) and commit `UpdateHyst` (`iKod = 3`) only upon step acceptance. Retries and failed steps leave `HysteresisState` untouched.
- **Analytical `f64` evaluation and Fortran call order.**
  - Kernels in `crates/hydrus-core/src/hydraulics/hysteresis.rs` evaluate `iHyst = 1, 2, 3` analytically in `f64` (consistent with `van_genuchten.rs` and `water_solver.rs`), without `GenMat` `f32` table interpolation or `sngl` casts; any `f32`-vs-`f64` parity deltas against the pinned Fortran binary are measured in task `35.7.1` before Gate H-1.
  - Picard sequencing follows `WATFLOW.FOR`: minimum 3 Picard iterations (`Iter >= 3`, `WATFLOW.FOR:128`) for all `iHyst > 0`; `iHyst = 1, 2` evaluates `SetMat` on `0.1 * min(h_sat, h_temp) + 0.9 * min(h_sat, h_new)` before running `Hyster` at `Iter == 2` (`WATFLOW.FOR:64-73`) and applies `ThNew += Cap * (hNew - hTemp)` at convergence (`:153-155`); `iHyst = 3` evaluates `Hyst(..., iKod = 2)` at `hNew` directly (with `PHSW = -hOld`) and overwrites `ThNew = SW * QsD` via `iKod = 3` at convergence (`:164-166`).
- **Bit-identical non-hysteretic path.** When `WaterState` has no hysteresis state (`iHyst = 0`), `advance_water_step` executes the pre-existing single-domain path unchanged, preserving bit-identical output and zero allocations.

## Consequences

- **Positive:** Step retries and `NonConverged` failures are strictly atomic across all three hysteresis modes (`iHyst = 1, 2, 3`), eliminating `WATFLOW.FOR:137` state corruption on retry.
- **Positive:** Non-hysteretic water simulations and all existing M4/M6 tests are unaffected in numerics, memory, and call signatures.
- **Negative / Divergence on retry paths:** On a step where `iHyst = 1, 2` hits `MaxIt` and retries with `dt/3` after an `Iter == 2` reversal, Rust will match physically consistent atomic rollback rather than Fortran's `WATFLOW.FOR:137` partial-rollback defect. Any Fortran-vs-Rust comparison case that intentionally triggers `Iter == 2` reversal followed by `MaxIt` failure will document this divergence explicitly (`M7_HYSTERESIS_CONTRACT.md`, `## Precision, Order, and Suspected Source Defects`).
- **Deferred:** Cross-physics hysteresis (hysteretic solute/heat/vapor/dual-porosity) and `f32`-table compatibility remain out of scope until a future goal lifts the D-4 boundary.

## Validation & Compliance

- Plan record: `planning/EXECUTION_PLAN_35.md` (D-4, D-5; Tasks `35.2.2`, `35.3.2`, `35.3.3`, `35.6.1`, `35.7.1`, `35.8.1`).
- Source audit: `planning/master/M7_HYSTERESIS_AUDIT.md` (checked against `src_reference/HYSTER.FOR`, `WATFLOW.FOR`, `INPUT.FOR`, `HYDRUS.FOR`, `MATERIAL.FOR`, `OUTPUT.FOR`).
- Contract: `planning/master/M7_HYSTERESIS_CONTRACT.md`.
- Evidence: structural/rollback tests and parity measurement in `35.7.1`, followed by user-approved Gate H-1 bounds and `reference/hysteresis_fortran/criteria.json` freeze in `35.8.1`.
- No supersession. Existing ADRs 0001–0024 remain unchanged.

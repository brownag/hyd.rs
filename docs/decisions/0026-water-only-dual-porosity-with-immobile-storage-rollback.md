---
id: "0026"
title: "Water-Only Dual Porosity with Immobile Storage Rollback"
status: "Accepted"
date: 2026-12-10
authors:
  - "Andrew G. Brown"
supersedes: null
superseded_by: null
source_context: "planning/EXECUTION_PLAN_35.md D-4, D-5 (task 35.2.3); planning/master/M8_DUAL_POROSITY_AUDIT.md"
---

# 26. Water-Only Dual Porosity with Immobile Storage Rollback

## Context and Problem Statement

Milestone G35 (M8) adds water-only mobile/immobile dual-porosity flow (`iDualPor=1,2`) to `hydrus-core`'s transactional water solver ([water_state.rs](../../crates/hydrus-core/src/water_state.rs), [water_solver.rs](../../crates/hydrus-core/src/water_solver.rs), and [hydraulics/mod.rs](../../crates/hydrus-core/src/hydraulics/mod.rs)).

The source audit ([M8_DUAL_POROSITY_AUDIT.md](../../planning/master/M8_DUAL_POROSITY_AUDIT.md)) reconciled the shorthand in [EXECUTION_PLAN_35.md](../../planning/EXECUTION_PLAN_35.md) against the exact integer selectors in `src_reference/INPUT.FOR:551-568,611-624` and `src_reference/MATERIAL.FOR:3-9`:

- **`iModel=6` -> `iModel=0, iDualPor=1`** (`NPar=9`): mobile van Genuchten-Mualem Richards domain coupled to an immobile storage domain via first-order water-content-driven transfer.
- **`iModel=7` -> `iModel=0, iDualPor=2`** (`NPar=11`): mobile van Genuchten-Mualem Richards domain coupled to an immobile storage domain via pressure-head-driven transfer using immobile `FH`/`FK`.
- **`iModel=5` (`iDualPor=0`)**: Durner bimodal retention and conductivity (`NPar=9`), a single water domain with one `hNew`/`ThNew` field and no immobile storage or `DualPor` exchange.
- **`iModel=3` (`iDualPor=0`)**: van Genuchten with a 2 cm air-entry head (`NPar=6`).
- **`iModel=8`**: dual-permeability (two interacting flow domains), unconditionally rejected in `MatIn` (`INPUT.FOR:562-568`).

In the pinned Fortran (`WATFLOW.FOR:42-48,1027-1075`), `subroutine DualPor` evaluates `SinkIm`, `ThNewIm`, and `WTransf` in single-precision `REAL*4` (`f32`), except inside `FH` and `FK` (`MATERIAL.FOR:18,352`) which widen to `f64`, apply `Ks = amax1(Par(5), 1.e-37)` (`MATERIAL.FOR:28`), and narrow back via `sngl()` (`as f32`). Three source quirks affect retry and balance behavior:

1. **Retry skip (Q-1, `WATFLOW.FOR:43-48,136-149`):** `DualPor` runs once before `11 continue`, so `goto 11` `dt/3` retries reuse `SinkIm` and `ThNewIm` computed at `dt_init`, causing a $(\Delta t_{\mathrm{init}} - \Delta t_{\mathrm{retry}}) \sum_i w_i \mathrm{SinkIm}_i$ mobile/immobile storage discrepancy.
2. **Lower boundary omission (Q-2, `OUTPUT.FOR:36-38`; `WATFLOW.FOR:377-378` vs `:223`):** `Reset` subtracts `SinkIm(1)*dx` from `PB` and `TLInf` `vT` / `Shift` `vTop` include `-SinkIm(N)*dx/2.`, whereas `TLInf` `vB` and `Shift` `vBot` omit `+SinkIm(1)*dx1/2.`.
3. **Unclamped negative `iDualPor=2` rate vs `QrIm` floor (Q-3, `WATFLOW.FOR:1062-1068`):** `TrMaxIm = -(ths(M) - ThOld(i))/dt` guards mobile oversaturation only, while line `:1068` clamps `ThNewIm` to `QrIm` (`ParD(7,M)`).

Meanwhile, `hydrus-core` already provides a transactional `WaterState`/`WaterWorkspace` snapshot-and-restore contract (`water_state.rs:155-173`, `water_solver.rs:698-782`) with zero inner-loop heap allocations, and keeps a separate solute-compat `DualPor` port in [dual_domain.rs](../../crates/hydrus-core/src/solute_fortran_compat/dual_domain.rs).

## Decision Drivers

- **Water-only scope and typed rejections (D-4, [ADR 0021](0021-couple-heat-transport-one-way-after-the-accepted-water-step-and-reject-unsupported-heat-configurations.md)):** Accept only water-only `iDualPor=1,2`; reject Durner `iModel=5`, dual-permeability `iModel=8`, and all cross-physics combinations with typed errors.
- **Source operation order and precision ([ADR 0010](0010-preserve-source-operation-order-and-precision.md), [ADR 0015](0015-keep-precision-faithful-hydraulic-ports-in-compat-kernels.md)):** Preserve `DualPor`'s `f32`/`f64` operation order and `1.e-37` `Ks` floor in the new hydraulic kernel, while leaving `solute_fortran_compat/dual_domain.rs` untouched.
- **Transactional rollback and zero-allocation invariant:** Failed trials and `WaterStepError::NonConverged` must leave `WaterState` (including immobile water content and accounting) bit-identical to pre-step state, with zero inner-loop heap allocations and zero regression on `iDualPor=0` single-domain and `iHyst>0` hysteresis runs.
- **Total-system mass conservation:** Mobile + immobile storage change minus net external boundary flux and root sink must close consistently across accepted and retried steps.

## Considered Options

1. **Opt-in immobile state with atomic `WaterWorkspace` rollback, per-trial `DualPor` evaluation, verbatim `DualPor` math, and consistent lower-boundary flux (chosen).**
2. **Reproduce Fortran's `goto 11` frozen-`dt_init` quirk across `dt/3` retries.** Rejected: freezing `SinkIm`/`ThNewIm` at `dt_init` across retries violates mobile/immobile mass conservation and breaks clean `WaterWorkspace` per-trial statelessness.
3. **Expose Durner `iModel=5`, `iDualPor=1,2`, and `iModel=8` through a single `HydraulicModel` abstraction without immobile storage.** Rejected: Durner (`iModel=5`) is a single-domain retention curve (`iDualPor=0`), whereas `iDualPor=1,2` require separate immobile state and exchange terms, and `iModel=8` is explicitly out of scope per D-4.

## Decision Outcome

Chosen option: 1.

1. **Distinct model taxonomy and typed rejection.** Single-domain van Genuchten (`HydraulicModelSelector::VanGenuchten`, `iModel=0, iDualPor=0`) stays distinct from dual-porosity mobile/immobile modes (`iDualPor=1,2`). Durner bimodal (`iModel=5`), dual-permeability (`iModel=8`), other unsupported selectors (`1..4, 9, <0, >9`), and any cross-physics combination with `iDualPor > 0` (`iHyst > 0`, heat, vapor, surface energy balance, solute on the public `WaterState` API, density, centrifugal, temperature dependence, `TauW > 0`) are rejected with typed errors (`HydraulicError` / `WaterStepError`).
2. **Opt-in `WaterState` and atomic `WaterWorkspace` rollback.** Existing `WaterState::new` and `WaterWorkspace::new` signatures stay unchanged so `iDualPor=0` single-domain and hysteresis callers incur zero memory or code-path changes. Opt-in dual-porosity constructors and accessors add optional `theta_immobile` storage on `WaterState` and preallocated fixed-size scratch and snapshot buffers (`snapshot_immobile`, `trial_immobile_water`, `trial_immobile_sink`) on `WaterWorkspace`. `WaterWorkspace::snapshot` and `WaterWorkspace::restore` save and restore `theta_immobile` atomically on every retry and on `NonConverged`.
3. **Per-trial `DualPor` evaluation on `dt` retries.** `solve_trial` evaluates `DualPor` once at the start of each `dt` trial from the snapshotted accepted mobile `water_contents` and `theta_immobile` using the trial's `timestep` (and entry `trial_heads` / `hCritA` for `iDualPor=2`). When `retries == 0`, this matches `WATFLOW.FOR:43-46` before `Iter=0`; when `retries > 0`, recomputing `DualPor` for the reduced `dt` maintains mobile+immobile mass conservation across retries. Case `DP-7` measures any retry divergence against Fortran at Gate DP-1.
4. **Verbatim `DualPor` kernel precision and clamps.** The `hydraulics/dual_porosity.rs` kernel evaluates `DualPor` in `f32` (`DefaultReal`), widening to `f64` inside `FH`/`FK` (`MATERIAL.FOR:18,352`) with `Ks = max(ParD(11,M), 1e-37)` (`MATERIAL.FOR:28`) and narrowing via `as f32` (`sngl`), preserving Fortran's `TrMaxIm` clamps (including Q-3), `ThNewIm` `[QrIm, QsIm]` clamp, `hCritA` top-node shutoff (Q-4), and `WTransf` trapezoidal integral.
5. **Consistent lower-boundary flux and total-system water balance.** `SinkIm` couples into `workspace.trial_sink` in `Reset` and atmospheric `Shift`, while `LowerBoundaryMode::prepare_step` retains `hydrus-core`'s consistent lower-boundary flux (not reintroducing Q-2's missing `+SinkIm(1)*dx1/2.` in `TLInf` `vB`). `WaterBalance` reports mobile + immobile storage change so internal exchange cancels in total-system conservation.
6. **Defect triage and compat isolation.** Quirks Q-1 through Q-6 from the audit are documented in [M8_DUAL_POROSITY_CONTRACT.md](../../planning/master/M8_DUAL_POROSITY_CONTRACT.md) for [FORTRAN_SOURCE_DEFECTS.md](../FORTRAN_SOURCE_DEFECTS.md) triage. [dual_domain.rs](../../crates/hydrus-core/src/solute_fortran_compat/dual_domain.rs) remains untouched.

## Consequences

- **Non-dual-porosity invariance:** Single-domain (`iDualPor=0`) and hysteresis (`iHyst>0`) steps remain bit-identical and allocation-free.
- **Retry parity delta (`DP-7`):** On steps where Fortran executes `goto 11` (`retries > 0`), `hydrus-core`'s per-trial `DualPor` evaluation preserves mass balance rather than reproducing Fortran's Q-1 leak; Gate DP-1 reviews the measured difference in task `35.11.1`.
- **Lower-flux parity delta (`Q-2`):** If `SinkIm(1) != 0` under a Dirichlet bottom boundary, `WaterStepReport.face_fluxes[0]` and `WaterBalance` include `SinkIm(1)` consistently with `Reset`, differing from Fortran's `TLInf` `vB` by `SinkIm(1)*dx1/2.`.
- **Contract host:** [M8_DUAL_POROSITY_CONTRACT.md](../../planning/master/M8_DUAL_POROSITY_CONTRACT.md) specifies the complete API signatures, parameter validation, typed rejection matrix, equations, and `DP-1..DP-7` fixture plan for Waves 9–12 (`35.9.1`–`35.12.1`).

## Validation & Compliance

- Plan record: [EXECUTION_PLAN_35.md](../../planning/EXECUTION_PLAN_35.md) D-4, D-5, and task `35.2.3`.
- Audit: [M8_DUAL_POROSITY_AUDIT.md](../../planning/master/M8_DUAL_POROSITY_AUDIT.md); source anchors `src_reference/INPUT.FOR:472-568,610-668,790-809`, `src_reference/MATERIAL.FOR:3-9,18-79,169-186,350-406`, `src_reference/WATFLOW.FOR:42-48,136-149,200-303,377-427,1027-1126`, and `src_reference/OUTPUT.FOR:31-38,81-83,137-151,426-445,547-552,643-660`.
- Evidence: Waves 9–12 reference fixtures (`35.9.1`), kernel unit tests (`35.9.2`), solver rollback/allocation/mass-balance tests (`35.10.1`), parity measurement (`35.11.1`), and Gate DP-1 criteria freeze (`35.12.1`).
- No supersession.

# Project Goals (`planning/GOALS.md`)

Last Updated: 2026-12-23
Source State: [STATE_35.md](STATE_35.md) (plan [EXECUTION_PLAN_35.md](EXECUTION_PLAN_35.md))

Magic Wand refresh (2026-11-24, user-approved): ranking criteria unchanged (retire Fortran risk early, land on main soon, minimize gate load). Circle is one root goal plus an orthogonal no-code cleanup track. G24 is complete (PR #1, `3f328fc`). New candidates: G28 (Picard switching deviation, folded into G26), G29 (hysteresis, roadmap M7) and G30 (input deck and CLI, roadmap M10).

Magic Wand refresh (2026-11-24, second, user-approved): ranking criteria unchanged. G26 and G28 are complete (orchestration 32). G25 is circled. G32 (merge `feat/met-run-path` to `main`) is new and is G25's step 0. G25 -> G20 is now hard: `UpdateEnergy` reads `vTop` directly (`TIME.FOR:1166-1195`), and Rust's head-mode top flux is the 0.0 fallback. G30 moves to the Independent Backlog, because nothing on the list waits on it.

Magic Wand refresh (2026-12-07, user-approved): ranking criteria unchanged. G32 is complete (PR #2, `d1a2a18`, which carried orchestrations 32 and 33). G20 is circled. A no-code track runs beside it: G33 (README rewrite), then G22.2-C7 with G34 folded in (local branch and worktree cleanup). New candidates: G33, G34, G35 (dual porosity, roadmap M8, previously untracked) and G36 (accepted but unimplemented vapor water-flux forms). Upstream reporting of source defects was considered and pruned.

Magic Wand refresh (2026-12-10, user-approved): ranking criteria unchanged (retire Fortran risk early, land on `main` soon, minimize gate load). G20 (orchestration 34) and G38 (PR #3 merge of `feat/energy-balance`, `aa8c6ca`) are complete. New candidate G39 (fix the pre-existing `allocation_contract` counting-allocator flake logged in `STATE_34.md`) is circled for its zero-gate, workspace-wide stability leverage. G22.2-C7 (with G34 folded in, including `feat/energy-balance` cleanup) remains the parallel no-code track.

Dependency graph (2026-12-10): `G39 -> [G27, G30, G29, G35, G36]` (soft; removes intermittent `cargo test --workspace` failures during orchestration waves). `G22.2-C7/G34`, `G27`, `G30`, `G29`, `G35`, `G36`, and `G10` have no open hard dependencies.

Orchestration 35 closeout (2026-12-11): **G27**, **G30**, **G29**, and **G35** are marked complete under [EXECUTION_PLAN_35.md](EXECUTION_PLAN_35.md) (see [STATE_35.md](STATE_35.md)). Merged to `main` via PR #4 (`a1ac0c8`, 2026-12-23).

Magic Wand refresh (2026-12-23, user-approved): ranking criteria unchanged (retire Fortran risk early, land on `main` soon, minimize gate load). **G22.2-C7 / G34** (repo cleanup: 100 stale worktrees, 116 non-`main` local branches, 1.5 GB `.development/29.4.1/runs/B`, 16 KB `.development/29.3.3/quarantine`) is complete. **G40** (wire M7 hysteresis and M8 dual-porosity into `hydrus-cli` & `hydrus-core::deck`, including `NMat > 1` layered profiles) is circled as the highest-leverage next wave (`G40 -> [G41, G42]`, zero new Fortran oracle runs).

## Circled Goal (Active)

- **[G40]** `hydrus-cli` and `hydrus-core::deck` support M7 hysteresis (`iHyst = 1, 2, 3`) and M8 dual-porosity (`iModel = 6, 7` / `iDualPor = 1, 2`, including `NMat > 1` layered profiles) case directories end to end, passing E2E tests against all 14 committed hysteresis and dual-porosity Fortran decks.
  - Why now: retires the remaining CLI/deck integration gap for M7 & M8 using already-committed Fortran fixtures (zero new oracle runs, minimal gate load), establishes multi-material CLI support for `G41`, and unblocks `G42`.
  - Exit criteria: `deck_parser` parses all 14 M7/M8 decks; `cargo test -p hydrus-cli` passes E2E tests for all 14 committed cases plus typed exit-code-5 cross-physics rejections; full workspace checks (`test`, `fmt`, `clippy`) green; `M10_DECK_CLI_ACCEPTANCE.md` updated.
  - First action: audit `crates/hydrus-core/src/deck/{selector.rs,profile.rs}` against all 14 committed M7/M8 decks to identify any missing parsed fields.

## Sequenced Goals (Dependency DAG)

- **[G41]** `hydrus-cli` supports M5 solute transport decks (`lChem = t`) and multi-material profiles (`NMat > 1`) via a unified preflight/runner path with E2E parity against committed solute fixtures.
  - Depends on: G40 (soft; shares `NMat > 1` layered-profile support and runner modularization).

- **[G42]** M10 release-readiness gate is complete: `hydrus-core` and `hydrus-cli` pass reproducible allocation/performance benchmarks (zero inner-loop allocations across M4/M7/M8), provenance/licensing notices are verified across all artifacts, and packaging/release docs are ready.
  - Depends on: G40.

## Independent Backlog

- **[G36]** The vapor water-flux forms accepted but not implemented in [M6_VAPOR_COVERAGE.md](master/M6_VAPOR_COVERAGE.md) are implemented with fixtures: prescribed-flux lower with a fixed-head upper (the reverse pair), and single prescribed-flux lower with a fixed-head or free-drainage partner.
  - Why backlog: low leverage; no case or goal requests them yet.

- **[G10]** Investigate the Robin refinement anomaly only if a real supported-use case shows it could change a decision; the current finding is nonblocking.

## Deferred

- **[G22.5]** Enhancement off (`iEnhanc=0`) evidence strategy decided and implemented. The kernel harness can select it; the full executable cannot via input.
  - Trigger: a user decision on the evidence strategy.

- **[G22.6]** Campbell (`iCampbell=1`) vapor path: resolve SD-006 policy, add discriminating fixtures, no silent source correction.
  - Trigger: SD-006 policy decision by the user.

- **[G23]** Temperature-dependent liquid-water coupling (`lWDep` / `lWTDep`, including `ConLT` in water flux and liquid material temperature adjustments) is separately contracted, implemented and validated when selected.
  - Trigger: separate user scope approval. Remains rejected in orchestration 25; not conflated with vapor's thermal-gradient terms or G20 energy balance.

- **[G9]** Time-axis convergence is re-validated with three time-axis study levels or dual-axis centre reuse.
  - Trigger: only if a real supported-use case needs a stronger temporal claim or an observed timestep effect could change a decision.

- **[G31]** In-loop Picard switching on the met path, so that adaptive dt becomes possible. Fortran switches the top mode inside the Picard loop; Rust does not yet.
  - Trigger (ADR 0022): a request for adaptive dt on the met path, or a met case that fails parity.

- **[G43]** M9 optional physics capabilities (snow/interception, seepage/water-table boundaries, drainage, root uptake with heat/vapor) are triaged via a capability-selection decision gate and contracted with independent fixtures.
  - Trigger: user selection of specific M9 optional capabilities after M10 CLI/release work.

## Completed

- **[G22.2-C7 / G34]** Local repository hygiene restored: `planning/STATE_29.md` verified closed, 100 stale non-`main` worktrees removed, 116 non-`main` local branches deleted (leaving clean `main` at `a1ac0c8`), and `.development/29.4.1/runs/B` (1.5 GB) + `.development/29.3.3/quarantine` (16 KB) removed.
  - Result (2026-12-23): **complete** (user-approved after read-only audit).

- **[G35]** Dual porosity (roadmap M8, `iDualPor = 1, 2`) is contracted, implemented, and accepted with rollback-safe immobile storage, total-system mass balance, and frozen Gate DP-1 Option A parity bounds across all 7 pinned Fortran fixtures (`dp_1..dp_7`), keeping Durner (`iModel = 5`), dual-permeability (`iModel = 8`), and cross-physics combinations rejected with typed errors.
  - Result (2026-12-11): **complete with documented exceptions** (orchestration 35, Gate DP-1 Option A). Acceptance: [M8_DUAL_POROSITY_ACCEPTANCE.md](master/M8_DUAL_POROSITY_ACCEPTANCE.md); contract: [M8_DUAL_POROSITY_CONTRACT.md](master/M8_DUAL_POROSITY_CONTRACT.md); measurement: [M8_DUAL_POROSITY_MEASUREMENT.md](master/M8_DUAL_POROSITY_MEASUREMENT.md); decision: [ADR 0026](../docs/decisions/0026-water-only-dual-porosity-with-immobile-storage-rollback.md); criteria: [dual_porosity_fortran/criteria.json](../reference/dual_porosity_fortran/criteria.json).

- **[G29]** Water-only hysteresis (roadmap M7, `iHyst = 1, 2, 3`, `iKappa = ±1`) is contracted and implemented with rollback-safe reversal state and pinned drainage/imbibition Fortran fixtures.
  - Result (2026-12-11): **complete** (orchestration 35). Contract: [M7_HYSTERESIS_CONTRACT.md](master/M7_HYSTERESIS_CONTRACT.md); measurement: [M7_HYSTERESIS_MEASUREMENT.md](master/M7_HYSTERESIS_MEASUREMENT.md); decision: [ADR 0025](../docs/decisions/0025-water-only-hysteresis-with-rollback-safe-reversal-state.md).

- **[G30]** Legacy input-deck reader (`hydrus_core::deck`) and zero-dependency CLI (`hydrus-cli`) run supported M4 water and M6 heat/vapor/met/energy-balance case directories end to end from their input files (roadmap M10 groundwork).
  - Result (2026-12-11): **complete with documented exceptions** (orchestration 35). Acceptance: [M10_DECK_CLI_ACCEPTANCE.md](master/M10_DECK_CLI_ACCEPTANCE.md); contract: [M10_DECK_CLI_CONTRACT.md](master/M10_DECK_CLI_CONTRACT.md).

- **[G27]** A met vapor-discrimination entry (`vapor_met_bare_soil_on` nonzero vapor fields) is specified and closed under Gate D-9 (`criteria.json` v11).
  - Result (2026-12-11): **complete** (orchestration 35). Proposal: [M6_VAPOR_G27_PROPOSAL.md](master/M6_VAPOR_G27_PROPOSAL.md); criteria: [vapor_fortran/criteria.json](../reference/vapor_fortran/criteria.json).

- **[G39]** `allocation_contract::fixed_size_steps_allocate_nothing_after_setup` counts allocations only on the test thread (isolated from harness/sibling threads) and passes deterministically under parallel `cargo test --workspace`.
  - Result (2026-12-10): **complete**. Scoped `CountingAllocator` in `crates/hydrus-core/tests/allocation_contract.rs` to `thread_local!` `Cell`s with a `CountingGuard` helper and added `counting_allocator_ignores_other_threads`.

- **[G38]** PR #3 (`feat/energy-balance`, carrying G20 and the approved review fixes through `9b960fa`) is merged into `main` and local `main` is fast-forwarded to `origin/main`.
  - Result (2026-12-10): **complete**. Merged as PR #3 (`aa8c6ca`); local `main` fast-forwarded on 2026-12-10.

- **[G20]** Surface energy balance (`lEnBal`) is supported on the met path for the contracted selection: bare soil, `lMetDaily=f`, `iRadiation=1`, `iSunSh=0`, vapor on, fixed-head lower boundary.
  - Result (2026-12-08): **complete** (orchestration 34). Acceptance [M6_ENERGY_BALANCE_ACCEPTANCE.md](master/M6_ENERGY_BALANCE_ACCEPTANCE.md); contract [M6_ENERGY_BALANCE_CONTRACT.md](master/M6_ENERGY_BALANCE_CONTRACT.md). Plan [EXECUTION_PLAN_34.md](EXECUTION_PLAN_34.md), board [STATE_34.md](STATE_34.md).

- **[G33]** `README.md` is a short capability overview for users, with campaign detail moved to the linked evidence documents.
  - Result (2026-12-08): **complete**. `62c11a6` (user-approved draft).

- **[G32]** `feat/met-run-path` (orchestration 32) is merged into `main` through a PR.
  - Result (2026-11-25): **complete**. Merged as PR #2 (`d1a2a18`) from `feat/tlevel-head-end-flux`, which was stacked on `feat/met-run-path` and also carried G25 (orchestration 33) and the PR review fixes.

- **[G25]** At head-type ends (top in head mode, fixed-head bottom), the met path reports the end boundary fluxes `vTop` and `vBot` in the `TLInf` output form (`OUTPUT.FOR:25-54`) via `heat::vapor::output::{t_level_fluxes, t_level_fluxes_for_step}`, rather than the water solver's 0.0 fallback. The Rust `vTop`/`vBot` match the pinned Fortran `T_LEVEL.OUT` sidecar (`vapor_met_bare_soil_on_tlevel.json.gz`) for `vapor_met_bare_soil_on` per step and cumulatively; `vapor_met_tlevel_parity` checks this parity, while `vapor_met_balance` checks water-solve flux closure.
  - Result (2026-11-24): **complete**. Delivered by `ba96556` ([ADR 0023](../docs/decisions/0023-report-end-boundary-fluxes-in-the-tlinf-output-form.md)), `56b842a`, `a8bc3fc`, `9d35728`, `7a1fec8`, `661ec91`, `b72d5a7`, `0486164` ([M6_VAPOR_G25_TLEVEL_MEASUREMENT.md](master/M6_VAPOR_G25_TLEVEL_MEASUREMENT.md)), and `30423f3` (`criteria.json` v8, `8f9e78d1…`, entries `t_level_boundary_flux` and `t_level_cumulative_flux`). `vapor_met_tlevel_parity` (4/4), `vapor_met_parity` (5/5), and `vapor_met_balance` (3/3) pass; heads and solver outputs remain bit-identical (`water_solver.rs` and `atmospheric.rs` unchanged per D-1). Plan [EXECUTION_PLAN_33.md](EXECUTION_PLAN_33.md), board [STATE_33.md](STATE_33.md).

- **[G26]** A production met run path exists in `src/`: `MetForcing` (`meteo::forcing`) and `VaporWaterHeatDriver::step_atmospheric`, with the `src/` entry points `hydrus_core::MetForcing`, `VaporWaterHeatDriver::step_atmospheric` and `VaporAtmosphericStepReport`.
  - Result (2026-11-24): **complete**. Delivered by `fc16698`, `5beb4ad`, `a6a2211`, `123ac63` and `a6c2ee4`. `vapor_met_parity` 5/5 and `vapor_met_balance` 3/3 pass with unchanged tolerances and criteria. Workspace 704 passed, 0 failed, 4 ignored. Plan [EXECUTION_PLAN_32.md](EXECUTION_PLAN_32.md).
- **[G28]** Picard switching deviation (D-10) decided and recorded.
  - Result (2026-11-24): **resolved**. Step-level re-solve kept, limited to fixed-schedule runs. Record: [ADR 0022](../docs/decisions/0022-re-solve-the-step-on-atmospheric-switches-with-vapor.md) (`e8bbb3f`).

- **[G24]** `feat/vapor-flux-fixedhead` is merged into `main`.
  - Result (2026-11-24 check): merged as PR #1 (`3f328fc`); `main` contains G22.2 closure and G22.3.

- **[G22.3]** Atmospheric water switching is implemented with vapor, with its meteorological and evaporation prerequisites contracted.
  - Result (2026-11-23): **accepted with exceptions** (user decision). Bare soil, daily `Meteo.in`, fixed-head lower, vapor on. Parity `vapor_met_parity` (D-10 gate: 12 fields within the unchanged bounds, switches on the Fortran steps) and balance `vapor_met_balance` (precedent tolerance on all 2400 steps). Exceptions: head-end boundary flux checked as interior conservation only (G25), met run path only in the test driver (G26), no met discrimination entry (G27). Record: [M6_VAPOR_G22_3_ACCEPTANCE.md](master/M6_VAPOR_G22_3_ACCEPTANCE.md). Sub-goals M1 to M7 were Plan 31 tasks 31.2.1, 31.3.1 to 31.3.3, 31.4.1, 31.4.2 and 31.5.1.
- **[G22.2]** Water-flux and free-drainage boundary pairs (and supported mixed pairs) are implemented with vapor, including vapor boundary/storage accounting and balance evidence.
  - Result (2026-11-23): **closed with exceptions** (user decision). C1 to C6 done; C5 entry `d2d1f32`; flux upper with fixed-head lower implemented (`880c6c2`) with exact parity. Forms accepted but not implemented stay listed in the coverage matrix; the dry (-10000 cm) divergence is recorded. Record: [M6_VAPOR_G22_2_ACCEPTANCE.md](master/M6_VAPOR_G22_2_ACCEPTANCE.md), history in [STATE_30.md](STATE_30.md) and [STATE_31.md](STATE_31.md).

- **[G22.4]** Remaining G22 rows: nonuniform-temperature coverage for default thermal conductivity, scalar `ConVh` reachability audit, and nonzero prescribed sink or root uptake with heat/vapor.
  - Result (2026-11-13): **complete with exceptions** (user decision). Nonuniform T accepted with exceptions (`vapor_nonuniform_step_on`/`_off`); scalar `ConVh` helper removed (`cbc52c0`); sink and root rejected with triggers at Gate S (no implementation). Record: [M6_VAPOR_G22_4_ACCEPTANCE.md](master/M6_VAPOR_G22_4_ACCEPTANCE.md).
  - Exceptions: (1) the Rust time-step controller is an opt-in port (`4804a0d`) that reproduces the Fortran step sequence on 7190 of 7200 steps; the final-landing single-precision difference is disclosed, and the default loop stays schedule-driven. (2) step_off water balance is checked against criteria v4 `water_balance_interior_step_off_reference` for static-water consistency only. (3) `_x_conv`/`_t_conv` dead parameters remain in `gen_mat`.
- **[G22.1]** Heat top/bottom boundary forms with vapor audited, contracted and accepted or rejected with triggers, recorded in [M6_VAPOR_HEAT_BOUNDARY_ACCEPTANCE.md](master/M6_VAPOR_HEAT_BOUNDARY_ACCEPTANCE.md).
  - Result (2026-11-13): **complete with exceptions** (user decision). DD (existing), DF, DZ, FF, FZ and FD accepted; `kTopT<-1` rejected with trigger; `kTopT=0` invalid; sinusoidal top rejected.
  - Exceptions: FD has one `v_liquid` row failing its frozen bound (1.50x at t=240, node 37). FD and FF both carry a vapor-on head drift (5.70 and 4.41 cm absolute at t=240). Cause identified 2026-11-13: single-precision (REAL*4) arithmetic in the pinned reference's vapor-coupled solve, recorded as a precision exception (H7 class). Rust agrees with the same source built in double precision to 5e-9 cm. Criteria v3 are unchanged. See [D-26.2_DRIFT_MECHANISM.md](master/D-26.2_DRIFT_MECHANISM.md).
- **[G19]** Vapor flow is added to the coupled heat capability: `lVapor` terms (`TempAdj`, `ConVapor`, `VaporContent`, `ConVh`, vapor output `NOD_INF_V.OUT`) are implemented with explicit coupling contracts, rejected combinations preserved until supported, provenance-backed fixtures, and capability-specific validation.
  - Result (2026-11-12): **complete with exception** for the bounded first increment. Recorded in [M6_VAPOR_ACCEPTANCE.md](master/M6_VAPOR_ACCEPTANCE.md) (contract [M6_VAPOR_CONTRACT.md](master/M6_VAPOR_CONTRACT.md), [coverage](master/M6_VAPOR_COVERAGE.md)).
  - Exception: 18 isothermal `v_vapor`/`v_vap_term` rows fail criteria v2 against the pinned fixture; explained by source single-precision `TempN` ([diagnosis](master/M6_VAPOR_PRECISION_DIAGNOSIS.md)) and not claimed as matched. Vapor content evidence is pinned-kernel only; wet fixtures do not discriminate head/moisture/temperature. Restricted to the first-increment selection.
- **[G12]** Heat, temperature and related coupled capability is delivered for M6 (heat only; vapor and energy balance moved to G19 and G20).
  - Result: recorded in [M6_HEAT_ACCEPTANCE.md](master/M6_HEAT_ACCEPTANCE.md). Strict 2e-4 °C parity fails at 20–36 nodes (output rounding); rounded parity passes on the table water model. Campbell fixtures are flat at 25 °C (weak evidence). The zero-gradient bottom boundary is supported in code but not validated against the Fortran.
- **[G13]** to **[G18]** are completed for the heat scope, recorded in [STATE_24.md](STATE_24.md) and the acceptance document.
- **[G21]** The Rust van Genuchten conductivity uses the Mualem pore-connectivity exponent `l` (`Par(6)`, default 0.5) instead of a hardcoded `Se^1.5`, matching `MATERIAL.FOR:29` and `:76`.
  - Result: commit `1d4131a` (2026-11-11). Dated entry in [STATE_24.md](STATE_24.md).
- **[G1]** The M5-V control and evidence blockers are resolved and the final run campaign is ready to start.
  - Result: D12/D13 decided; five control rows and the `23-final` root committed; tools frozen; combined bounds re-signed at Gate B on 2026-11-09.
- **[G2]** Six final batches execute and verify with the frozen tools and combined bounds.
  - Result: all six verified 2026-11-10; batch IDs and counts are in `M5V_FINAL_23.md`.
- **[G3]** The study findings have verified classifications and documented error budgets.
  - Result: 12 achieved, 40 failed, 12,888 inconclusive across six groups; the temporal gap and floors are recorded.
- **[G6]** M5-V findings and limitations are recorded without overstating the evidence.
  - Result: M5-V results accepted with limitations for project progression; see the dated [M5-V/M6 decision](master/M5V_M6_HANDOFF_DECISION.md).

## Historical Goals

- **[G12 original]** Coupled heat, vapor and energy capability, as first stated in the M5-V handoff. Reframed by D1 (2026-11-11): M6 is heat only; vapor and energy are G19 and G20.
- **[G11]** Define and implement the initial M6 heat/temperature scope. Reframed by G12. Retained for planning history.

## Blocked / Pruned

- **[G4]** Holdout-level thresholds are proposed and approved at Gate C.
  - Status: Not requested
  - Reason: No holdout-level threshold is defensible from this campaign.
- **[G5]** The three reserved holdout rows are run against approved thresholds.
  - Status: Blocked
  - Reason: Gate C was not requested and `THRESHOLDS_V2.json` still has `holdout_run_permitted: false`.
- **[G8]** Run holdout rows before Gate C approval.
  - Status: Pruned
  - Reason: Explicitly prohibited; no holdout row ran.
- **[G22 umbrella]** Retained as the parent of G22.1–G22.6 in the coverage matrix; not a single executable goal.
  - Status: Parent
  - Reason: Completion rule and matrix live in [M6_VAPOR_COVERAGE.md](master/M6_VAPOR_COVERAGE.md).
- **[G37]** Reproduced source defects (SD-001 to SD-006) are reported upstream.
  - Status: Pruned (2026-12-07)
  - Reason: depends on an external party and was not requested; the register records them locally.
- **[G7]** Free-drainage end-row assessment.
  - Status: Pruned
  - Reason: superseded by G22.2-C6, which carried the same assessment inside G22.2 (closed 2026-11-23).

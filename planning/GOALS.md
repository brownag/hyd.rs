# Project Goals (`planning/GOALS.md`)

Last Updated: 2026-12-07
Source State: [STATE_33.md](STATE_33.md) (plan [EXECUTION_PLAN_33.md](EXECUTION_PLAN_33.md))

Magic Wand refresh (2026-11-24, user-approved): ranking criteria unchanged (retire Fortran risk early, land on main soon, minimize gate load). Circle is one root goal plus an orthogonal no-code cleanup track. G24 is complete (PR #1, `3f328fc`). New candidates: G28 (Picard switching deviation, folded into G26), G29 (hysteresis, roadmap M7) and G30 (input deck and CLI, roadmap M10).

Magic Wand refresh (2026-11-24, second, user-approved): ranking criteria unchanged. G26 and G28 are complete (orchestration 32). G25 is circled. G32 (merge `feat/met-run-path` to `main`) is new and is G25's step 0. G25 -> G20 is now hard: `UpdateEnergy` reads `vTop` directly (`TIME.FOR:1166-1195`), and Rust's head-mode top flux is the 0.0 fallback. G30 moves to the Independent Backlog, because nothing on the list waits on it.

Magic Wand refresh (2026-12-07, user-approved): ranking criteria unchanged. G32 is complete (PR #2, `d1a2a18`, which carried orchestrations 32 and 33). G20 is circled. A no-code track runs beside it: G33 (README rewrite), then G22.2-C7 with G34 folded in (local branch and worktree cleanup). New candidates: G33, G34, G35 (dual porosity, roadmap M8, previously untracked) and G36 (accepted but unimplemented vapor water-flux forms). Upstream reporting of source defects was considered and pruned.

Dependency graph (2026-12-07): `G27 -> G20` (soft; a met fixture with nonzero vapor fields also strengthens energy-balance evidence). `G20 -> G30` (soft; G20 closes the M6 heat/vapor/energy chain before M10 input-deck work). G33, G22.2-C7/G34, G29, G35, G36 and G10 have no open dependencies.

Previous dependency graph (2026-11-24): `G32 -> [G20, G30]` (soft; clean base on `main`). G25 is complete (orchestration 33), which satisfies G20's hard dependency. G22.2-C7, G27, G29, G30 and G31 have no open dependencies.

## Circled Goal (Active)

- **[G20]** Energy balance (`lEnBal`, `UpdateEnergy`, surface energy terms `Evap`, `Rn`, `Rns`, `Rnl`) is added to the coupled capability with its own contract, fixtures and acceptance gate. The `vTop` source that `UpdateEnergy` reads is decided in an ADR.
  - Why now: it is the last open Fortran-parity physics item in the M6 heat/vapor/energy chain, so it retires the largest remaining source risk. Its hard dependencies (G25, G26) are complete.
  - Status: radiation (`Rn`, `Rns`, `Rnl`) ported in Plan 31 (31.2.2, `b7acedf`) per D-4. Note ([ADR 0023](../docs/decisions/0023-report-end-boundary-fluxes-in-the-tlinf-output-form.md)): `HYDRUS.FOR:462` runs `UpdateEnergy` before `TLInf` at `:530`, so G20 must choose between `trial_v_top` and the `TLInf` `v_top`.
  - Exit criteria: new energy-balance parity and balance tests pass against a pinned Fortran fixture under a user-approved criteria version; existing water, heat, vapor and met results stay unchanged.
  - Scope: `heat/` (`balance.rs`, `vapor/driver.rs`), `meteo/` (`evaporation.rs`, `radiation.rs`), `reference/vapor_fortran/`, `docs/decisions/`.
  - Critical path: source audit (`TIME.FOR:1166-1195`, `HYDRUS.FOR:462` and `:530`) -> `vTop` source ADR -> contract -> fixture producer -> port -> measurement -> user bounds gate -> criteria and asserting tests.
  - First action: a read-only audit of the `UpdateEnergy`/`lEnBal` call path that lists which terms are already ported and which are missing.

- **[G33]** (parallel, no code) `README.md` is a short overview for users: what hyd.rs supports (water, solute, heat, vapor, met forcing), how to build and call it, and a brief validation status with links. Orchestration numbers and campaign detail appear only in the linked evidence documents.
  - Why now: the README describes the orchestration 21/23 solute campaigns in detail and does not mention heat, vapor or the met run path. Orthogonal to G20.
  - Exit criteria: the capability list matches `crates/hydrus-core/src/lib.rs` exports and the coverage matrices; every relative link resolves; the user approves the diff.
  - First action: draft the rewrite and show the user the diff before committing.

- **[G22.2-C7]** (parallel, no code, after G33) Cleanup. The `planning/STATE_29.md` rows for 29.3.3 and 29.4.x are corrected from pending. Stale worktrees (`git worktree list`, 94 lines on 2026-12-07) and unmerged task branches (62 not merged into `main` on 2026-12-07) are resolved after each is checked for unmerged work. The failed-trial output in `.development/29.4.1/runs/B` (1.5 GB) and `.development/29.3.3/quarantine/` (16 KB) is removed. Includes G34.
  - Why now: touches no code and reduces noise for every later orchestration.
  - Gate: a read-only report comes first. Any `rm`, `git worktree remove` or branch deletion needs explicit user approval.

## Sequenced Goals (Dependency DAG)

- **[G34]** Local repository state matches the remote: local `main` is fast-forwarded to `origin/main` (done 2026-12-07, `d1a2a18`) and the merged `feat/tlevel-head-end-flux` branch is deleted.
  - Depends on: none. Folded into G22.2-C7; the branch deletion follows its approval gate.

- **[G27]** A met discrimination entry (vapor fields nonzero for `vapor_met_bare_soil_on`) is approved and added to `criteria.json`.
  - Gate: D-9. A user-approved criteria edit and the hash-pin updates (as in 31.2.3).
  - Depends on: none. Feeds G20 (soft): a discriminating met fixture strengthens the energy-balance evidence.

- **[G30]** A legacy input-deck reader and CLI run a supported HYDRUS case end to end from its input files (roadmap M10 groundwork). Start with the met vapor case and the M4 water cases.
  - Why sequenced: no goal waits on it and its scope is large. Starting after G20 lets the supported met case include the energy balance. Reconsider earlier if user-facing capability becomes a ranking criterion.
  - Depends on: G20 (soft).

## Independent Backlog

- **[G29]** Hysteresis (roadmap M7, Lenhard) is contracted and implemented with rollback-safe reversal state and drainage/imbibition fixtures.
  - Why backlog: large new capability, orthogonal to the met and energy chain. Its entry evidence (M4 rollback and history contract) already exists.

- **[G35]** Dual porosity (roadmap M8) is contracted and implemented: mobile/immobile water and transfer, dual-porosity balance and rollback, kept distinct from Durner bimodal retention and the rejected dual-permeability model.
  - Why backlog: large new capability with no downstream goal waiting on it. Its entry evidence (validated single-domain water state) exists. Added 2026-12-07; previously on the roadmap only.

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

## Completed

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

# Execution Plan 34: surface energy balance on the met path (G20)

Status: APPROVED 2026-12-08.
Repo: hyd.rs. Branch `feat/energy-balance`, stacked on `docs/goals-refresh-readme` at `123fd10`, which sits on `main` `d1a2a18` (D-7). Tracked planning (D-8).
Source goal: [GOALS.md](GOALS.md) Circled G20 (2026-12-07 refresh, `fe159ef`).

## Goal & Scope

**Goal.** The met vapor path supports the HYDRUS surface energy balance (`lEnBal=t`) for one selection: bare soil, `lMetDaily=f`, `iRadiation=1`, `iSunSh=0`, vapor on, fixed-head lower boundary. Before each water pass, `Evapor` sets the top water flux `rTop` and the soil heat flux `HeatFl` from net radiation, sensible heat and evaporation. After the water solve, `UpdateEnergy` corrects them when actual evaporation is below potential. The heat solve uses `HeatFl` as its top flux boundary. Rust matches a new pinned Fortran case, `vapor_met_enbal_bare_soil_on`, on the existing met fields and on the per-step `METEO.OUT` energy terms, within bounds the user approves after measurement. The energy terms close their own balance.

**In scope.**
- A read-only source audit of the `lEnBal` call path that lists every term as ported or missing, the branches the case reaches, and how each top mode's `WatFlow` `vTop` maps to Rust.
- ADR 0024: `UpdateEnergy` reads the `vTop` that `WatFlow` last set, not the `TLInf` value.
- A contract for the supported selection, its rejected branches with triggers, the f32 precision boundary and the `dtMaxT` rule.
- Runner: a `--meteo` mode in `tools/run_vapor_reference.py` that parses `METEO.OUT` (format 110) into a sidecar.
- The new case, its pinned full fixture and its `METEO.OUT` sidecar, produced with the 31.2.1 reference build, plus a check that every Fortran step stays on the 0.1 h grid.
- Rust: f32 ports of `RadLongNet1`, the moisture-dependent albedo, `AeroRes`, `Evapor` and `UpdateEnergy`; the `lEnBal` heat flux top boundary; `dtMaxT` as a reported diagnostic; the `WatFlow` `vTop` in both top modes; driver integration and lifted rejections.
- A measurement report, a user bounds gate, `criteria.json` v10 entries, hash rebind and asserting tests.
- Record G20 as done.

**Out of scope (explicit).**
- `lMetDaily=t` (the daily branch of `Evapor` and `UpdateEnergy`), `iRadiation` 0 and 2, `iSunSh` other than 0, crops (`lEnBal` forces `iCrop=0` anyway), hourly met data (`iMetHour=1`). Each stays rejected with a typed error and a trigger.
- Adaptive time stepping on the met path (G31). `dtMaxT` is computed and reported, never used to change `dt` (D-3).
- `MeteoInt(3, ...)` re-interpolation after excess iterations (`HYDRUS.FOR:452-456`). It is in scope only if the audit shows the case reaches it; otherwise it is rejected with a trigger.
- The existing met fixture `vapor_met_bare_soil_on.json`, its sidecars and their pinned hashes.
- G27 (met discrimination entry), G23 (`lWTDep`) and the water-only path.
- New dependencies (ADR 0011).

**Verbatim user decisions (2026-12-08).**
- vTop source: "WatFlow vTop (Recommended)".
- Fixture: "New enbal case (Recommended)".
- `dtMaxT`: "Port + check, stop if off-grid (Recommended)".
- Precision: "f32, like meteo (Recommended)".
- Gate: "Measure, then gate (Recommended)".
- Branch: "New branch, stacked (Recommended)".
- Settings: "Carry over (Recommended)".

## Decision log

- **D-1 (2026-12-08, user):** `UpdateEnergy` reads the `vTop` that `WatFlow` last set: the assembly-time expression `WATFLOW.FOR:293` in flux mode, from the last Picard iterate, and the `Shift` form `WATFLOW.FOR:400-407` in head mode. The G25 `TLInf` value is not used. ADR 0024 records this and amends ADR 0023's G20 consequence.
- **D-2 (2026-12-08, user):** New case `vapor_met_enbal_bare_soil_on` is a copy of `vapor_met_bare_soil_on` with only `lEnBal` changed from `f` to `t` in `Meteo.in`. It gets a full fixture plus a `METEO.OUT` sidecar, `vapor_met_enbal_bare_soil_on_meteo.json.gz`, following the `_tlevel` precedent. The existing met fixture is untouched.
- **D-3 (2026-12-08, user):** `dtMaxT` (`TEMPER.FOR:61-72`) is ported as a reported diagnostic. Task 34.2.2 checks that every Fortran step of the new case lies on the 0.1 h grid. If any step does not, that is **Gate G-0**: stop before wave 3 for a user decision (change the case, or pull in G31). No adaptive stepping is added.
- **D-4 (2026-12-08, user):** `Evapor`, `AeroRes`, `RadLongNet1` and `UpdateEnergy` compute in f32 in source order (ADR 0010), as the meteo module does. `rTop` and `HeatFl` widen to f64 only where they enter the water and heat solvers.
- **D-5 (2026-12-08, user):** Measure first, then gate (G25 precedent). Wave 5 measures and reports. It covers the 12 existing met parity fields under their current bounds, the `METEO.OUT` terms (Rns, Rnl, Rn, Sens, LatEvap, HeatFl, Balance) and closure of the Balance column. The user approves bounds at **Gate G-1**. Wave 6 adds `criteria.json` v10 entries and asserting tests. Existing bounds are never loosened, and new bounds are never tuned after a failure.
- **D-6 (carried):** Up to 3 workers per wave; worktrees when a wave has more than one task; full suites serial at wave end.
- **D-7 (2026-12-08, user):** Branch `feat/energy-balance` from `docs/goals-refresh-readme` at `123fd10`. After the user merges the docs branch into `main`, the orchestrator rebases onto `main` between waves, only with the tree clean and no worker running. The G20 PR is a user action.
- **D-8 (carried):** Planning artifacts are tracked. `docs(planning):` commits are separate from code.
- **D-9 (carried):** Haiku for docs-only tasks, Sonnet for code and source-audit tasks, Opus on escalation.
- **D-10 (carried, AGENTS.md):** Wave-end verification: `cargo test --workspace --no-fail-fast`, clippy `-D warnings`, fmt check, Python `tools` unittest.
- **D-11 (orchestrator, acceptance):** With `lEnBal=false`, every pre-existing output is unchanged. 34.3.3, 34.4.1 and 34.5.1 dump every pre-existing `MetRun` and `StepTrace` field of `vapor_met_bare_soil_on` before and after the change and require byte equality (plan 32 D-17 protocol).
- **D-12 (ADR constraints):**
  - ADR 0010 (source order and precision) governs every port.
  - ADR 0011: no new dependencies.
  - ADR 0021 (one-way heat coupling, typed rejection) applies. The `lEnBal` top boundary is a new supported heat configuration, not a silent one.
  - ADR 0022 (step-level re-solve on switches) stays in force. `Evapor` runs at the start of every pass and of every re-solve.
  - ADR 0023: amended by ADR 0024 only in its G20 consequence.

- **D-13 (2026-12-08, user, Gate G-1):** energy terms "B: 2x measured (Recommended)"; Balance "5e-5 (Recommended)". Criteria v10 adds seven `checks` entries, each `relative 0`, `scale "none"`, unit `MJ/m2/d`, gated per step over all 4322 replayed steps of `vapor_met_enbal_bare_soil_on` as `|rust - fortran| <= absolute`: `meteo_energy_rns` 0.25, `meteo_energy_rnl` 0.047, `meteo_energy_rn` 0.25, `meteo_energy_sens_flux` 0.13, `meteo_energy_lat_evap` 0.37, `meteo_energy_heat_fl` 0.35; and `meteo_energy_balance_closure` 5e-5 as `|Balance_rust| <= absolute` on every Rust step (not Rust minus Fortran). The 12 existing met fields of the enbal case are asserted under their existing `fields` rules unchanged, as `vapor_met_parity.rs` applies them. No existing bound changes.
- **D-14 (2026-12-08, orchestrator, from the 34.1.1 audit):** source `xLatent` (`TEMPER.FOR:310`) is `real`; Rust `x_latent` (`heat/vapor/kernels.rs:93`) is f64. Under D-4, 34.3.1 ports a private f32 `x_latent_f32` in `meteo/energy.rs` (doc comment names `TEMPER.FOR:310-320`) instead of reusing the f64 kernel. The vapor kernels keep theirs.
- **D-15 (2026-12-08, orchestrator, from the audit section 4):** `trial_v_top` equals neither source `vTop`: it is evaluated at the converged heads and corrected contents, while both `Reset` (`WATFLOW.FOR:293`) and `Shift` (`:400-407`) use the start-of-last-iteration state (`VaporWaterTrial.pre_solve_heads`, `pre_solve_liquid_water_contents`, `properties`). 34.3.3 rebuilds both forms from those stored fields; head mode is NOT `trial_v_top`. Mode selection follows the audit's four-row mapping table. `water_solver.rs` is not edited.
- **D-16 (2026-12-08, orchestrator):** suspected source defects from the audit are triaged in 34.2.1, which gains `docs/FORTRAN_SOURCE_DEFECTS.md` in scope. Candidate SD-007: `Evapor` passes `t` in model units unconverted into `DayNo=mod(sngl(t),365.)` (`TIME.FOR:981`) and `HourNo=24.*mod(DayNo,1.)` (`:1006`), unlike `SetMeteo` (`:498`). 34.3.1 reproduces it literally, tags the code with the SD id and pins it with a `source_defect_sd007_*` unit test. Candidate `Lat=xLatent(TempA)/row` with `row` at `TempS` (`:1046-1047`) is registered only if 34.2.1 finds it inconsistent with every other `xLatent` use.

- **D-17 (2026-12-08, user, Gate G-0):** "Replay schedule (Recommended)". The case stays as D-2 defines it. Fortran's step schedule is not a 0.1 h grid (4322 steps: 0.1 h, then a constant `dtOpt`~0.0556 h set by `dtMaxT` at the first `TmCont` call, plus print-alignment steps; Iter=2, no retries). The fixture also pins Fortran's per-step schedule from `RUN_INF.OUT` (`TLevel, Time, dt, Iter, ItCum, KodT, KodB, Convergency`) in the `_meteo` sidecar under `steps`. The Rust test driver steps on that schedule. Replay rule: per-step `dt` is the printed `RUN_INF` `dt` (e13.5), except that the last step of each print interval ends exactly on the print time (`tFix-t`, as `TmCont` does). The measurement report discloses the residual time error. `dtMaxT` stays a diagnostic (D-3 holds: no step controller is added); a structural check compares Rust's step-1 `dtMaxT` with Fortran's step-2 `dt` (`dtOpt=min(dtMax,dtMaxT,dtInit)`, `TIME.FOR:8-10`) and reports, not asserts. The runner looks up `METEO.OUT` case-insensitively (Fortran writes `Meteo.out`). Supersedes the grid check in 34.2.2 and "2400 steps" in 34.5.1.

- **D-18 (2026-12-08, orchestrator, 34.3.2):** `HeatConfig::new` keeps rejecting `lEnBal` (heat-only path, existing assertions unchanged). `HeatConfig::new_energy_balance` forces the Flux top (`HYDRUS.FOR:268`; the evidence deck has `kTopT=1`). The vapor solve under `lEnBal` goes through `solve_vapor_energy_balance_heat_transport(HeatConfig, ..., heat_flux, ...)`; the existing entry points reject an energy-balance config. `VaporConfig::new` still builds through `HeatConfig::new`, so 34.4.1 builds the `VaporConfig` from the deck with `l_en_bal=false` and holds a separate energy-balance `HeatConfig` for the heat solve.

## Recon facts (anchors)

- **Main loop (`HYDRUS.FOR`):**
  - The loop label `13` at `:404` re-enters per pass (`iTemp` 0 then 1; `goto 13` at `:496-499` when `lVapor.or.lEnBal`).
  - `:405-414`: under `lEnBal`, `EpsiT=0.5`, `TempS=EpsiT*TempN(N)+(1-EpsiT)*TempO(N)`, then `call Evapor(...)`, before `WatFlow` at `:417`.
  - `:451-466`: after `WatFlow`, an optional `MeteoInt(3,...)` when `ItCum.gt.ItCumO+MaxIt.and..not.lMetDaily`; `TempS` is recomputed, `rLamb` comes from `TPar(4..6,M)` and `ThNew(N)`, `dz=x(N)-x(N-1)`, then `call UpdateEnergy(...)`.
  - `:490-495`: `Temper` receives `lEnBal` and `HeatFl`.
  - `:251`: `if(lEnBal) iCrop=0`. `:268`: `if(lEnBal) kTopT=-1`.
  - `TLInf` is called at `:530`, after `UpdateEnergy`.
- **`Evapor` (`TIME.FOR`, from about `:920` to `:1092`):**
  - Hourly `TempA` sinusoid when `.not.lMetDaily`.
  - Saturated vapor density `rovsA`; `roa = RHMean/100*rovsA`.
  - Radiation via `RadGlobal`, `Cloudiness`, the `RadH` hourly distribution (eq. 12.7-12.8), albedo by `ThetaT` (van Bavel and Hillel), `Rns`, and `RadLongNet1` (`:1094-1110`, Brutsaert emissivity, unlike `RadLongNet`).
  - Then `AeroRes` (`:1114-1160`, neutral, stability-iterated and no-wind branches), `r_s` (van de Griend and Owe), `SensFlux`, the `Hr` from `hTop`, `Evap=max(0,(rov-roa)/(r_v+r_s))`, `Lat=xLatent(TempA)/row`, `HeatFlux`, `Evap1`, `Const`, `rTop=-Prec+Evap1`, and `HeatFl` in HYDRUS units.
- **`UpdateEnergy` (`TIME.FOR:1166-1220`):** the correction applies only when `rTop>0 .and. rTop>vTop`. The correction formula is `DeltaE`/`DeltaT`/`DeltaSens`. `Balance=Rn-SensFlux/rConv-Lat*Evap/rConv+HeatFl/rConv*tConv**3`. It writes `write(43,110)` with `t,Rns,Rnl,Rn,Sens,LatEvap,HeatFl,Balance` when `lPrint`, on the print cadence and when `iTemp.eq.1`. Format 110 is `12e13.5`.
- **`Temper` under `lEnBal` (`TEMPER.FOR`):**
  - `:25`: the non-`lEnBal` `HeatFl` override is skipped.
  - `:166-171`: `F(N)=F(N)-HeatFl` once, not the second `min(0.,HeatFl)` subtraction.
  - `:61-72`: the `dtMaxT` limit. When `iTemp.eq.0` it uses `Cap(N)*(x(N)-x(N-1))/(max(0.1,TempN(N))*(Cw*vNew(N)+Cv*vVNew(N)))`; it then applies `dTempMax=2`.
- **`WatFlow` `vTop`:**
  - Flux mode: `WATFLOW.FOR:293` (`vTop=-ST*hNew(N-1)-RT*hNew(N)+PT`, assembled before `PT=PT-rTop`, from the current iterate; it includes the vapor storage term `(ThVNew-ThVOld)*dx/dt`).
  - Head mode: `Shift` at `:400-407`.
  - Rust's `trial_v_top` (`atmospheric.rs:501`) is the `Shift` form from the converged trial, used for both modes at `:622` and `:644`.
- **Input (`INPUT.FOR:960-1040`):** `lEnBal lMetDaily` are read at `:966` when `iVerM>=4`. The `METEO.OUT` header is chosen at `:1026-1038` (format 110 for `lEnBal` and not `lMetDaily`).
- **Rust today:**
  - `meteo/radiation.rs` (786 lines) has `extraterrestrial_radiation` (`:150`), `cloudiness_factor` (`:206`), `saturation_vapor_pressure` (`:270`), `net_longwave` (`RadLongNet`, `:329`) and `net_shortwave` (`:370`), all f32.
  - `meteo/evaporation.rs` (337 lines) has the Penman-Monteith path.
  - `xLatent` is in `heat/vapor/kernels.rs:93`.
  - Rejections:
    - `meteo/config.rs:185`, where `lEnBal` is rejected with `MeteoError` (`meteo/mod.rs:112`, "deferred to G20");
    - `heat/config.rs:134` (`l_en_bal` rejected);
    - `heat/boundary.rs:268` (both subtractions, because `lEnBal` is false);
    - `heat/balance.rs:3` (no `lEnBal` terms).
  - The two-pass driver is `heat/vapor/driver.rs` (1386 lines, `VaporWaterHeatDriver` at `:147`).
  - The met forcing is `meteo/forcing.rs` (`MetForcing` at `:88`).
  - The test driver is `tests/support/vapor_met.rs` (574 lines; fixed grid at `:487`).
- **Runner:** `tools/run_vapor_reference.py` (501 lines).
  - `generate_met_case` at `:314` writes `"lEnBal lMetDaily", "f f"`.
  - `run_case` at `:350` has the `balance` and `tlevel` sidecar flags.
  - `parse_t_level` at `:234` is the parser pattern, and `deterministic_gzip` is at `:72`.
  - `main` is at `:471`.
  - Tests are in `tools/test_run_vapor_reference.py`.
- **Reference build:** `executable_sha256` is `87969711f9241b836ad04e24c1987c46e58de2c035d09270ef5c0a33b0519638`. It is at `/home/andrew/.gemini/antigravity-cli/worktrees/82d82ee1-e414-4952-996d-921e46861bbf/subagent-Worker-31-2-1-met-harness-self-7c19db32/.development/31.2.1/reference-build/` (present 2026-12-08).
- **Criteria:** `reference/vapor_fortran/criteria.json` is v9 (storage-only), `CRITERIA_SHA256 = "ba0e5d5a6a0cef5e9159c07d7c72a8e245f4de62dd43f4950bcef7115f08d3a7"`.
  - It is pinned at the `const CRITERIA_SHA256` line of six files: `tests/vapor_met_tlevel_parity.rs:23`, `vapor_met_parity.rs:31`, `vapor_nonuniform_timestep_controller.rs:65`, `vapor_nonuniform_parity.rs:56`, `vapor_heat_boundary_parity.rs:51` and `vapor_fortran_parity.rs:51`.
  - The validator is `tools/compare_vapor_reference.py` (`validate_criteria`, `CHECK_KEYS`).
  - Rebind precedents: `d2d1f32`, `30423f3`.
- **Next ADR number:** 0024.
- **Reference implementations:**
  - Pure f32 meteo port with unit tests: `meteo/radiation.rs` `net_longwave` and its tests.
  - Sidecar runner mode: `--tlevel` (`56b842a`).
  - Measurement then asserting test: `tests/vapor_met_tlevel_parity.rs` (`b72d5a7`, `30423f3`) and `planning/master/M6_VAPOR_G25_TLEVEL_MEASUREMENT.md`.
  - Rejection lifted with a typed selection: the G22.3 met acceptance (`planning/master/M6_VAPOR_G22_3_ACCEPTANCE.md`).

## Hazards

- **Off-grid steps (D-3).** `dtMaxT` can shrink Fortran's `dt` below 0.1 h. Any non-grid step in the new fixture is Gate G-0, a hard stop. Never edit the Rust grid to follow it.
- **Which `vTop` (D-1).** The flux-mode value comes from the assembly at the last Picard iteration, before the final solve. It is not the `Shift` form on the converged heads. Use stored per-iteration values; do not re-evaluate from accepted heads.
- **Per-pass state.** `Evapor` runs on both passes and on every ADR 0022 re-solve, from the pass's own `TempN`/`TempO`, `hNew(N)` and `ThNew(N)`. `UpdateEnergy` mutates `Evap`, `SensFlux` and `HeatFl` in place, and the heat solve of the same pass reads the mutated `HeatFl`. Keep that order. Only the `iTemp=1` row is written to `METEO.OUT`.
- **Units.** `Evapor` works in SI (W/m2, kg/m2/s, m) and converts with `xConv`/`tConv`. `HeatFl` is negative into the profile. Port the conversions literally; never fold constants.
- **Sign conventions.** `rTop` and `vTop` are positive outward (upward). Rust indexes bottom first. Report any systematic sign or offset difference. Never flip a sign to make a measurement fit.
- **Bit-identity (D-11).** Every `lEnBal=false` output is unchanged.
- **Build identity.** The fixture and sidecar come from executable `87969711…`. A rebuild with a different hash is a STOP.
- **Criteria rebind** touches six test files. Only the hash constant line changes in each.
- **Forbidden:** the existing met fixture and its sidecars, `reference/` except the files named per task, `water_solver.rs` except where 34.3.3 names it, and any tolerance not approved at G-1.

## Waves

| Wave | Task | Depends on | Files (must edit / create) | Goal |
| --- | --- | --- | --- | --- |
| 1 | 34.1.1 | none | `planning/master/M6_ENERGY_BALANCE_AUDIT.md` (create) | Read-only source audit: terms, branches reached, `vTop` mapping |
| 1 | 34.1.2 | none | `tools/run_vapor_reference.py`, `tools/test_run_vapor_reference.py` | Runner `--meteo` mode, `METEO.OUT` parser, enbal case generator |
| 2 | 34.2.1 | 34.1.1 | `docs/decisions/0024-*.md` (create), `docs/decisions/README.md`, `planning/master/M6_ENERGY_BALANCE_CONTRACT.md` (create), `docs/FORTRAN_SOURCE_DEFECTS.md` | ADR 0024 and the energy-balance contract |
| 2 | 34.2.2 | 34.1.2 | `reference/vapor_fortran/cases/vapor_met_enbal_bare_soil_on/*` (create), `reference/vapor_fortran/fixtures/vapor_met_enbal_bare_soil_on.json` and `_meteo.json.gz` (create) | Produce the pinned fixture and sidecar; check the step grid |
| gate | G-0 | 34.2.2 | none | **Only if any step is off-grid:** user decision |
| 3 | 34.3.1 | 34.2.1 | `meteo/energy.rs` (create), `meteo/mod.rs`, `lib.rs` | f32 ports: `RadLongNet1`, albedo, `AeroRes`, `Evapor`, `UpdateEnergy` |
| 3 | 34.3.2 | 34.2.1 | `heat/config.rs`, `heat/boundary.rs`, `heat/transport.rs`, `tests/heat_boundary.rs` | `lEnBal` heat flux top boundary and `dtMaxT` diagnostic |
| 3 | 34.3.3 | 34.2.1 | `atmospheric.rs`, `heat/vapor/water.rs` (visibility only, D-15) | `WatFlow` `vTop` in both top modes |
| 4 | 34.4.1 | 34.3.1-3 | `heat/vapor/driver.rs`, `meteo/config.rs`, `meteo/forcing.rs`, `meteo/mod.rs` | Driver integration; lift the `lEnBal` rejection for the contracted selection |
| 5 | 34.5.1 | 34.4.1, 34.2.2 | `tests/support/vapor_met.rs`, `tests/vapor_met_enbal_parity.rs` (create), `planning/master/M6_ENERGY_BALANCE_MEASUREMENT.md` (create) | Trace, structural checks, measurement report |
| gate | G-1 | 34.5.1 | none | **User approves bounds** |
| 6 | 34.6.1 | G-1 | `reference/vapor_fortran/criteria.json`, `tests/vapor_met_enbal_parity.rs`, the six `CRITERIA_SHA256` pin files | v10 entries, hash rebind, asserting tests |
| 7 | 34.7.1 | 34.6.1 | `planning/GOALS.md`, `planning/master/M6_VAPOR_COVERAGE.md`, `planning/master/M6_ENERGY_BALANCE_ACCEPTANCE.md` (create), `README.md` | Record G20 done |

Within each wave the file sets are pairwise disjoint. In wave 3, only 34.3.1 edits `meteo/mod.rs` and `lib.rs`; 34.3.2 and 34.3.3 add no public exports outside their own modules. Paths under `crates/hydrus-core/` are abbreviated (`src/` modules and `tests/`).

## Task specs

### 34.1.1 Source audit of the `lEnBal` call path
- Depends on: none. Read-only source analysis plus one new report (Sonnet).
- Spec: write `planning/master/M6_ENERGY_BALANCE_AUDIT.md`. It contains:
  1. **Call order:** the call order per pass, with line anchors, from `HYDRUS.FOR:404` to `:499`.
  2. **Term table:** one row per term or branch of `Evapor`, `RadGlobal`, `Cloudiness`, `RadLongNet1`, `AeroRes`, `UpdateEnergy` and the `lEnBal` parts of `Temper`/`SetUpHeat`. Columns: source anchor, Rust status (ported with path, or missing), whether `vapor_met_enbal_bare_soil_on` reaches it, and precision.
  3. **Branches reached:** for this case's inputs (`iRadiation=1`, `iSunSh=0`, `lMetDaily=f`, `iMetHour` and `tPeriod` as read, `Wind>0`, `iCrop=0`), list every branch reached and every branch not reached. Name a trigger for each unreached branch.
  4. **`vTop` mapping:** the exact `WatFlow` `vTop` in each top mode (`WATFLOW.FOR:293`, `:400-407`). State which Rust values (stored Picard iterate fields in `atmospheric.rs`/`water_solver.rs`) can reproduce each, and whether `trial_v_top` already equals either.
  5. **`MeteoInt(3,...)` reach:** whether the case can reach it, judged by the existing met fixture's iteration counts against `MaxIt`.
  6. **Data needs:** the per-step data `Evapor` needs that `MetForcing` does not yet provide.
  - Facts only: no recommendations beyond triggers.
  - **Done 2026-12-08** (`c57ccf2`). Some Recon anchors below are off; the audit's "Anchor corrections" section is authoritative.
- Must edit: `planning/master/M6_ENERGY_BALANCE_AUDIT.md` (create). Nothing else.
- Anchors: the Recon facts above; `meteo/forcing.rs:88`; `heat/vapor/driver.rs:147`; `atmospheric.rs:501`, `:610-650`; `reference/vapor_fortran/cases/vapor_met_bare_soil_on/SELECTOR.IN`.
- Acceptance: every subroutine named above has rows; every line anchor resolves (the orchestrator spot-checks 10). `git diff --stat` shows only the new file.

### 34.1.2 Runner `--meteo` mode and enbal case generator
- Depends on: none (Sonnet).
- Spec:
  - Add `parse_meteo_out(source)` for `METEO.OUT` under `lEnBal` and not `lMetDaily`. It reads the format 110 header (`INPUT.FOR:1026-1030`) and the rows `t, Rns, Rnl, Rn, SensFlux, LatEvap, HeatFl, Balance` (`TIME.FOR:1204-1206`), and stops at `end`. Use `finite_number`; reject malformed rows.
  - Add `generate_met_enbal_case(dest)`. It reuses `generate_met_case` output and changes only `"lEnBal lMetDaily", "f f"` to `"t f"`. The case id is `vapor_met_enbal_bare_soil_on`. Add `METEO.OUT` to its runner outputs with marker `end`.
  - Add a `--meteo` flag that writes `<case>_meteo.json.gz` through `deterministic_gzip`. It carries the same overwrite guards as `--tlevel`: never overwrite an existing sidecar or main fixture.
  - Add the case to the allowlist.
  - Do not run Fortran in this task.
- Must edit: `tools/run_vapor_reference.py`, `tools/test_run_vapor_reference.py`.
- Anchors: `generate_met_case` `:314`; `parse_t_level` `:234`; `run_case` `:350`; `main` `:471`; the `--tlevel` tests in `test_run_vapor_reference.py`.
- Reference: `--tlevel` (`56b842a`).
- Acceptance: `python3 -m unittest tools.test_run_vapor_reference` passes, with new tests for the parser (good rows, malformed row, missing `end`), for the generator (the diff from the met case is exactly the `lEnBal` line) and for the guards.

### 34.2.1 ADR 0024 and the energy-balance contract
- Depends on: 34.1.1 (Sonnet).
- Spec:
  - **ADR 0024** ("Read the WatFlow vTop in UpdateEnergy"), in the 0023 format: Accepted, 2026-12-08, source Plan 34 D-1. Context is ADR 0023's G20 consequence and the audit's `vTop` mapping. Decision as D-1. Consequences: the energy-balance `vTop` differs from the reported `TLInf` vTop by the vapor storage term in head mode and by the iterate lag in flux mode; ADR 0023 is amended only in its G20 consequence. Add the README table row.
  - **Contract** `planning/master/M6_ENERGY_BALANCE_CONTRACT.md`, modeled on `M6_VAPOR_CONTRACT.md`:
    - `## Supported`: the selection, as a table that pins each flag and selector.
    - `## Rejected`: each unreached branch from the audit, with its typed error and trigger.
    - `## Order`: the per-pass order and the `UpdateEnergy` placement.
    - `## Precision`: f32 kernels, and the f64 widening points (D-4).
    - `## vTop`: D-1.
    - `## Time step`: `dtMaxT` as a diagnostic only (D-3).
    - `## Evidence`: the fixture, sidecar and gates (D-5).
  - **SD triage (D-16):** register SD-007 (and the `Lat` candidate only if confirmed) in `docs/FORTRAN_SOURCE_DEFECTS.md` in the existing entry format, naming the pinning test `source_defect_sd007_*` that 34.3.1 adds. The contract's Precision or Order section cites it.
- Must edit: `docs/decisions/0024-read-the-watflow-vtop-in-updateenergy.md` (create), `docs/decisions/README.md`, `planning/master/M6_ENERGY_BALANCE_CONTRACT.md` (create), `docs/FORTRAN_SOURCE_DEFECTS.md` (D-16).
- Anchors: `docs/decisions/0023-*.md`; `planning/master/M6_VAPOR_CONTRACT.md`; the audit.
- Acceptance: every audit row marked "reached" appears under Supported or Order, and every "not reached" row appears under Rejected. Links resolve. Docs only.

### 34.2.2 Produce the enbal fixture and sidecar; check the step grid
- **Superseded 2026-12-08 by D-17:** the first attempt stopped at G-0 (worktree commit `ab880e1`). The re-scoped spec is "34.2.2 (re-scoped)" below.
- Depends on: 34.1.2 (Sonnet).
- Spec (original):
  - Generate `reference/vapor_fortran/cases/vapor_met_enbal_bare_soil_on/` with `generate_met_enbal_case`.
  - Run the runner, with `--meteo` for the sidecar, against the 31.2.1 build (Recon facts). Verify the manifest `executable_sha256` is `87969711…`.
  - Produce the main fixture as plain `vapor_met_enbal_bare_soil_on.json` (the met fixture's convention) and the sidecar as `_meteo.json.gz` (the `_tlevel` convention).
  - Then check the grid. Every Fortran output time must equal `k*0.1` h exactly at the fixture's print precision, for `k` from 1 to 2400, and the `METEO.OUT` row count must equal the step count. Record the counts, the minimum and maximum `dt`, and the result.
  - **If any step is off-grid: commit nothing under `reference/`, write the finding to the report, and STOP (Gate G-0).**
- Must edit (create): the case directory, `fixtures/vapor_met_enbal_bare_soil_on.json`, `fixtures/vapor_met_enbal_bare_soil_on_meteo.json.gz`. Scratch output goes in `.development/34.2.2/`.
- Anchors: `reference/fortran_reference/README.md`; `tools/run_vapor_reference.py` `run_case`; 33.2.1 in `planning/STATE_33.md`.
- Acceptance: the executable hash matches; the grid check passes (or G-0 is reported); `python3 -m unittest tools.test_run_vapor_reference` passes; the existing met fixture's SHA-256 is unchanged.

### 34.2.2 (re-scoped by D-17) Runner schedule capture, fixture and sidecar
- Depends on: 34.1.2, G-0 decision D-17 (Sonnet; the same worker may continue).
- Spec:
  - Runner: find `METEO.OUT` in the run directory case-insensitively (Fortran writes `<prefix>\Meteo.out`); keep the recorded output name `METEO.OUT`. Add `parse_run_inf(source)` for `RUN_INF.OUT` rows (`TLevel, Time, dt, Iter, ItCum, KodT, KodB, Convergency`, up to `end`; check the source format in `OUTPUT.FOR`), rejecting malformed rows. In meteo mode, the sidecar carries the parsed rows as `steps`, next to `rows`, and `RUN_INF.OUT` in its `output_sha256`. Tests: lowercase `Meteo.out` found, `parse_run_inf` good/malformed/missing `end`, sidecar has `steps`.
  - Fixture: generate the case with `generate_met_enbal_case`, run once against the 31.2.1 build, verify `executable_sha256`, write the main fixture and `_meteo.json.gz`.
  - Schedule check (replaces the grid check): `len(steps) == len(rows)`; per step the `METEO.OUT` time equals the `RUN_INF` time at e13.5 precision; `TLevel` runs 1..n; every `Convergency` is `T` and every `Iter <= MaxIt` (no retry; else STOP and report); the main fixture's print times are 0, 24, ..., 240 and each is a `steps` time. Record n, min/max `dt`, the `dtOpt` plateau value and the Iter histogram.
- Must edit: `tools/run_vapor_reference.py`, `tools/test_run_vapor_reference.py`, the case directory, `fixtures/vapor_met_enbal_bare_soil_on.json`, `fixtures/vapor_met_enbal_bare_soil_on_meteo.json.gz`. Scratch in `.development/34.2.2/`.
- Acceptance: `python3 -m unittest tools.test_run_vapor_reference` passes; the hash matches; the schedule check passes; the existing met fixture SHA-256s are unchanged.

### 34.3.1 f32 ports of the surface energy terms
- Depends on: 34.2.1 (Sonnet).
- Spec: create `meteo/energy.rs` with pure f32 functions in source order (ADR 0010). Each function's doc comment names its source lines.
  - `rad_long_net1` (`RadLongNet1`).
  - `surface_albedo` (moisture-dependent).
  - `soil_surface_resistance`.
  - `aero_res` (`AeroRes`: neutral, stability-iterated and no-wind branches).
  - `evapor` (`Evapor`, `lMetDaily=f` selection only; it returns a struct with `rns, rnl, rn, sens_flux, evap, lat, r_h, const_, r_top, heat_fl`).
  - `update_energy` (`UpdateEnergy`, mutating `evap`, `sens_flux` and `heat_fl` through `&mut`, and returning `balance`).
  - Reuse `extraterrestrial_radiation` and `cloudiness_factor` without copying them. Port `xLatent` as a private f32 `x_latent_f32` (D-14).
  - Reproduce the `DayNo`/`HourNo` time-unit behavior literally, tagged SD-007, with a `source_defect_sd007_*` test (D-16).
  - Unselected branches return typed `MeteoError` variants named in the contract.
  - Register the module in `meteo/mod.rs` and export the public items from `lib.rs`.
  - Unit tests: hand-computed values at two states (stable and unstable atmosphere, wet and dry surface), the `UpdateEnergy` no-correction and correction branches, and `balance` closing to f32 rounding for an uncorrected step.
- Must edit: `meteo/energy.rs` (create), `meteo/mod.rs`, `lib.rs`.
- Anchors: `TIME.FOR` `Evapor` through `:1092`, `:1094-1110`, `:1114-1160`, `:1166-1220`; `meteo/radiation.rs:329` (`net_longwave`, reference implementation).
- Acceptance: `cargo test -p hydrus-core --lib meteo::energy` passes; clippy and fmt are clean.

### 34.3.2 `lEnBal` heat flux top boundary and `dtMaxT` diagnostic
- Depends on: 34.2.1 (Sonnet).
- Spec:
  - `heat/config.rs`: accept `l_en_bal=true` only with the effective `kTopT=-1` (`HYDRUS.FOR:268`); keep every other rejection.
  - `heat/boundary.rs`: under `l_en_bal`, `F(N)=F(N)-HeatFl` once (`TEMPER.FOR:166-171`), and skip the `:25` override. Without `l_en_bal`, behavior is unchanged.
  - `heat/transport.rs`: add a separate pure function `dt_max_t(...)` per `TEMPER.FOR:61-72` (the `iTemp.eq.0` branch and the `dTempMax=2` limit). It is a diagnostic, never applied. Do not change the return type of `solve_heat_transport` or `solve_vapor_heat_transport`.
  - Struct rule: add fields only to structs constructed solely within this task's files. `HeatBoundaryInput` qualifies (built only in `boundary.rs`, `transport.rs` and `tests/heat_boundary.rs`). `HeatTransportInput` and the vapor heat inputs do not, because they are built in about 20 test files. Reach the `lEnBal` path through a new `transport.rs` entry point that 34.4.1 calls. Check each struct with `grep -rln '<Struct> {' crates/` before changing it.
  - Add tests in `tests/heat_boundary.rs`: one row-assembly check per `lEnBal` value, and one `dtMaxT` hand value.
- Must edit: `heat/config.rs`, `heat/boundary.rs`, `heat/transport.rs`, `tests/heat_boundary.rs`.
- Anchors: `heat/config.rs:134`; `heat/boundary.rs:268`; `TEMPER.FOR:25-34`, `:61-72`, `:150-172`.
- Acceptance: `cargo test -p hydrus-core --test heat_boundary --test heat_config_contract --test heat_fortran_parity --test vapor_heat_boundary_parity --release` passes with no change to existing assertions.

### 34.3.3 `WatFlow` `vTop` in both top modes
- Depends on: 34.2.1 (Sonnet).
- Spec (re-scoped by D-15): following the audit's `vTop` mapping (section 4), `VaporAtmosphericStep` (`atmospheric.rs:434`, constructed only in `atmospheric.rs`) exposes `watflow_v_top`. Both forms are evaluated from the kept trial's stored start-of-last-iteration state (`pre_solve_heads`, `pre_solve_liquid_water_contents`, `properties`), never the converged heads. Flux mode: the `Reset` row `-ST*h[N-1]-RT*h[N]+PT` (`WATFLOW.FOR:293`, Rust `vapor_upper_flux_row` in `heat/vapor/water.rs:347-382`), vapor storage term included. Head mode: the `Shift` expression (`:400-407`). Mode per the audit's four-row table. Keep source precision as f64 here (the solver path is f64); record the `sngl` rounding as a documented difference. Switching logic, heads and every existing field stay bit-identical (D-11). `water_solver.rs` is not edited.
- Must edit: `atmospheric.rs` (with its unit test). `heat/vapor/water.rs` only to widen the visibility of `vapor_upper_flux_row` or its input struct, if needed; no behavior change.
- Anchors: `atmospheric.rs:501`, `:610-650`; `heat/vapor/water.rs:347-382`; `heat/vapor/mod.rs:630-643`; `WATFLOW.FOR:270-300`, `:395-426`; the audit's `vTop` section.
- Acceptance: the new unit test checks flux-mode and head-mode `watflow_v_top` against hand assembly. `cargo test -p hydrus-core --test vapor_met_parity --test vapor_met_balance --test vapor_met_tlevel_parity --release` passes unchanged, and the D-11 dump is byte-identical.

### 34.4.1 Driver integration
- Depends on: 34.3.1, 34.3.2, 34.3.3 (Sonnet).
- Spec:
  - `meteo/config.rs`: accept `lEnBal=t` with `lMetDaily=f` (and the contract's other selectors). Every other `lEnBal` combination stays rejected with its typed error.
  - `meteo/forcing.rs`: provide the per-time inputs `evapor` needs (audit section 6: raw interpolated `TMaxA`, `TMinA`, `Wind`, `RHMean`, `Rad`, `SunHours`, `iMetHour`, signed `Prec`).
  - Under `lEnBal`, `rTop` comes from `evapor` on every pass, not from the per-record rates (audit section 6, `atmospheric.rs:541-556`); the `Shift` decision reads that `rTop`.
  - `heat/vapor/driver.rs`, `step_atmospheric`: under `lEnBal`, on each pass and each re-solve:
    - compute `TempS` (`EpsiT=0.5`) and call `evapor`, setting `rTop` and `HeatFl`;
    - solve water;
    - recompute `TempS`, `rLamb` and `dz`, and call `update_energy` with `watflow_v_top`;
    - run the heat solve with the updated `HeatFl`.
  - Report the pass-two energy terms (`Rns, Rnl, Rn, SensFlux, LatEvap, HeatFl, Balance`) and `dtMaxT` in `VaporAtmosphericStepReport`.
  - D-11 byte-identity on `vapor_met_bare_soil_on`.
- Must edit: `heat/vapor/driver.rs`, `meteo/config.rs`, `meteo/forcing.rs`, `meteo/mod.rs` (the `lEnBal` error at `:112`).
- Anchors: `HYDRUS.FOR:404-499`; `heat/vapor/driver.rs:147` and `step_atmospheric`; `meteo/config.rs:185`; `meteo/forcing.rs:88`.
- Wave-3 API (read the 34.3.x reports in `STATE_34.md`): `meteo::energy::{evapor, update_energy, meteo_out_row, EvaporInput, EvaporOutput, UpdateEnergyInput, MeteoOutRow}`; `HeatConfig::new_energy_balance`, `heat::transport::{solve_vapor_energy_balance_heat_transport, dt_max_t}`; `VaporAtmosphericStep.watflow_v_top` (D-18). Raise `EnergyBalanceWaterRetryUnsupported` when a trial reports `retries > 0` under `lEnBal`. Retire `SurfaceEnergyBalanceUnsupported`.
- Acceptance: `cargo test -p hydrus-core --lib meteo::` and `cargo test -p hydrus-core --lib heat::vapor::` pass; the met parity, balance and T-level suites pass unchanged in release; the D-11 dump is byte-identical; clippy is clean.

### 34.5.1 Trace, structural checks and measurement report
- Depends on: 34.4.1, 34.2.2 (Sonnet).
- Spec:
  - `tests/support/vapor_met.rs`: load either met case by id and record the energy terms and `dtMaxT` in `StepTrace` (D-11 byte-identity for the existing case). For the enbal case, take each step's `dt` from the sidecar `steps` (D-17 replay rule) instead of the fixed grid at `:487`; the existing case keeps the fixed grid unchanged.
  - Create `tests/vapor_met_enbal_parity.rs` with structural tests only:
    - the fixture and sidecar SHA-256 pins and the executable hash;
    - the `rows` count equals the `steps` count (D-17);
    - Rust steps on the replayed `steps` schedule (D-17 replay rule) and runs every step; the print times land exactly;
    - Rust's step-1 `dtMaxT` against Fortran's step-2 `dt`, reported (not asserted).
  - Write `planning/master/M6_ENERGY_BALANCE_MEASUREMENT.md`:
    - per field, the max absolute and relative differences, their location, and pass/fail under the current bounds for the 12 met fields;
    - per energy term, max differences and percentiles;
    - closure of the Balance column (Rust and Fortran);
    - `dtMaxT` against the replayed step and Fortran's `dtOpt` (D-17), and the replay time error;
    - two or three bound options with margins, as in the G25 report.
  - No asserting bounds.
- Must edit: `tests/support/vapor_met.rs`, `tests/vapor_met_enbal_parity.rs` (create), `planning/master/M6_ENERGY_BALANCE_MEASUREMENT.md` (create).
- Anchors: `tests/vapor_met_tlevel_parity.rs` (reference implementation); `planning/master/M6_VAPOR_G25_TLEVEL_MEASUREMENT.md` (report format).
- Acceptance: `cargo test -p hydrus-core --test vapor_met_enbal_parity --release` passes; the existing met suites pass unchanged; the report covers every field and term listed.

### Gate G-1 (user)
The orchestrator presents the measurement report and its bound options. The user approves the values, scale and unit for each new entry, or decides on any existing-field failure. The decision is recorded as D-13. Wave 6 waits for it.

### 34.6.1 Criteria v10, hash rebind and asserting tests
- Depends on: G-1 (Sonnet).
- Spec:
  - Add the G-1-approved `checks` entries to `criteria.json`, with a v10 revision note.
  - Recompute `CRITERIA_SHA256` and rebind it in the six pin files (constant line only).
  - Add asserting tests for the 12 met fields of the enbal case at the 11 fixture print times, per-step tests for the energy terms, and the per-step Balance-closure test, to `tests/vapor_met_enbal_parity.rs`. (Corrected in the PR #3 review: the met fields have reference data at the print times only.)
  - Bounds come only from D-13.
- Must edit: `reference/vapor_fortran/criteria.json`; `tests/vapor_met_enbal_parity.rs`; the six pin files in Recon facts.
- Anchors: `30423f3` (precedent); `tools/compare_vapor_reference.py` `validate_criteria`.
- Acceptance: the six vapor parity suites and `vapor_met_enbal_parity` pass in release; `python3 -m unittest discover -s tools -p 'test_*.py'` passes; the old hash `ba0e5d5a` no longer appears in `crates/`.

### 34.7.1 Record G20 done
- Depends on: 34.6.1 (Haiku).
- Spec:
  - Write `planning/master/M6_ENERGY_BALANCE_ACCEPTANCE.md` (scope, evidence, exceptions, not claimed) in the `M6_VAPOR_G22_3_ACCEPTANCE.md` format.
  - Update the `lEnBal` row in `M6_VAPOR_COVERAGE.md`.
  - Move G20 to Completed in `GOALS.md` and clear the circle.
  - In `README.md`, add the energy balance to the Meteorological forcing row and remove it from the "Not yet implemented" line.
- Must edit: the four files named.
- Acceptance: links resolve; docs only.

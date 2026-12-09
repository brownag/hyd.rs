# State 34: surface energy balance on the met path (G20)

Plan: [EXECUTION_PLAN_34.md](EXECUTION_PLAN_34.md). Worker prompt: [PROMPT_TEMPLATE_34.md](PROMPT_TEMPLATE_34.md).
Branch: `feat/energy-balance` (stacked on `docs/goals-refresh-readme` at `123fd10`; rebase onto `main` after that branch merges, D-7). Tracked planning (D-8).

## Baseline (before wave 1)

- [x] `cargo test --workspace --no-fail-fast`: 717 passed, 0 failed, 4 ignored (2026-12-08).
- [x] `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- [x] `cargo fmt --all -- --check`: clean.
- [x] `python3 -m unittest discover -s tools -p 'test_*.py'`: 516 tests OK.
- [x] The 31.2.1 reference build exists and its `hydrus-reference` SHA-256 is `87969711f9241b836ad04e24c1987c46e58de2c035d09270ef5c0a33b0519638` (rechecked 2026-12-08).
- [x] D-11 baseline dump of `vapor_met_bare_soil_on`: `.development/34.0/d11_baseline.txt`, SHA-256 `4b0814813e49712bb0342e35faed52a5e050231b6cd84f674e70f143aa22e0bc`, deterministic across two runs. Harness: `.development/34.0/d11_dump.rs` (copy to `crates/hydrus-core/tests/zz_d11_dump.rs`, run `D11_OUT=<path> cargo test -p hydrus-core --release --test zz_d11_dump`, delete the copy; it prints only baseline fields with `{:?}`).
- Code head at baseline: `123fd10`.

## Wave board

| Wave | Task | Status | Commit(s) |
| --- | --- | --- | --- |
| 1 | 34.1.1 source audit | done | `c57ccf2` |
| 1 | 34.1.2 runner `--meteo` mode | done | `a936bca` |
| 2 | 34.2.1 ADR 0024 and contract | done | `558543d`, `995258f`, `c94d33c`, `3268916` |
| 2 | 34.2.2 enbal fixture, sidecar, schedule (D-17) | done | `e7435af` (runner), `767a668` (fixture) |
| gate | G-0 off-grid decision (conditional) | done: D-17 replay schedule | |
| 3 | 34.3.1 f32 energy ports | done | `f37e6df` |
| 3 | 34.3.2 `lEnBal` heat boundary, `dtMaxT` | done | `463cc34` |
| 3 | 34.3.3 `WatFlow` `vTop` | done | `72fa9e6` |
| 4 | 34.4.1 driver integration | done | `1774a55`, `95c5ae9` |
| 5 | 34.5.1 trace, structural checks, measurement | done | `42abc22`, `f6b2ec8`; report `e67bbad` |
| gate | G-1 user bounds approval | done: D-13 | |
| 6 | 34.6.1 criteria v10, rebind, asserting tests | done | `1f83f7c` |
| 7 | 34.7.1 record G20 done | done | `5cd9a39`, `e9b81b1` |

## Orchestrator log

- 2026-12-08: baseline green. Wave 1 spawned (Sonnet, worktrees); both plans approved, both integrated. Wave-1 suites: cargo test, clippy, fmt green. Plan Recon anchors for `RadLongNet1`/`AeroRes` are off (source: `TIME.FOR:1068`, `:1088`); the audit records corrections.
- 2026-12-08: plan amended with D-14..D-16 (re-scoped 34.2.1, 34.3.1, 34.3.3, 34.4.1) from the audit. Wave 2 spawned.
- 2026-12-08 **G-0 triggered** (34.2.2, worktree commit `ab880e1`). The Fortran enbal run (exe `87969711…` verified) took 4322 steps, not 2400: dt 0.1 (step 1), then a constant `dtOpt`=0.055615 h, with 0.03-0.06 h steps at the 24 h print alignments; Iter=2 every step, no retries (RUN_INF.OUT). Mechanism: `dtMaxT` is `lEnBal`-only (`TEMPER.FOR:61-69`); the first `TmCont` call under `lMinStep` sets `dtOpt=min(dtMax,dtMaxT,dtInit)` (`TIME.FOR:8-10`) and with `ItMin=1`, Iter=2 it never changes after that; `dtMaxT` acts again only through `dtMax` at print alignment (`TIME.FOR:22-23`). Orchestrator scratch probes: deck dt 0.05 -> 6379 steps and dt 0.04 -> 7040 steps, min dt 0.03 h, so changing the deck dt does not restore a grid. Runner defect found: Fortran writes `Meteo.out`, the runner looks for `METEO.OUT` (case-sensitive), so the sidecar run fails. Raw run kept in the 34.2.2 worktree `.development/34.2.2/`.
- 2026-12-08 Wave 3 spawned in parallel with the 34.2.2 re-run (disjoint files); all four integrated. D-18 recorded. Waves 2-3 end suites (serial): cargo test 732 passed, 0 failed, 4 ignored; clippy, fmt clean; Python 528 OK; D-11 dump byte-identical. Wave 4 spawned.
- 2026-12-08 Wave 4 (34.4.1) verified and done. Wave-end suites (serial): cargo test 737 passed, 0 failed, 4 ignored; clippy, fmt clean; Python 528 OK; D-11 dump byte-identical. Orchestrator review: `energy_meteo` matches `MeteoInt(3)` (`TIME.FOR:895-904`) incl. the `lEnBal` `Rad`/`SunHours` overrides. Open risk for 34.5.1: the record window chosen when `t` equals a record time exactly (step-valued `Rad`, `SunHours`, `Prec` at 24 h boundaries); measure, do not tune. Wave 5 spawned.
- 2026-12-08 Wave 5 (34.5.1) verified. Structural tests 4 passed (1 ignored measurement), 0.37 s. Wave-end suites (serial): cargo test 740 passed, 1 failed, 5 ignored; the failure was `allocation_contract::fixed_size_steps_allocate_nothing_after_setup` (left 4, right 0), which passed 7 of 7 reruns (parallel and `--test-threads=1`). Diagnosis: a global `ALLOCATIONS` counter counts allocations from every thread, so harness output threads can allocate inside the counting window. A pre-existing flake, unrelated to plan 34 (wave 5 touched only met test files); logged as discovered work, not fixed here. Clippy, fmt clean; Python 528 OK; D-11 identical. Measurement: all 12 met fields pass current bounds (worst `temperature_c` 0.120); energy terms max 0.14-0.58% of peak; Balance closure max 1.526e-5 for both. G-1 presented.
- 2026-12-08 G-1 decision (user): energy terms option B (2x measured), Balance closure 5e-5; recorded as D-13. Wave 6 spawned.
- 2026-12-08 Wave 6 (34.6.1) verified: criteria v10 sha256 `48b2b5fa802d3c507df7a044110fe88571682f8ddbe9c2139925f25bb462b7a9`; diff is the seven D-13 entries plus the revision note; six pin files change by the hash line only. Wave-end suites (serial): cargo test 744 passed, 0 failed, 5 ignored; clippy, fmt clean; Python 528 OK; D-11 identical. (Earlier reports swapped two labels: `vapor_met_parity` has 3 tests, `vapor_met_balance` 5.) Wave 7 spawned.
- 2026-12-08 Orchestrator defect found during 34.7.1 planning: the G-0 amendment in `2db1346` matched an in-text mention of `## Time step` and deleted the contract sections Rejected, Order, Precision and vTop. Restored from `3268916` with the Time step amendment reapplied at the real heading, plus D-17/D-13 evidence lines. Waves 3-6 workers read the contract after `2db1346`; their specs carried the typed-error names and decisions via STATE 34.2.1 and the plan, so no code depended on the lost text.
- 2026-12-08 Wave 7 (34.7.1) verified: acceptance record, coverage row, GOALS (G20 completed; G22.2-C7 stays circled on the no-code track), README; 14 links resolve. Docs only, so no suite rerun after wave 6. **Orchestration 34 complete.** Remaining user actions: rebase onto `main` once `docs/goals-refresh-readme` merges (D-7), push and open the G20 PR. Open follow-up: the pre-existing `allocation_contract` counting-allocator flake.
- 2026-12-08 G-0 decision (user): "Replay schedule (Recommended)", recorded as D-17. 34.2.2 re-scoped (runner `RUN_INF` capture and case-insensitive `METEO.OUT`, then fixture); 34.5.1 amended; contract Time step section amended by the orchestrator. 34.2.1 integrated.

## Task reports

## 34.1.1
- Status: done. Audit `planning/master/M6_ENERGY_BALANCE_AUDIT.md` (476 lines), commit `c57ccf2` (worktree `4a1888d`); task record `1078f24`.
- Orchestrator verification: 10 Fortran anchors read back (HYDRUS.FOR:403, :451-456, :405-414; TIME.FOR:981, :1004-1008, :1044-1047, :498; WATFLOW.FOR:293, :400-407; TEMPER.FOR:166-171). Diff is planning-only.
- Findings carried into the plan as D-14 (`xLatent` f32), D-15 (`vTop` from `pre_solve_*`, not `trial_v_top`), D-16 (SD-007 `DayNo` in hours). `iMetHour=0` (hourly `RadH` branch), `tPeriod=0`. `MeteoInt(3)` at `HYDRUS.FOR:452` fires only on a `WatFlow` retry, which G-0 would catch.
- Gotchas: `MetForcing` drops raw met series (audit section 6); `rTop` is per pass under `lEnBal`; Rust solves to tolerance while the source stops at <=2 Picard iterations, so "last iteration" state differs (measure in 34.5.1).

## 34.1.2
- Status: done. `tools/run_vapor_reference.py` (+100), `tools/test_run_vapor_reference.py` (+144); code commit `a936bca` (worktree `32638f7`); task record `bf82a0e`.
- Test: `python3 -m unittest tools.test_run_vapor_reference`: 67 OK (worktree and branch).
- Deviations: none. `METEO.OUT` in the case outputs auto-enables the sidecar (T_LEVEL precedent); one run writes the main fixture and the sidecar when both are absent. `end` marker confirmed at `HYDRUS.FOR:872`, `:941`.

## 34.2.1
- Status: done. ADR 0024 + README row `558543d`; SD-007 `995258f`, `c94d33c`; contract `3268916`; task record `20111b6`.
- Verified: diff is the four named files plus task records; SD-007 entry checked against `TIME.FOR:981`, `:1006`, `:498`.
- Typed errors (verbatim, `MeteoError`): `EnergyBalanceDailyMeteoUnsupported`, `EnergyBalanceRadiationUnsupported`, `EnergyBalanceSunshineUnsupported`, `EnergyBalanceHourlyRadiationUnsupported` (at `MetForcing::new`), `EnergyBalanceSinusoidalAirTemperatureUnsupported`, `EnergyBalanceWaterRetryUnsupported` (run time, `retries > 0`). `SurfaceEnergyBalanceUnsupported` retires.
- Kernel branches (albedo, all `AeroRes` incl. `Wind<=0`, `r_s`) are ported and unit-tested, not rejected. SD-008 not registered (`Lat` row mismatch is a faithful-port note). 34.4.1 must pass the source-signed `Prec` to `Evapor`. Pinning test: `meteo::energy::tests::source_defect_sd007_evapor_day_number_uses_model_time`.

## 34.2.2
- Status: done after the G-0 re-scope (D-17). Runner `e7435af` (case-insensitive `METEO.OUT`, `parse_run_inf`, sidecar `steps`); case + fixture + sidecar `767a668`. Fortran ran once on the rerun task base; exe `87969711…` matched on binary, build manifest and both fixture manifests.
- Fixture `vapor_met_enbal_bare_soil_on.json` sha256 `eef76873f9f24d619c0802e90b5c1332c58d2d8187da0107d73dfc9e8c5ae69e`; sidecar `_meteo.json.gz` sha256 `3ecbfcb3780fe51cf3da6e97d5ead4b128183211f610f25f91d6e47adf2798d7`.
- Schedule: 4322 steps = 4322 METEO rows; dt 0.032237-0.1; plateau 0.055615 h for 4218 steps; Iter=2 everywhere, all converged, no Iter at ItMin/ItMax. Print times 24..240 are step times.
- Orchestrator verification: case deck differs from the met case only in the `lEnBal` line; met fixture SHA-256s unchanged; `tools.test_run_vapor_reference` 69 OK on branch.
- Gotchas for 34.5.1: sidecar keys `rows` (`time, rns, rnl, rn, sens_flux, lat_evap, heat_fl, balance`) and `steps` (`t_level, time, dt, iter, it_cum, kod_t, kod_b, convergency`); t=0 is not a step.

## 34.3.1
- Status: done. `meteo/energy.rs` (new, 711 lines), `meteo/mod.rs` (+35: six `EnergyBalance*Unsupported` variants, re-exports), `lib.rs`; code `f37e6df`, record `3571480`.
- Tests: `cargo test -p hydrus-core --lib meteo::` 52 OK (11 in `meteo::energy`, incl. `source_defect_sd007_evapor_day_number_uses_model_time`); clippy, fmt clean. Expected values from an untracked numpy-f32 script (`.development/34.3.1/expected.py` in the worktree); new tests use 1e-4 relative tolerance.
- Orchestrator review: `Evapor` tail (`TIME.FOR:1036-1062`) and `UpdateEnergy` (`:1166-1218`) checked line by line against the port. `SC` reuses `radiation::SOLAR_CONSTANT`. Known differences: `acos` clamp, `cloudiness_factor` `nn>0` guard, `epsi_a` `.clamp` (NaN only).
- Gotcha for 34.4.1: kernels do not raise `EnergyBalanceWaterRetryUnsupported`; the caller does.

## 34.3.2
- Status: done. `heat/config.rs` (+34), `heat/boundary.rs` (+9), `heat/transport.rs` (+100), `tests/heat_boundary.rs` (+70); code `463cc34`, record `6ef395a`.
- Tests: `cargo test -p hydrus-core --release --test heat_boundary --test heat_config_contract --test heat_fortran_parity --test vapor_heat_boundary_parity`: 19, 12, 4, 9 OK (1 pre-existing ignore); no existing assertion changed.
- Plan corrections at review: the source forces `kTopT=-1` (deck has `kTopT=1`), and the vapor solve needs the entry point; worker found two existing assertions of the `lEnBal` rejection, resolved by D-18 (separate constructor).
- Gotchas: no test drives the new entry point through a full solve (34.4.1 covers it); `dt_max_t` takes `TempN`, `TempO` of the solved pass.

## 34.3.3
- Status: done. `atmospheric.rs` (+155: `watflow_v_top` field, helper, unit test); code `72fa9e6`, record `fb2edb1`. `water.rs`, `water_solver.rs` untouched.
- Tests: `cargo test -p hydrus-core --lib atmospheric` 18 OK; `vapor_met_parity`, `vapor_met_balance`, `vapor_met_tlevel_parity` (release) 5, 3, 4 OK unchanged; D-11 dump byte-identical.
- Mode: `kod<0` -> `Reset` row (vapor storage included), `kod>0` -> `Shift` form; the audit's four rows collapse because Rust holds one mode per solve. Read `step.watflow_v_top`, not `state.v_top`.

## 34.4.1
- Status: done. Code `1774a55` (meteo: config accept/reject, `MetForcing::energy_meteo`, `iMetHour`; `SurfaceEnergyBalanceUnsupported` retired) and `95c5ae9` (driver). Files: `meteo/config.rs` (~:182-215, tests), `meteo/forcing.rs` (:60-140 types, `energy_meteo` :250, tests), `meteo/mod.rs`, `lib.rs` (export `EnergyMeteo`), `heat/vapor/driver.rs` (`EnergyBalanceInput` :86, `step_atmospheric_energy_balance` :482, `run_evapor` :746, `dt_max_t_passes` :789, tests at end).
- Tests: `cargo test -p hydrus-core --lib meteo::` 55 OK; `--lib heat::vapor::` 33 OK; release `vapor_met_parity` 5, `vapor_met_balance` 3, `vapor_met_tlevel_parity` 4 OK unchanged; clippy, fmt clean. D-11 dump: `cmp d11_after.txt d11_baseline.txt` identical.
- Per-pass state mapping (also in the `step_atmospheric_energy_balance` doc): hNew(N) pass1 = step predictor `guess`, pass2 = `trial1.candidate.heads`; ThNew(N) for Evapor pass1 = accepted theta (source: previous step's last WatFlow), pass2 = trial1 candidate; TempN(N) pass1 = accepted temps, pass2 = `heat1`; TempO(N) = accepted; UpdateEnergy ThNew = this pass's candidate; `t` = new step time, both passes.
- Decisions: `tInit=0` for `iMetHour` (approved). rTop via per-pass schedule `evaporation=max(rTop,0)`, `precipitation=max(-rTop,0)` (exact in f64) plus pass state `record_cursor=None`; `atmospheric.rs` untouched. One `Evapor` per pass equals one per ADR 0022 re-solve (same inputs). `Cap(N)` for `dtMaxT` uses the default `TempCap` branch.
- Deviations: none. Discovered: Rust candidate theta is the converged value, not the source's last-Picard `ThNew`; `Update`'s all-saturated `hNew(NumNP)=-0.005*xConv` reset (`WATFLOW.FOR:1118-1123`) is not in the driver predictor (irrelevant for the unsaturated case).
- Gotchas for 34.5.1: build `MetForcing::new` from a `Meteo.in` parsed with `lEnBal=t` (else `energy_meteo` is `None`); build `HeatConfig::new_energy_balance` from the heat deck input with `l_en_bal=true`; call `step_atmospheric_energy_balance(.., EnergyBalanceInput{forcing,meteo,heat})` with the same arguments as `step_atmospheric` (the schedule supplies only event times); `atmo.r_top` is pass two's `rTop`; read `report.energy_balance` (`meteo_out` row, `dt_max_t[2]`); the replay must pass the source `dt` per step. `UpdateEnergy` is a no-op when `vTop >= rTop` (flux mode); the unit test uses `critical_head=-105` to force head mode.

## 34.5.1
- Status: done. Code `42abc22` (replay + structural tests), `f6b2ec8` (per-step CSV in the measurement); report `planning/master/M6_ENERGY_BALANCE_MEASUREMENT.md`.
- Files: `tests/support/vapor_met.rs` (`RunOptions.case`, `case_dir_for`, `read_gz_json`, enbal path with D-17 replay, `StepTrace.energy`/`dt_max_t`, run loop ~:540-700); `tests/vapor_met_enbal_parity.rs` (new: 4 structural tests, `#[ignore]`d `measure_enbal`).
- Tests (release): `vapor_met_enbal_parity` 4 passed, 1 ignored; `vapor_met_parity` 5, `vapor_met_balance` 3, `vapor_met_tlevel_parity` 4 passed unchanged; clippy `-D warnings` and fmt clean. Measurement: `cargo test -p hydrus-core --release --test vapor_met_enbal_parity -- --ignored --nocapture measure_enbal` (outputs under `.development/34.5.1/`). Enbal run wall clock 0.37 s release.
- D-11: `cmp .development/34.5.1/d11_after.txt .development/34.0/d11_baseline.txt` identical (dump copy deleted).
- Headline: all 12 met fields pass current bounds (worst error/bound `temperature_c` 0.120). Energy-term max abs diffs (MJ/m2/d): Rns 0.125, Rnl 0.023, Rn 0.121, SensFlux 0.063, LatEvap 0.185, HeatFl 0.173 (0.14-0.58% of peak); no sign/scale/offset error (slopes 1.0000+-2.5e-5). Balance closure max 1.526e-5 for both Rust and Fortran.
- Replay time error max 2.5e-4 h (resets at print times); the largest Rns/Rn differences ramp over each 24 h interval like it. kod sign disagrees on 6 of 4322 steps (186 switches each). Pass-2 `dtMaxT` step 1 = 0.055615 matches Fortran `dtOpt`. Record-boundary steps show no excess error (descriptive).
- Deviations: none (added `per_step.csv` output and extra top-mode/record-boundary stats per the coordinator notes).

## 34.6.1
- Status: done. Code `1f83f7c`.
- Files: `reference/vapor_fortran/criteria.json` (v10: seven `checks.meteo_energy_*` entries + revision_note v9->v10; serializer round-trips the file exactly, diff is only additions plus the note line); `tests/vapor_met_enbal_parity.rs` (pin + 3 asserting tests: `enbal_met_fields_pass_existing_criteria`, `enbal_energy_terms_match_fortran_per_step`, `enbal_balance_closure_on_every_rust_step`); hash line only in the six other pin files.
- New CRITERIA_SHA256: 48b2b5fa802d3c507df7a044110fe88571682f8ddbe9c2139925f25bb462b7a9
- Tests (release, one command over the seven binaries): vapor_fortran_parity 19, vapor_heat_boundary_parity 9 (+1 ignored), vapor_met_enbal_parity 7 (+1 ignored), vapor_met_parity 3, vapor_met_tlevel_parity 4, vapor_nonuniform_parity 5, vapor_nonuniform_timestep_controller 1 (+1 ignored); 0 failed. Python unittest discover: 528 OK. `grep -rn ba0e5d5a crates/` empty; clippy -D warnings and fmt clean.
- All D-13 bounds pass on first run; no assertion failed.
- Deviations: none.

## 34.7.1
- Status: done. Commits `5cd9a39` (acceptance, coverage, GOALS), `e9b81b1` (README); task record in the following `docs(planning)` commit.
- Files: `planning/master/M6_ENERGY_BALANCE_ACCEPTANCE.md` (new, 105 lines); `planning/master/M6_VAPOR_COVERAGE.md` (line 40 only); `planning/GOALS.md` (G20 entry removed from Circled, added to Completed above G33); `README.md` (line 23 row, line 26 "Not yet implemented" phrase removed).
- Status line per coordinator Q1; acceptance cites contract `## Rejected` for typed errors (restored in `2056933`, Q2). Commit IDs checked against `git log` (all 18 wave-board IDs resolve).
- Link check: every relative link in the new and changed text resolves with `test -e` (14 links, all OK).
- Numbers and hashes copied from `criteria.json`, the measurement report and STATE; fixture, sidecar and criteria SHA-256s verified on disk.
- Deviations: (1) Circled section: G20 entry removed, but G22.2-C7 is also in that section, so the section keeps G22.2-C7 instead of the one-line "None." text from Q3; the coordinator should confirm whether G22.2-C7 stays circled. (2) Crops are listed under Not claimed without a typed error, because the contract defines none for crops.

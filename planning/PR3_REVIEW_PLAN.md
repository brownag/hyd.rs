# PR #3 review response plan (G20 surface energy balance)

Source: the CodeRabbit review of `546ebad` (CHANGES_REQUESTED). It has 19 findings: 1 major, 15 minor inline, 1 outside the diff and 2 nitpicks. Every finding below was checked against the code and the Fortran source. All 19 are valid in substance. None of them affects the parity results against Fortran.

Status: **approved 2026-12-09 (D-R1 to D-R4 as recommended) and executed locally.** Commits: `c4efee9` (F2), `604c5e2` (F3 and the new variants), `f66f8fc` (F5), `be22fb1` (F1), `6e869f7` and `210d2a6` (F6, F7, F8, N1, N2, plus `EnergyBalanceReport.corrected`), and `96b0320` (docs). Verification: cargo test 746 passed, 0 failed, 5 ignored; clippy and fmt are clean; Python 528 OK; the D-11 dump is identical (`4b0814…22e0bc`). Not yet pushed or posted.

## Decisions for you (D-R1 to D-R4)

| # | Finding | Options | Recommendation |
|---|---|---|---|
| D-R1 | F1 (major): nonzero `tInit` is classified as if `tInit=0` | (a) reject a nonzero `tInit` with a typed error; (b) pass `tInit` in and classify the way the source does | **(a).** `energy_meteo` also assumes `tInit=0` (D-18 era), so (b) needs a fresh audit of `MeteoInt(3)` with an offset start. That is out of scope for G20. |
| D-R2 | F4: `tPeriod>0` returns `HeatConfigError::SinusoidalTopNotSupported`, not the contract's `MeteoError::EnergyBalanceSinusoidalAirTemperatureUnsupported` | (a) fix the docs so they name the actual heat error; (b) add a mapping so the energy-balance path returns the meteo error | **(a).** The input is already rejected with a typed error. Only the documented variant is wrong, so the docs should follow the code. |
| D-R3 | F17: the contract says `Wind<=0` is supported, but deck validation rejects negative wind | (a) narrow the contract to `Wind>=0` (the `Wind=0` branch is reachable); (b) make validation mode-aware | **(a).** Negative wind is not physical, and the deck validator's rejection predates this work. |
| D-R4 | F6: the `rTop>vTop` counters do not count `UpdateEnergy` corrections | (a) relabel them as switching diagnostics and correct the doc; (b) record whether the correction branch actually ran, from `watflow_v_top` and `rTop>0` | **(b).** The measurement report's claim ("1094 steps where UpdateEnergy acts") is the useful number, so measure it properly. It touches the test support only. |

## Code changes (one `fix(meteo)`/`fix(heat)` commit each, plus one `test` commit)

| ID | File : line | Finding | Change | Verified |
|---|---|---|---|---|
| F1 | `meteo/forcing.rs:180`, `heat/vapor/driver.rs:496` | `iMetHour` is checked against the first endpoint measured from 0 | Per D-R1: reject `t_init != 0` under `lEnBal` with a new `MeteoError::EnergyBalanceNonzeroStartUnsupported`, at forcing construction or in the driver preflight, wherever the start time is known. Add a unit test. | yes: the comment at :176 says "`tInit` is taken as 0" |
| F2 | `heat/config.rs:151` | `new_energy_balance` accepts `l_vapor=false`; the solver and driver reject it later | Reject it at construction with a variant that names `l_vapor`. Add a test. | yes |
| F3 | `meteo/energy.rs:316` | `r_h` is 0 in the neutral branch when the measurement heights equal `zm` (0.1 cm), so the result is `Inf` | Return a typed error if `r_h` is non-finite or `<=0`, before `sens_flux`; the source order is otherwise unchanged. Fortran would divide by zero too, so this is ADR 0021 typed rejection, not an SD entry. | yes: `aero_res:105` |
| F5 | `meteo/forcing.rs:253` | Past the last record, `k` is clamped but `meteo_int` still extrapolates with the real `t`, so RH can go negative | For `t > t_atm[last]`, return the last record's values directly. Extend the test near :586 with distinct final-record values. | yes. The source would hit EOF here, so this path never occurs in Fortran. |
| F8 | `tests/vapor_met_enbal_parity.rs:741` | The closure test checks only the stored `Balance` | Also assert `rn - sens_flux - lat_evap + heat_fl` against the same `5e-5` bound. | yes |
| F7 | `tests/vapor_met_enbal_parity.rs:520` | The "all other steps" baseline includes the four steps after each boundary | Exclude `i..i+5` from `rest`. Rerun `measure_enbal` and update the record-boundary table. | yes |
| F6 | `tests/support/vapor_met.rs:632`, parity :498 | Per D-R4 | Add a `StepTrace` flag set when `r_top>0 && r_top>watflow_v_top` (the `UpdateEnergy` branch condition). Report its count and fix the doc numbers. | yes: `energy.rs:394` |
| N1 | `tests/vapor_met_enbal_parity.rs:667` | `measure_fields` and the asserting test duplicate the tolerance rule | Add one shared `field_error_and_bound` helper. | yes |
| N2 | `tests/vapor_met_enbal_parity.rs:155` | The test does not check non-print step durations | Assert each non-print step's `dt` equals the sidecar `dt` bitwise. | yes |

None of these changes touches the `lEnBal=false` path. The D-11 dump must stay identical, and bounds and criteria are unchanged (v10).

## Doc fixes (one `docs:` commit; planning-only edits in a `docs(planning):` commit)

| ID | File : line | Fix |
|---|---|---|
| F4 | `M6_ENERGY_BALANCE_CONTRACT.md:82` | Per D-R2: `tPeriod>0` gives `HeatConfigError::SinusoidalTopNotSupported` from `HeatConfig::new_energy_balance` |
| F11 | `M6_ENERGY_BALANCE_ACCEPTANCE.md:26-29, 103` | List rejections by entry point: `MeteoConfig`, `MetForcing::new`, `HeatConfig::new_energy_balance` (`tPeriod`, `l_vapor` after F2), the driver preflight and run-time retry, and the new F1 variant. Crops are forced by the source, not rejected. |
| F17 | `M6_ENERGY_BALANCE_CONTRACT.md:44` | Per D-R3: "`Wind>=0` (`Wind=0` takes the no-wind branch)" |
| F13 | `M6_ENERGY_BALANCE_CONTRACT.md:152` | The rebuilt `Reset` `vTop` is f64, cast to f32 by the driver. It does not round each coefficient (this matches the `atmospheric.rs:449` doc). |
| F14 | `M6_ENERGY_BALANCE_MEASUREMENT.md:59` | The `e13.5` floor at 10 MJ/m²/d is `5e-4`, not `5e-5`. The ratio at the `Rnl` worst step is about 46. Keep "maximum per-step ratio" separate from "ratio at the max-difference step". The conclusion (not print rounding) still holds. |
| F6 | `M6_ENERGY_BALANCE_MEASUREMENT.md:99-105` | New correction count from D-R4 |
| F7 | `M6_ENERGY_BALANCE_MEASUREMENT.md:107-121` | Rerun the "all other steps" column |
| F12, F15 | `M6_ENERGY_BALANCE_AUDIT.md:138, 200`; `MEASUREMENT.md:85, 131` | Escape the `\|` characters inside table cells |
| F9 | `EXECUTION_PLAN_34.md:305` | The met fields are checked at the 11 print times; the energy terms and closure are checked per step |
| F10 | `PROMPT_TEMPLATE_34.md:34, 68` | Mark the G-0 stop rule "superseded by D-17 (2026-12-08)" |
| F16 | `tasks/34.2.2.report.md:12`, `EXECUTION_PLAN_34.md:63`, `MEASUREMENT.md:22`, `tasks/34.5.1.todo.md:12, 28` | RUN_INF `dt` is printed `e13.5` (`OUTPUT.FOR` format 200), not `e12.5`. The parser already uses the correct width (`run_vapor_reference.py:351`), so only the docs change. |

## Verification

1. Run the targeted tests: `cargo test -p hydrus-core --release --test vapor_met_enbal_parity`; the `meteo::` and `heat::config` unit tests; and `measure_enbal` (ignored) for the doc numbers.
2. Run the full suites serially: `cargo test --workspace`, clippy `-D warnings`, `fmt --check`, and Python unittest.
3. Run the D-11 dump and check that it is byte-identical to `4b0814…22e0bc`.

## Posting (needs your go-ahead; these actions are outward-facing)

- Push the fix commits to `feat/energy-balance`.
- Reply to each of the 16 inline threads with a single line giving the fix commit, or for docs-only fixes, "corrected in `<sha>`". F17, N1 and N2 have no threads, so they go in one PR comment.
- Resolve the threads after the replies. Request a CodeRabbit re-review with `@coderabbitai review`.

## Execution

This is about 1–2 hours of work in two waves: the code fixes plus tests, then the docs that depend on the rerun numbers. I can do it inline, or as orchestration 35 with Sonnet and Haiku workers.

# M6 Energy Balance: `lEnBal=t` Measurement Report

- **Case:** `vapor_met_enbal_bare_soil_on` (4322 steps on Fortran's printed `RUN_INF.OUT` schedule, print times `24..240 h`; D-17 replay)
- **Fixture:** `reference/vapor_fortran/fixtures/vapor_met_enbal_bare_soil_on.json`, SHA-256 `eef76873f9f24d619c0802e90b5c1332c58d2d8187da0107d73dfc9e8c5ae69e`
- **Sidecar:** `reference/vapor_fortran/fixtures/vapor_met_enbal_bare_soil_on_meteo.json.gz`, SHA-256 `3ecbfcb3780fe51cf3da6e97d5ead4b128183211f610f25f91d6e47adf2798d7` (`rows` = `METEO.OUT`, `steps` = `RUN_INF.OUT`)
- **Fortran executable (both manifests):** `87969711f9241b836ad04e24c1987c46e58de2c035d09270ef5c0a33b0519638`
- **Criteria:** `reference/vapor_fortran/criteria.json` SHA-256 `ba0e5d5a6a0cef5e9159c07d7c72a8e245f4de62dd43f4950bcef7115f08d3a7` (current v9, applied unchanged)
- **Rust implementation:** `VaporWaterHeatDriver::step_atmospheric_energy_balance` (34.4.1, `95c5ae9`); harness `crates/hydrus-core/tests/vapor_met_enbal_parity.rs`, run loop `crates/hydrus-core/tests/support/vapor_met.rs`
- **Structural tests:** `cargo test -p hydrus-core --release --test vapor_met_enbal_parity`
- **Measurement command:** `cargo test -p hydrus-core --release --test vapor_met_enbal_parity -- --ignored --nocapture measure_enbal` (writes `.development/34.5.1/measurement.json`, `measurement.txt`, `per_step.csv`; untracked)
- **Gate:** input to Gate **G-1** (D-5). Nothing here asserts a bound; the numbers are as measured.

## Run Cost

The enbal Rust run (4322 steps, two passes each, release) takes `0.37 s` of wall clock inside the test; the whole structural file finishes in `0.37 s` (the gzip sidecar is decompressed through `python3`). The measurement test adds no measurable time. Wave 6 asserting tests are cheap in release.

## Structural Checks

- Fixture, sidecar and executable pins hold; the four deck files match both manifests' `input_sha256`.
- `rows` = `steps` = 4322; Rust runs all 4322 steps with no driver error and no water retry.
- Every print time `24, 48, ..., 240` is hit bitwise (`step.time.to_bits() == tPrint.to_bits()`).
- Step-1 `dtMaxT` (reported, not asserted): pass 1 `0.0385575 h`, pass 2 `0.0556152 h` against Fortran's step-2 `dt` (`dtOpt`) `0.055615 h`. Pass 2 reproduces `dtOpt` (to the `e13.5` print); pass 1 (`0.03856`) does not, because it is evaluated on the pass-one temperature estimate. Step 1 itself is replayed with `dt = 0.1 h` as printed.

## Existing Met Fields (12) Under the Current Bounds

Rule as in `vapor_met_parity.rs`: `bound = max(absolute + relative*|ref|, fraction*max|ref| over field/time)`, raised by the float32 temperature-precision term for fields that carry `ulp_multiple`. 41 nodes x 11 time points (`0, 24..240 h`) = 451 rows per field. `Max err/bound` is the worst `|c-r|/bound` over all rows (1.0 = at the bound). Depth is the fixture node depth (cm).

| Field | Rows | Fails | Max abs | At t (h), depth | Max rel | At t (h), depth | Max err/bound | At t (h), depth |
|---|--:|--:|--:|---|--:|---|--:|---|
| `con` | 451 | 0 | 8.845e-07 | 144.0, -5.0 | 1.114e-03 | 216.0, -0.0 | 0.014 | 192.0, -0.0 |
| `con_lt` | 451 | 0 | 6.640e-07 | 168.0, -5.0 | 8.379e-04 | 216.0, -0.0 | 0.011 | 192.0, -0.0 |
| `con_vh` | 451 | 0 | 2.480e-13 | 216.0, -0.0 | 2.251e-04 | 216.0, -0.0 | 0.011 | 216.0, -0.0 |
| `con_vt` | 451 | 0 | 2.085e-07 | 240.0, -0.0 | 1.891e-04 | 240.0, -0.0 | 0.009 | 240.0, -0.0 |
| `head` | 451 | 0 | 2.114e-01 | 216.0, -0.0 | 2.678e-04 | 216.0, -0.0 | 0.013 | 216.0, -0.0 |
| `liquid_moisture` | 451 | 0 | 5.452e-05 | 216.0, -1.0 | 3.897e-04 | 240.0, -0.0 | 0.052 | 216.0, -1.0 |
| `temperature_c` | 451 | 0 | 5.991e-03 | 240.0, -2.0 | 3.089e-04 | 192.0, -36.0 | 0.120 | 240.0, -2.0 |
| `v_liquid` | 451 | 0 | 1.728e-06 | 24.0, -1.0 | 6.479e-03 | 168.0, -11.0 | 0.056 | 168.0, -11.0 |
| `v_total` | 451 | 0 | 1.498e-06 | 240.0, -0.0 | 7.653e-03 | 168.0, -11.0 | 0.056 | 168.0, -11.0 |
| `v_vap_iso` | 451 | 0 | 2.279e-10 | 216.0, -0.0 | 5.649e-04 | 216.0, -0.0 | 0.028 | 216.0, -0.0 |
| `v_vap_term` | 451 | 0 | 3.182e-07 | 240.0, -0.0 | 2.356e-02 | 120.0, -4.0 | 0.057 | 120.0, -4.0 |
| `v_vapor` | 451 | 0 | 3.749e-07 | 240.0, -0.0 | 2.346e-02 | 120.0, -4.0 | 0.057 | 120.0, -4.0 |

**All 12 fields pass their current bounds (0 failing rows of 5412).** The tightest is `temperature_c` at `0.120` of its bound, then `v_vap_term`/`v_vapor`/`v_liquid`/`v_total` at `0.056-0.057`. No existing bound is at risk, and none is proposed for change.

## METEO.OUT Energy Terms, Per Step (Rust f32 vs Fortran `e13.5`, MJ/m2/d)

Signed difference is Rust minus Fortran. `Max rel` is `|d|/|Fortran|` over steps with a nonzero Fortran value; it is dominated by zero crossings and is not a usable gate. `Max abs / Fortran max` divides by the largest `|Fortran|` value of the term over the run.

| Term | Max abs | Step (t h) | Rust / Fortran | Max rel | Step (t h) | p50 | p90 | p99 | max | Fortran max abs | Max abs / Fortran max |
|---|--:|---|---|--:|---|--:|--:|--:|--:|--:|--:|
| `rns` | 0.1247 | 3444 (191.3) | 9.4994 / 9.6241 | 1 | 3228 (179.29) | 0 | 0.0463 | 0.0947 | 0.125 | 85.767 | 1.45e-03 |
| `rnl` | 0.02321 | 4049 (224.9) | -10.669 / -10.692 | 0.0226 | 2202 (122.28) | 0.00056 | 0.00331 | 0.00669 | 0.0232 | 16.728 | 1.39e-03 |
| `rn` | 0.1212 | 3444 (191.3) | -0.82631 / -0.70506 | 13.5 | 3433 (190.69) | 0.00139 | 0.0435 | 0.0912 | 0.121 | 70.287 | 1.73e-03 |
| `sens_flux` | 0.06303 | 1087 (60.458) | 1.093 / 1.03 | 64.7 | 1632 (90.742) | 0.000293 | 0.00576 | 0.0183 | 0.063 | 10.942 | 5.76e-03 |
| `lat_evap` | 0.1847 | 4194 (232.96) | 6.9494 / 6.7647 | 0.0302 | 2150 (119.47) | 0.00184 | 0.0132 | 0.0645 | 0.185 | 32.52 | 5.68e-03 |
| `heat_fl` | 0.1734 | 4194 (232.96) | 14.009 / 13.836 | 20.9 | 2382 (132.29) | 0.00312 | 0.0401 | 0.0902 | 0.173 | 44.327 | 3.91e-03 |
| `balance` | 1.526e-05 | 1447 (80.454) | 7.6294e-06 / -7.6294e-06 | 59.7 | 1487 (82.678) | 9.54e-07 | 3.81e-06 | 1.14e-05 | 1.53e-05 | 1.5259e-05 | 1.00e+00 |

All six physical terms agree to `0.14%-0.58%` of their peak magnitude at the worst step and to far less at the median. The `e13.5` print floor of the Fortran columns (half a unit in the fifth significant digit) is `5e-4` at 10 MJ/m2/d. At each term's maximum-difference step the difference is well above that floor (`Rnl`: `0.0232` against a floor of `5e-4` at `-10.692`, about `46` times), so the differences are not print rounding. The helper's `max_abs_over_e135_floor` (`2.8e3` for `Rnl` to `2.3e6` for `Rn`) is the maximum per-step ratio over all steps; it occurs where the Fortran value, and so its floor, is small, not at the maximum-difference step. Rust values are f32 as in the source (D-4).

## Systematic Sign or Offset

| Term | Mean signed diff | OLS slope (Rust on Fortran) | OLS intercept | Sign agree / opposite (both nonzero) |
|---|--:|--:|--:|---|
| `rns` | -0.00026 | 1.000023 | -0.000699 | 2072 / 0 |
| `rnl` | 0.000235 | 1.000003 | 0.000264 | 4322 / 0 |
| `rn` | -2.49e-05 | 1.000022 | -0.000214 | 4322 / 0 |
| `sens_flux` | -0.000209 | 0.999977 | -0.000238 | 4320 / 2 |
| `lat_evap` | 0.000773 | 1.000000 | 0.000773 | 4322 / 0 |
| `heat_fl` | 0.000587 | 0.999979 | 0.00056 | 4320 / 2 |
| `balance` | 2.06e-08 | 0.082506 | 2.23e-08 | 1031 / 961 |

- **No sign flip, no scale error, no constant offset** in any physical term: slopes are `1.0000 +- 2.5e-5`; mean signed differences are `<= 7.8e-4 MJ/m2/d` (against p99 differences of `0.02-0.09`), so the errors are close to zero-mean. Nothing was changed to fit.
- `Rns`, `Rnl`, `Rn`, `LatEvap` agree in sign on every step where both are nonzero. `SensFlux` and `HeatFl` have 2 opposite-sign steps each, at steps 1500 and 1632 (`SensFlux`: `-0.0056` vs `+0.0045`, `+0.0132` vs `-0.0002`) and 1199 and 2382 (`HeatFl`: `-0.0234` vs `+0.0253`, `+0.0224` vs `-0.0011`), all near zero crossings.
- `Rns` has one step where Rust is exactly `0` and Fortran `0.0138` (step 3228, `t = 179.29 h`): a sunset edge, `|d| = 0.0138`.
- `Balance` is the residual of the other columns. Its Rust-vs-Fortran difference is noise, not a trend (slope `0.083`, `1031` agreeing and `961` opposite signs): both sides sit on the f32 granularity of the sum (`7.6e-6`, `1.5e-5` steps).

### Shape of the largest differences
The max abs difference of `Rns`/`Rn` grows through the 24 h print interval (max over steps by hour of day: `0.010` in hour 0, `0.048` at hour 7-9, `0.095` at hour 16, `0.125` at hour 23) and restarts at each print time. This mirrors the replay time error below: the Rust time drifts from Fortran's printed time because the printed `dt` carries 5 significant digits, and the drift is reset at every print-aligned step. The `Rad` series changes by up to `700 MJ/m2/d` per hour between records at the fastest edge (Fortran rows), so a time error of `2.5e-4 h` corresponds to `0.17 MJ/m2/d`, the same order as the measured `0.12-0.18`. This is a correlation from the data, not a separate experiment; the report does not correct the replay.

## Balance Closure

| Series | p50 | p90 | p99 | max | mean |
|---|--:|--:|--:|--:|--:|
| Rust `\|Balance\|` | 9.54e-07 | 3.81e-06 | 7.63e-06 | 1.53e-05 | 1.34e-06 |
| Fortran `\|Balance\|` | 9.54e-07 | 3.81e-06 | 7.63e-06 | 1.53e-05 | 1.28e-06 |

Closure is at f32 resolution for both: the maximum `|Balance|` is `1.526e-5 MJ/m2/d` for Rust and for Fortran, against column values of order `10`. The distributions agree at p50, p90 and p99 (`9.54e-7`, `3.81e-6`, `7.63e-6`); the means are `1.34e-6` (Rust) and `1.28e-6` (Fortran).

## `dtMaxT`, Replayed Step and Replay Time Error

- Fortran `dtOpt` (step-2 `dt`, constant plateau for 4218 steps): `0.055615 h`; replayed steps are `0.032237-0.1 h`.
- Rust `dtMaxT` pass 2 (the committed pass): p50 `0.1572`, p90 `0.5199`, min `0.0261`, max `1.1123 h`. Pass 1: p50 `0.1327`, min `0.0251`, max `1.1123 h`.
- `dtMaxT` / replayed `dt`: pass 2 p50 `2.83`, p90 `9.35`, min `0.469`; the maximum is `20.0000007`, i.e. `dtMaxT` saturates at `1.1123 h = 20 x 0.055615`.
- Steps where `dtMaxT < replayed dt`: pass 2 `920` of 4322, pass 1 `1170`. Fortran's schedule stays on the first-call `dtOpt` plateau on those steps, so `dtMaxT` does not drive the later steps there (D-3: diagnostic only).
- At plateau steps, pass-2 `dtMaxT / dtOpt`: p50 `2.84`, min `0.469`.
- **Replay time error** `max |t_rust - t_fortran_printed|` = `2.510e-04 h` (step 4321); p50 `1.05e-04`, p99 `2.30e-04`. It accumulates within each print interval and is exactly `0` at each print time. Largest `|dt_rust - dt_printed|` = `2.070e-04 h` (step 2161, a print-alignment step).

## Top Mode (`KodTop`) and `rTop`

`UpdateEnergy` corrects only when `rTop > 0` and `rTop > vTop`, with `vTop` the WATFLOW value (ADR 0024), so the top-mode sequence matters.

- Rust `kod_top` sign vs Fortran `RUN_INF` `KodT` sign: **6 of 4322 steps disagree** (steps 1086, 1426, 1441, 1913, 1931, 1949). Each is a single isolated step at a switch edge where Rust `rTop` and `vTop` are close (step 1086: `rTop 0.026906`, `vTop 0.026360`; step 1426: `0.011923`, `0.011819`).
- Flux-mode steps: Rust `3228`, Fortran `3232`. Sign changes: Rust 186, Fortran 186 (the same switch count; the switches occur within one step of each other).
- Rust pass-two `rTop` (cm/h): min `-0.0985`, p50 `0.0132`, p90 `0.0489`, max `0.0708`. Switching diagnostic (accepted-state `rTop` against the switching `vTop`, not the `UpdateEnergy` condition): `rTop > vTop` on `3400` steps, `1094` of them in head mode.
- `UpdateEnergy` corrections, counted from the driver's `EnergyBalanceReport.corrected` (the terms changed): pass one `2975` steps, pass two `1921` steps (`1094` in head mode, `827` in flux mode).

## Record-Boundary Check (open risk, descriptive)

Record times are `24, 48, 72, 96, 120, 144, 168, 192, 216, 240` h. Nine steps start exactly at a record time (steps 432, 864, 1296, 1729, 2162, 2594, 3026, 3458, 3890; the tenth record, 240 h, ends the run). The table gives the signed Rust-minus-Fortran difference on those nine steps, the abs-difference max on them, on the four steps after each, and on all other steps. The three groups are disjoint: "all other steps" excludes the boundary steps and the four steps after each.

| Term | Signed diff at the nine boundary steps | Max abs, boundary steps | Max abs, next 4 steps | Max abs, all other steps |
|---|---|--:|--:|--:|
| `rns` | 0.0000, 0.0000, 0.0000, 0.0000, 0.0000, 0.0000, 0.0000, 0.0000, 0.0000 | 0 | 0.00134 | 0.125 |
| `rnl` | 0.0002, 0.0002, 0.0007, 0.0004, -0.0003, 0.0005, -0.0003, 0.0004, 0.0003 | 0.000665 | 0.00194 | 0.0232 |
| `rn` | 0.0002, 0.0002, 0.0007, 0.0004, -0.0003, 0.0005, -0.0003, 0.0004, 0.0003 | 0.000665 | 0.00194 | 0.121 |
| `sens_flux` | -0.0000, 0.0000, -0.0002, -0.0001, 0.0001, -0.0000, -0.0000, -0.0000, 0.0000 | 0.000163 | 0.0024 | 0.063 |
| `lat_evap` | -0.0007, -0.0006, -0.0022, -0.0005, 0.0010, -0.0002, -0.0004, -0.0005, -0.0008 | 0.00215 | 0.0376 | 0.185 |
| `heat_fl` | -0.0014, -0.0004, -0.0026, -0.0012, 0.0013, -0.0001, -0.0002, -0.0012, -0.0016 | 0.00258 | 0.0344 | 0.173 |
| `balance` | 0.0000, 0.0000, 0.0000, 0.0000, 0.0000, -0.0000, -0.0000, -0.0000, 0.0000 | 2.86e-06 | 1.91e-06 | 1.53e-05 |

The steps right after each 24 h record boundary are not worse than the rest: their differences (`<= 2.6e-3` for every term on the boundary step itself, `<= 0.038` over the next four steps) are well below the run-wide maxima, with no consistent sign. The risk (the record window chosen when `t` equals a record time decides the step-valued `Rad`, `SunHours`, `Prec`) shows no signature in these terms at the nine boundaries. The report neither tunes nor changes code on this basis.

## Bound Options for Gate G-1

Measured maxima (MJ/m2/d): `Rns 0.1247`, `Rnl 0.0232`, `Rn 0.1212`, `SensFlux 0.0630`, `LatEvap 0.1847`, `HeatFl 0.1734`; Rust `|Balance|` max `1.526e-5`. Rust-vs-Fortran bounds on the per-step absolute difference. The margin is `bound / measured max`.

| Option | Rule | Rns | Rnl | Rn | SensFlux | LatEvap | HeatFl |
|---|---|---|---|---|---|---|---|
| A (tight) | `1.25 x` max, 2 sig. digits | 0.16 (1.28x) | 0.030 (1.29x) | 0.15 (1.24x) | 0.080 (1.27x) | 0.23 (1.25x) | 0.22 (1.27x) |
| B | `2 x` max | 0.25 (2.0x) | 0.047 (2.0x) | 0.25 (2.1x) | 0.13 (2.1x) | 0.37 (2.0x) | 0.35 (2.0x) |
| C (peak-scaled) | `1%` of the Fortran peak `\|value\|` (`abs_reference` style) | 0.858 (6.9x) | 0.167 (7.2x) | 0.703 (5.8x) | 0.109 (1.74x) | 0.325 (1.76x) | 0.443 (2.6x) |

`Balance` closure (gate `|Balance| <=` on the Rust series, not on Rust-minus-Fortran, which is noise): A `3e-5` (2.0x), B `5e-5` (3.3x), C `1e-4` (6.6x); the Fortran maximum is the same `1.526e-5`.

Notes for the decision: Option A leaves little room for a different `dt` replay and is tied to this one run's time-error pattern (the dominant driver of the max differences, see above). Option C is the loosest and is the only one scale-relative; `SensFlux` and `LatEvap` have the smallest margin under it. A bound on `Balance` closure alone does not test agreement with Fortran, only internal consistency.

## Existing-Field Status for the User

No existing met field fails its current bound; no loosening is proposed or needed.

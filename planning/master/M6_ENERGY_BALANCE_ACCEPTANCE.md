# M6 energy-balance (`lEnBal`) acceptance (orchestration 34, task 34.7.1)

Status: **accepted, 2026-12-08, on the criteria v10 gates (orchestration 34). Goal G20 is Completed.** The user approved the
bounds at Gate G-1 (D-13) and chose the replay schedule at Gate G-0 (D-17). Merging to `main` is a separate user action.
The exceptions below are limits of this acceptance, not open defects in the accepted path.

Basis: [M6_ENERGY_BALANCE_CONTRACT.md](M6_ENERGY_BALANCE_CONTRACT.md) (Supported, Rejected, Order, Precision, vTop, Time step),
[M6_ENERGY_BALANCE_MEASUREMENT.md](M6_ENERGY_BALANCE_MEASUREMENT.md) (task 34.5.1 measurement),
[ADR 0024](../../docs/decisions/0024-read-the-watflow-vtop-in-updateenergy.md),
[EXECUTION_PLAN_34.md](../EXECUTION_PLAN_34.md) decisions D-1 to D-18, [STATE_34.md](../STATE_34.md) task reports,
[SD-007](../../docs/FORTRAN_SOURCE_DEFECTS.md) and criteria v10 ([criteria.json](../../reference/vapor_fortran/criteria.json),
SHA-256 `48b2b5fa802d3c507df7a044110fe88571682f8ddbe9c2139925f25bb462b7a9`).

## Accepted selection

| Item | Accepted value |
|---|---|
| Meteorological input | `Meteo.in`, hourly interpolation (`lMetDaily=f`, `MeteoInt(3)`), `iRadiation=1`, `iSunSh=0`, `iMetHour=0` |
| Energy balance | `lEnBal=t`: `Evapor`, `AeroRes`, `RadLongNet1`, `UpdateEnergy` in f32 in source order (D-4); `METEO.OUT` format 110 |
| Crop | Bare soil (`iCrop=0`, forced by `lEnBal`) |
| Heat upper boundary | Flux top, `kTopT=-1` (forced by `lEnBal`); `dtMaxT` reported, not applied |
| Upper water boundary | Atmospheric (`KodTop=-4`, `TopInF=t`), switching between flux and head |
| Lower boundary | Fixed head |
| Vapor | On, `iCampbell=0` |

Everything outside this selection stays rejected with the typed errors in the contract's `## Rejected` section, by
entry point:

- `MeteoConfig`: `EnergyBalanceDailyMeteoUnsupported`, `EnergyBalanceRadiationUnsupported`,
  `EnergyBalanceSunshineUnsupported`; negative wind fails deck validation (`NegativeWindSpeed`).
- `MetForcing::new`: `EnergyBalanceHourlyRadiationUnsupported`.
- `HeatConfig::new_energy_balance`: `HeatConfigError::SinusoidalTopNotSupported` (`tPeriod>0`) and
  `HeatConfigError::VaporNotSupported` (`lVapor=f`).
- Driver (`step_atmospheric_energy_balance`): `VaporDriverError::Preflight` for a heat config, forcing or deck without
  `lEnBal`; `EnergyBalanceNonzeroStartUnsupported` (`tInit != 0`, pass 0); `EnergyBalanceWaterRetryUnsupported` at run
  time.
- `evapor`: `EnergyBalanceAerodynamicResistanceInvalid`; it also checks the selectors above, including
  `EnergyBalanceSinusoidalAirTemperatureUnsupported`, but the driver passes `tPeriod=0` because the heat configuration
  has already rejected `tPeriod>0`.

Crops are not rejected: `lEnBal` forces `iCrop=0` in the source. `SurfaceEnergyBalanceUnsupported` is retired.

## Evidence

Case `vapor_met_enbal_bare_soil_on`: 4322 steps on Fortran's printed `RUN_INF.OUT` schedule (replay, D-17), print times
`24..240 h`, a copy of `vapor_met_bare_soil_on` with only `lEnBal` changed to `t`.

| Item | Value |
|---|---|
| Fixture `vapor_met_enbal_bare_soil_on.json` | SHA-256 `eef76873f9f24d619c0802e90b5c1332c58d2d8187da0107d73dfc9e8c5ae69e` |
| Sidecar `vapor_met_enbal_bare_soil_on_meteo.json.gz` (`rows` = `METEO.OUT`, `steps` = `RUN_INF.OUT`) | SHA-256 `3ecbfcb3780fe51cf3da6e97d5ead4b128183211f610f25f91d6e47adf2798d7` |
| Pinned Fortran executable (both manifests) | SHA-256 `87969711f9241b836ad04e24c1987c46e58de2c035d09270ef5c0a33b0519638` |
| Criteria v10 | SHA-256 `48b2b5fa802d3c507df7a044110fe88571682f8ddbe9c2139925f25bb462b7a9` |

### Criteria v10 entries (D-13, Gate G-1)

Each is gated per step over the 4322 replayed steps. Units MJ/m2/d, relative 0, scale `none`.

| Check | Rule | Bound | Measured max |
|---|---|---|---|
| `meteo_energy_rns` | `\|rust - fortran\| <=` | 0.25 | 0.1247 |
| `meteo_energy_rnl` | `\|rust - fortran\| <=` | 0.047 | 0.02321 |
| `meteo_energy_rn` | `\|rust - fortran\| <=` | 0.25 | 0.1212 |
| `meteo_energy_sens_flux` | `\|rust - fortran\| <=` | 0.13 | 0.06303 |
| `meteo_energy_lat_evap` | `\|rust - fortran\| <=` | 0.37 | 0.1847 |
| `meteo_energy_heat_fl` | `\|rust - fortran\| <=` | 0.35 | 0.1734 |
| `meteo_energy_balance_closure` | `\|Balance_rust\| <=` on every Rust step | 5e-5 | 1.526e-5 |

The measured maxima are from the measurement report (Rust minus Fortran for the six terms, Rust `|Balance|` for closure).
Measured values are the report's `e13.5`-printed comparison.

### Existing met fields

The 12 existing met fields of the enbal case pass their unchanged bounds (`vapor_met_parity.rs` rules): 0 failing rows of
5412. Worst error over bound is `temperature_c` at 0.120, then `v_vap_term`, `v_vapor`, `v_liquid` and `v_total` at 0.056 to
0.057. No existing bound changed (D-13).

### Tests and commits

- Test file: `crates/hydrus-core/tests/vapor_met_enbal_parity.rs` (4 structural tests, 3 asserting tests from 34.6.1:
  `enbal_met_fields_pass_existing_criteria`, `enbal_energy_terms_match_fortran_per_step`,
  `enbal_balance_closure_on_every_rust_step`; one `#[ignored]` measurement test, `measure_enbal`).
- Release: `vapor_met_enbal_parity` 7 passed and 1 ignored; `vapor_met_parity`, `vapor_met_balance` and
  `vapor_met_tlevel_parity` unchanged. Workspace at wave 6: `cargo test` 744 passed, 0 failed, 5 ignored.
- Commits (wave board, `git log`): 34.1.1 `c57ccf2`; 34.1.2 `a936bca`; 34.2.1 `558543d`, `995258f`, `c94d33c`, `3268916`;
  34.2.2 `e7435af`, `767a668`; 34.3.1 `f37e6df`; 34.3.2 `463cc34`; 34.3.3 `72fa9e6`; 34.4.1 `1774a55`, `95c5ae9`;
  34.5.1 `42abc22`, `f6b2ec8`, record `e67bbad`; 34.6.1 `1f83f7c`.

## Exceptions

1. **Replayed Fortran step schedule (D-17, Gate G-0).** Under `lEnBal`, Fortran's steps are not a 0.1 h grid: `dtMaxT` caps
   `dtOpt` at the first `TmCont` call (`TIME.FOR:8-10`). The Rust driver replays the printed `RUN_INF.OUT` schedule. The
   replay time error is at most `2.510e-04 h` (reset at each print time). The measurement report discloses it.
2. **`dtMaxT` is a diagnostic only (D-3).** It is reported, never used to change `dt`. No step controller is added.
3. **SD-007 reproduced.** `Evapor` passes model time unconverted into `DayNo` (`TIME.FOR:981`, `:1006`). The port reproduces
   it, tagged, with pinning test `meteo::energy::tests::source_defect_sd007_evapor_day_number_uses_model_time`.
4. **`xLatent` in f32 (D-14).** Ported as a private f32 `x_latent_f32` in `meteo/energy.rs`, following `TEMPER.FOR:310`.
5. **`vTop` from the start-of-last-iteration state (D-15, ADR 0024).** `UpdateEnergy` reads the `WatFlow` `vTop` of the last
   Picard iterate, not `trial_v_top` and not the reported `TLInf` value.
6. **Isolated top-mode disagreements.** The Rust `KodTop` sign disagrees with Fortran `RUN_INF.OUT` on 6 of 4322 steps
   (steps 1086, 1426, 1441, 1913, 1931, 1949). Each is a single step at a switch edge where `rTop` and `vTop` are close.
   Flux-mode switch counts agree (186 each).
7. **`tInit=0` for `iMetHour`.** Approved in 34.4.1; the hourly-radiation branch is selected by the first-record test.
8. **Iteration history differs.** Rust solves to tolerance; Fortran stops after at most two Picard iterations.

## Not claimed

Each of these stays rejected or unimplemented. The typed error comes from the contract's `## Rejected` section.

- Adaptive time stepping on the met path (G31).
- `lMetDaily=t`: `EnergyBalanceDailyMeteoUnsupported`.
- `iRadiation` 0 or 2: `EnergyBalanceRadiationUnsupported`.
- `iSunSh` other than 0: `EnergyBalanceSunshineUnsupported`.
- `iMetHour=1`: `EnergyBalanceHourlyRadiationUnsupported`.
- `tPeriod>0`: `HeatConfigError::SinusoidalTopNotSupported` (from `HeatConfig::new_energy_balance`).
- `tInit != 0`: `EnergyBalanceNonzeroStartUnsupported`.
- `lVapor=f`: `HeatConfigError::VaporNotSupported`.
- Negative wind: `NegativeWindSpeed` (deck validation).
- Water-step retries under `lEnBal`: `EnergyBalanceWaterRetryUnsupported`.
- Crops (`lEnBal` forces `iCrop=0`); no typed error is defined for this in the contract.

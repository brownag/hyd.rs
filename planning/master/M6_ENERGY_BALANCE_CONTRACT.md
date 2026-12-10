# M6 energy-balance (`lEnBal`) source contract

Status: **scope and source contract, 2026-12-08** (task 34.2.1). Numerical criteria are not set here: they are
approved after measurement at Gate G-1 (plan 34 D-5).
Governing plan: [EXECUTION_PLAN_34.md](../EXECUTION_PLAN_34.md) (D-1 to D-16).
Source audit: [M6_ENERGY_BALANCE_AUDIT.md](M6_ENERGY_BALANCE_AUDIT.md); row ids (E, G, C, L, A, U, T, M) below are the
audit's. Decision record: [ADR 0024](../../docs/decisions/0024-read-the-watflow-vtop-in-updateenergy.md).
Extends [M6_VAPOR_CONTRACT.md](M6_VAPOR_CONTRACT.md); not a rewrite of it. Source defects:
[FORTRAN_SOURCE_DEFECTS.md](../../docs/FORTRAN_SOURCE_DEFECTS.md) (SD-007).

Anchors are `FILE.FOR:line` in `src_reference/` (the audit's exact lines, not the plan's approximate ones).

## Source map

| Routine/site | Pinned source | Contract |
|---|---|---|
| `lEnBal` side effects | `HYDRUS.FOR:251,268` | `iCrop=0`; `kTopT=-1` (flux top). |
| Per-pass block | `HYDRUS.FOR:403-499` | `Evapor` before `WatFlow`; `UpdateEnergy` after; `Temper` reads the mutated `HeatFl`. |
| `Evapor` | `TIME.FOR:913-1062` | Surface energy balance: `rTop`, `HeatFl`, `Evap`, `SensFlux`, `Const`. |
| `RadGlobal`, `Cloudiness` | `TIME.FOR:672-689`, `:698-721` | Ported in `meteo/radiation.rs`. |
| `RadLongNet1` | `TIME.FOR:1068-1082` | New (Brutsaert); not `RadLongNet`. |
| `AeroRes` | `TIME.FOR:1088-1159` | New. |
| `UpdateEnergy` | `TIME.FOR:1166-1218` | New; writes `METEO.OUT` format 110. |
| `Temper` under `lEnBal` | `TEMPER.FOR:25,58-70,166-171,249-261` | Flux top with `HeatFl` once; `dtMaxT` diagnostic. |
| `MeteoInt(3)` | `TIME.FOR:420-424,894-903`; `HYDRUS.FOR:451-456` | Interpolation per step; the post-`WatFlow` call only on a retry. |
| `WatFlow` `vTop` | `WATFLOW.FOR:293`, `:400-407` | See `## vTop`. |

## Supported

All items must hold together. The last column gives the audit ids.

| Flag / selector | Pinned value | Anchor / audit id |
|---|---|---|
| `lWat lTemp lMeteo lVapor` | `t t t t`; one domain; van Genuchten `iModel=0` | M6 vapor contract |
| `lEnBal` | `t` (the new supported selection) | `INPUT.FOR:966`; M10 |
| `lMetDaily` | `f` (hourly interpolation, `MeteoInt(3)`) | E2; M3-M6 |
| `iRadiation` | `1` | E8 (`.ne.2` block), E10-E12 |
| `iSunSh` | `0` (sunshine hours) | C1 |
| `iMetHour` | `0`, derived: first record `tAtm(1)-tInit > 0.9999*TTConv` (`TIME.FOR:500-505`) | E13c; `RadH` is the hourly distribution of the daily `Rad` (E13a) |
| `tPeriod` | `0` (heat record, `SELECTOR.IN:41` second field); `TempA=TMean` | E2; `tTopA=tTop` |
| `iCrop` | `0` (forced by `lEnBal`); bare soil | `HYDRUS.FOR:251`; M8 |
| `kTopT` | forced to `-1` by `lEnBal`; the input value is not used | T4, T6, T7 |
| `iCampbell` | `0` (as the vapor contract) | |
| Wind | `Wind>=0` (`Wind>0` and the `Wind=0` no-wind branch); negative wind is rejected by deck validation (`MeteoError::NegativeWindSpeed`) | A2, A13 |
| Top water boundary | atmospheric, `KodTop=-4` start, `TopInf=t`, `WLayer=f` | `## vTop` |
| Time stepping | `dtMaxT` reported, not applied | `## Time step` |
| `Prec` | source-signed `Prec` is passed to `Evapor` | E24c; `## Order` |

Kernel branches that are ported but not exercised by the evidence case ("supported, not exercised by the fixture";
unit tests only):

| Audit id | Branch | Why not exercised |
|---|---|---|
| E14a, E14c | `Albedo=0.25` (`ThetaT<=0.1`); `Albedo=0.35-ThetaT` (`0.1<ThetaT<=0.25`) | `theta>=0.1126` with `hCritA=-1000`; E14c is trajectory-dependent |
| E19b | `r_s=10*exp(35.63*(0.15-ThetaT))` | trajectory-dependent (`hNew(NumNP)<=-412.3 cm`) |
| E22b | the `Evap=max(0,...)` clamp | trajectory-dependent |
| L5, L6 | `EpsiA` limits; `EpsiS=1` for `ThetaT>0.5556` | L6 unreachable with `ths=0.43` |
| A3 | neutral branch `abs(TKelvS-TKelvA)<0.01` | trajectory-dependent |
| A6 | `r_v` clamps (`rvMin`, `rvMax`) | trajectory-dependent |
| A8, A9, A10 | unstable, stable, `zeta>=1` stability branches | trajectory-dependent |
| A11 | `zeta=0` (no `psi` update) | cannot occur after the `0.01 K` test of A3 |
| A13 | no wind, `Wind<=0`: `r_v=THeight/DiffT` | `Wind>0` in the case |
| U2-U10 | the `UpdateEnergy` correction (`rTop>0` and `rTop>vTop`; `abs(vTop)>0`) | trajectory-dependent; U5 `vTop=0` only if exactly 0 |
| E24c | `Prec<0` sign (see `## Order`) | `Prec>=0` in the case |

Reached rows ("R" in the audit) appear here or in `## Order`: E1, E2, E4, E5, E7, E8, E9-E11, E13a, E13c, E14b, E14d,
E16-E18, E19a, E20, E21, E22a, E22c-E24d; G1-G7; C1; L1-L4, L7; A1, A2, A4, A5, A7, A12; U1, U11-U13, U15; T1, T2, T4,
T6-T10; M1-M6, M8-M10. E21b is a commented-out line (`TIME.FOR:1042`), not code, and E14d is the note that the `Meteo.in` albedo is overwritten.

## Rejected

Each unreached branch that the port does not implement raises a typed error. The variants are new members of
`MeteoError` (`crates/hydrus-core/src/meteo/mod.rs`); the existing `SurfaceEnergyBalanceUnsupported` (`:57`) is retired
when `lEnBal` becomes supported. Tasks 34.3.1 and 34.4.1 copy these names verbatim.

| Variant (verbatim) | Audit ids | Trigger | Raised |
|---|---|---|---|
| `MeteoError::EnergyBalanceDailyMeteoUnsupported` | E6, E15, U14, M8 (`SetDayMet`) | `lMetDaily=t` | configuration, `MeteoConfig` |
| `MeteoError::EnergyBalanceRadiationUnsupported` | E8 else, E12a, E13a (second operand) | `iRadiation != 1` (`0` or `2`) | configuration, `MeteoConfig` |
| `MeteoError::EnergyBalanceSunshineUnsupported` | E12b, E13b, C2, C3, C4 | `iSunSh != 0` (`1`, `2` or `3`) | configuration, `MeteoConfig` |
| `MeteoError::EnergyBalanceHourlyRadiationUnsupported` | E13d | `iMetHour=1`: first record `tAtm(1)-tInit <= 0.9999*TTConv` | forcing construction, `MetForcing::new` |
| `MeteoError::EnergyBalanceSinusoidalAirTemperatureUnsupported` | E3, T11 | `tPeriod > 0` | `evapor` only. On the driver path `tPeriod > 0` is rejected earlier by `HeatConfig::new_energy_balance` with `HeatConfigError::SinusoidalTopNotSupported` (amended in the PR #3 review) |
| `MeteoError::EnergyBalanceWaterRetryUnsupported` | M7 | a water-step retry under `lEnBal`: `VaporWaterTrial.retries > 0` (the source's `dt/3` retry, after which `MeteoInt(3)` at `HYDRUS.FOR:452` can fire; audit section 5) | run time, at the point of use in the driver |
| `MeteoError::EnergyBalanceNonzeroStartUnsupported` | E13c | `tInit != 0` (the `iMetHour` classification and the `MeteoInt(3)` window are ported for `tInit=0`) | driver preflight, `EnergyBalanceInput.t_init` (PR #3 review) |
| `MeteoError::EnergyBalanceAerodynamicResistanceInvalid` | A3 | `r_h` non-finite or `<= 0` (neutral branch with heights at the roughness length); the source would divide by it | `evapor`, before `SensFlux` (PR #3 review) |
| `HeatConfigError::VaporNotSupported` | — | `lVapor=f` with `lEnBal=t` | configuration, `HeatConfig::new_energy_balance` (PR #3 review) |

Unreached audit rows that are not rejections:

| Audit ids | Branch | Disposition |
|---|---|---|
| E14a, A13 | dry albedo, no wind | ported, unit tests only (`## Supported`) |
| A11, L6 | `zeta=0`; `EpsiS=1` | ported or unreachable (`## Supported`) |
| U5 (`vTop=0` part) | `abs(vTop)>0` false | ported as written |
| T3, T5 | `kTopT>0` Dirichlet top; double `HeatFl` subtraction | not selectable: `lEnBal` forces `kTopT=-1`; `lEnBal=f` keeps the existing path |
| E24c (sign) | `Prec<0` | a requirement, see `## Order` |

`heat/config.rs:134` (`l_en_bal` rejected) is lifted for the supported selection by 34.4.1; the `meteo/config.rs:185-186`
rejection is replaced by the checks above.

## Order

Before the first pass of a step (once): `dtMaxA=min(dtMaxC,dtMaxT)` with `dtMaxT` from the previous step
(`HYDRUS.FOR:656`; diagnostic only, see `## Time step`); `TmCont`, `t=t+dt` (`:659-662`); `Meteo(3)` runs `MeteoInt(3)` at
the new `t` (`TIME.FOR:420-424`, `:894-903`: M6; `Rad=RadN` and `SunHours=SunHoursN` under `lEnBal`, M3, M5; linear
`TMaxA`, `TMinA`, `Wind`, `RHMean`, M4). Init and record advance: M1, M2.

Per pass (`iTemp=0`, then `1`; the ADR 0022 re-solve restarts the coupled attempt and runs `Evapor` again):

1. `TempS=0.5*TempN(NumNP)+0.5*TempO(NumNP)` (`HYDRUS.FOR:405-407`).
2. `Evapor(t,TempS,...,hNew(NumNP),ThNew(NumNP),...)` (`:408-413`) sets `HeatFl`, `rTop`, `Rns`, `Rnl`, `Rn`, `SensFlux`,
   `Evap`, `Lat`, `Const`, `r_H`. **`rTop` is per pass**, `rTop=-Prec+Evap1` (E24c); it is not held constant over a forcing
   record as the `lEnBal=f` atmospheric step does (`atmospheric.rs:541-556`).
3. `WatFlow` with that `rTop` (`:417-432`); it sets `vTop` (`## vTop`).
4. Optional post-`WatFlow` `MeteoInt(3)` (`:451-456`, M7): only after a retry; rejected
   (`EnergyBalanceWaterRetryUnsupported`).
5. `TempS` recomputed (`:457`); `rLamb=amax1(0.,TPar(4,M)+TPar(5,M)*ThNew(NumNP)+TPar(6,M)*sqrt(ThNew(NumNP)))`;
   `dz=x(NumNP)-x(NumNP-1)` (`:458-461`).
6. **`UpdateEnergy`** (`:462-465`; `TIME.FOR:1166-1218`), placed after `WatFlow` and before `Veloc` and `Temper`: U1; the
   correction U2-U10 when `rTop>0 .and. rTop>vTop`; then U11 `Balance`; U12, U13, U15 the `METEO.OUT` row (format 110) on the
   second pass only (`iTemp=1`) and on the print cadence. It mutates `Evap`, `SensFlux`, `HeatFl`; it does not change `rTop`.
7. `Veloc` (`:473-476`).
8. `Temper` with `lEnBal` and the mutated `HeatFl` (`:490-495`): the `kTopT.lt.0.and..not.lEnBal` override of `HeatFl` is
   skipped (T1); `SetUpHeat` (T2, T4); `F(N)=F(N)-HeatFl` once (T6, `TEMPER.FOR:169-171`); `TempAdj` flux top (T7);
   `dtMaxT` (T8-T10).
9. `if((lVapor.or.lEnBal).and.iTemp.lt.1) iTemp=iTemp+1; goto 13` (`:496-499`).

After the second pass: `TLInf` (`:530`) takes `rTop` as set by `Evapor`; then `Update` (`:695`). Inside `Evapor` the order is
E1, E2, E4, E5, E7, then the radiation block (E8-E18), `AeroRes` (A1-A12; E18), `r_s` (E19), `SensFlux` (E20), `Hr`, `rovsS`
(E21, E22a), `Evap` (E22b), `row` (E22c), `Lat` (E22d), `HeatFlux` (E23), then E24a-E24d.

State seen by `Evapor`: pass 0 reads the previous step's accepted `TempO` and the `Update` predictor `hNew`; pass 1 reads
the pass-0 heat result and the pass-0 `WatFlow` heads and corrected `ThNew` (audit section 1).

**Signed `Prec` (E24c).** `Evapor` computes `rTop=-Prec+Evap1` with the signed `Prec` (no `abs`). `MetForcing` stores
`precipitation: a.precipitation.abs()` (`meteo/forcing.rs:169`; the record field is signed, `:23`), and `SetBC` uses
`-abs(Prec)` (`TIME.FOR:131`). For `Prec<0` the `Evapor` path therefore differs from the absolute-value path. Requirement
for 34.4.1: pass the source-signed `Prec` (the `ATMOSPH.IN` value, unit conversion only) to `Evapor`, and keep the `abs`
value for the `lEnBal=f` path. This is a requirement, not a rejection.

**Data requirement.** `MetForcing` drops the raw `Rad`, `TMax`, `TMin`, `RHMean`, `Wind`, `SunHours` (audit section 6);
34.3.x retains them, with the record window (`tAtm2O`, `tAtm2`) and the derived `iMetHour`.

## Precision

- **f32 kernels (D-4, ADR 0010).** `Evapor`, `AeroRes`, `RadLongNet1` and `UpdateEnergy` compute in f32 in source order
  (`implicit real(A-H,L-Z)`), as the meteo module does. `t` is `double precision` and enters as `sngl(t)` (E3, E9, E13a).
  Constants as written (`Pi=3.141592654`, `g=9.81`, `xMol=0.018015`, `R=8.314`, `Ca=1200.0`: E1; `sigma=4.899e-09`: L1;
  `TKelvS=TempS+273.15`: E4, not 273.16).
- **`xLatent` is f32 (D-14).** Source `xLatent` (`TEMPER.FOR:310`) is `real`. Task 34.3.1 ports a private `x_latent_f32` in
  `meteo/energy.rs` (doc comment naming `TEMPER.FOR:310-320`). The f64 `x_latent` (`heat/vapor/kernels.rs:94`) is kept for
  the vapor kernels.
- **f64 widening points (D-4).** `rTop` and `HeatFl` widen to f64 only where they enter the water and heat solvers. In the
  `Reset` `vTop` (`WATFLOW.FOR:293`), `ST`, `RT`, `PT` are `double precision` and `sngl` rounds each before the sum; the
  rebuilt form does not: it is computed in f64 and cast to f32 by the driver before `UpdateEnergy` (a known difference,
  documented on `VaporAtmosphericStep::watflow_v_top`).
- **Day number (SD-007).** `Evapor` computes `DayNo=mod(sngl(t),365.)` and `HourNo=24.*mod(DayNo,1.)` with `t` in model
  units, unlike `SetMeteo`. Reproduced literally, tagged with the id, and pinned by `source_defect_sd007_*` in
  `meteo/energy.rs` (added by the G20 port). Do not fix it in the compat path.
- **Faithful-port note: `Lat=xLatent(TempA)/row` (`TIME.FOR:1046-1047`), not registered.** `row` is computed at `TempS`;
  `xLatent` multiplies by the density at its own argument `TempA`. The result is `xLw(TempA)*row(TempA)/row(TempS)`, which
  equals the mass latent heat only when `TempA=TempS`. The relative error is about 5e-4 for a 2 K difference at 25 C. Every
  other `xLatent` use (`TEMPER.FOR:29,204,213`) is `xLatent(T)/xConv/tConv/tConv` at one temperature and none divides by
  `row`, so there is no consistent pattern this contradicts, and the source does not say which temperature is intended. It
  is therefore not a register entry (no SD-008). Port as written: `x_latent_f32(TempA)` divided by `row(TempS)`; `Const`
  (E24b) and `Evap1` (E24a) also use `row` at `TempS`.

## vTop

`UpdateEnergy` reads the `vTop` that `WatFlow` last set (D-1), evaluated from the start-of-last-iteration state, not the
converged heads (D-15). `trial_v_top` (`atmospheric.rs:501`) is not used and `water_solver.rs` is not edited. See
[ADR 0024](../../docs/decisions/0024-read-the-watflow-vtop-in-updateenergy.md). The value is rebuilt from
`VaporWaterTrial.pre_solve_heads`, `pre_solve_liquid_water_contents` and `properties`, plus the caller-owned
`temperature_estimate`, `sink` and old state.

| Top mode in the last (accepted) iteration | `vTop` read by `UpdateEnergy` | Anchor |
|---|---|---|
| Flux (`KodTop<0` at `Shift` entry) | the `Reset` value `-ST*hNew(N-1)-RT*hNew(N)+PT` at the start-of-iteration heads; vapor storage term included | `WATFLOW.FOR:293` |
| Head (`KodTop>0` at `Shift` entry) | the `Shift` value, which overwrites the `Reset` value; vapor storage term absent | `WATFLOW.FOR:400-407` |
| Flux in the last iteration, flipped to `-4` by `Shift` in it | the `Shift` value (computed before the flip) | `WATFLOW.FOR:400-410` |
| Head mode entered by the `Shift` `else` branch in the last iteration (`KodTop` `-4` to `4`) | the `Reset` value (that branch does not assign `vTop`) | `WATFLOW.FOR:293`, `:413-426` |

Differences from the reported `TLInf` `vTop` (ADR 0023): the vapor storage term in flux mode, and the evaluation point.
Rust solves to tolerance while the source stops after at most two iterations here; task 34.5.1 measures the effect.

## Time step

`dtMaxT` (`TEMPER.FOR:58-70`; T8-T10) is ported as a reported diagnostic only (D-3). It is not fed to a step controller
and no adaptive stepping is added. Gate G-0 fired on 2026-12-08: under `lEnBal`, the first `TmCont` call
(`lMinStep`, `TIME.FOR:8-10`) caps `dtOpt` at `dtMaxT`, so the evidence case runs 4322 steps (0.1 h, then about
0.0556 h, plus print-alignment steps), not a 0.1 h grid. Decision D-17 (user): the fixture pins Fortran's per-step
schedule (`RUN_INF.OUT`, sidecar `steps`) and the Rust evidence driver replays it. Per-step `dt` is the printed `dt`,
except that the last step of each print interval ends exactly on the print time. A retry (`dt/3`) is what
`EnergyBalanceWaterRetryUnsupported` catches.

## Evidence

- **Case (D-2):** `vapor_met_enbal_bare_soil_on`, a copy of `vapor_met_bare_soil_on` with only `lEnBal` changed from `f` to
  `t` in `Meteo.in`. A full fixture plus a `METEO.OUT` sidecar `vapor_met_enbal_bare_soil_on_meteo.json.gz`, following the
  `_tlevel` precedent. The existing met fixture is untouched.
- **Producer:** `tools/run_vapor_reference.py`; `METEO.OUT` in the case outputs enables the sidecar (task 34.1.2).
- **Schedule (D-17):** the sidecar also carries the `RUN_INF.OUT` per-step schedule (`steps`, 4322 rows), which the Rust evidence driver replays.
- **Gate G-1 (D-13):** criteria v10 gates the six energy terms per step (absolute bounds at 2x the measured maximum) and `|Balance|` closure at `5e-5` MJ/m2/d on every Rust step; see `M6_ENERGY_BALANCE_MEASUREMENT.md`.
- **Measure first, then gate (D-5):** wave 5 reports the 12 existing met parity fields under their current bounds, the
  `METEO.OUT` terms (Rns, Rnl, Rn, Sens, LatEvap, HeatFl, Balance) and closure of the Balance column. The user approves
  bounds at **Gate G-1**; wave 6 adds `criteria.json` v10 entries and asserting tests. Existing bounds are never loosened and
  new bounds are never tuned after a failure.
- **No regression (D-11):** with `lEnBal=false` every pre-existing output is byte-identical (plan 32 D-17 protocol).
- **Unit tests only:** the kernel branches listed under `## Supported` as not exercised by the fixture.

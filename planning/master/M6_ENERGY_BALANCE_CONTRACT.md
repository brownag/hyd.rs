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
| Wind | any value, `Wind>0` or `Wind<=0` | A2, A13 |
| Top water boundary | atmospheric, `KodTop=-4` start, `TopInf=t`, `WLayer=f` | `## vTop` |
| Time stepping | `dtMaxT` reported, not applied | `## Time step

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
- **Measure first, then gate (D-5):** wave 5 reports the 12 existing met parity fields under their current bounds, the
  `METEO.OUT` terms (Rns, Rnl, Rn, Sens, LatEvap, HeatFl, Balance) and closure of the Balance column. The user approves
  bounds at **Gate G-1**; wave 6 adds `criteria.json` v10 entries and asserting tests. Existing bounds are never loosened and
  new bounds are never tuned after a failure.
- **No regression (D-11):** with `lEnBal=false` every pre-existing output is byte-identical (plan 32 D-17 protocol).
- **Unit tests only:** the kernel branches listed under `## Supported` as not exercised by the fixture.

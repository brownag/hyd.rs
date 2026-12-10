# M6 energy-balance (`lEnBal`) source audit

Status: facts only. Governing plan: `planning/EXECUTION_PLAN_34.md` (task 34.1.1). Nothing here changes
code. Source anchors are `FILE.FOR:line` in `src_reference/`; Rust anchors are `path:line` under
`crates/hydrus-core/src/` unless a prefix is given.

Case audited: `vapor_met_enbal_bare_soil_on`, which is `vapor_met_bare_soil_on`
(`reference/vapor_fortran/cases/vapor_met_bare_soil_on/`) with only `lEnBal` set to `t`
(`Meteo.in:6`, now `f f`). Inputs that decide branches:

| Input | Value | Where |
| --- | --- | --- |
| `iRadiation`, `lHargr` | `1`, `f` | `Meteo.in:4` |
| `lEnBal`, `lMetDaily` | `t` (new), `f` | `Meteo.in:6` |
| `Latitude`, `Altitude` | `-30.0`, `100.0` | `Meteo.in:8` |
| `LongWaveRadA/B`, `LongWaveRadA1/B1` | `0.9 0.1`, `0.34 -0.139` | `Meteo.in:12`, `:14` |
| `WindHeight`, `TempHeight` [cm] | `200.`, `190.` | `Meteo.in:16` |
| `iCrop`, `iSunSh`, `iRelHum` | `0 0 0` | `Meteo.in:18` |
| `Albedo` (input) | `0.23` (overwritten by `Evapor`, row E14) | `Meteo.in:20` |
| Records | 10 daily records, `tAtm` 24..240 h; `Wind` 150-260 km/d (all > 0) | `Meteo.in:24-` |
| `lWat lTemp lMeteo lVapor` | `t t t t` | `SELECTOR.IN:10`, `:12` |
| `MaxIt TolTh TolH` | `20 0.001 1` | `SELECTOR.IN:17` |
| `TopInf WLayer KodTop` | `t f -4` | `SELECTOR.IN:19` |
| `BotInf ... KodBot` | `f ... 1` (fixed-head bottom) | `SELECTOR.IN:21` |
| van Genuchten `thr ths Alfa n` | `0.08 0.43 0.015 1.875` | `SELECTOR.IN:27` |
| `dt dtMin dtMax ItMin ItMax` | `0.1 0.01 0.5 1 20` | `SELECTOR.IN:30` |
| `tInit tMax` | `0 240` (hours; `xConv=100`, `tConv=1/3600`, `INPUT.FOR:187-199`) | `SELECTOR.IN:32` |
| `Ampl tPeriod iCampbell SnowMF lSnowInput` | `0.0 0.0 0 0.0 f` (so `tPeriod=0`) | `SELECTOR.IN:41` |
| `kTopT tT kBotT tB` | `1 25 1 15` (`kTopT` forced to `-1` by `lEnBal`, `HYDRUS.FOR:268`) | `SELECTOR.IN:43` |
| `Prec`, `hCritA`, `tTop`, `tBot`, `Ampl` | `Prec` 0.0 except `0.1` in the record `tAtm=144`; `hCritA` 1000 (read as `-1000`); `tTop 25`, `tBot 15`, `Ampl 0` | `ATMOSPH.IN` |

## Anchor corrections

Where the "Recon facts" of `planning/EXECUTION_PLAN_34.md` differ from the source, the lines in this
file are the exact ones. Plan anchors that are off:

| Plan anchor | Exact anchor |
| --- | --- |
| Loop label `13` "at `:404`" (`HYDRUS.FOR`) | label `13 continue` is `HYDRUS.FOR:403`; `:404` is blank; the `lEnBal` block starts `:405` |
| `Evapor` "from about `:920` to `:1092`" | `Evapor` is `TIME.FOR:913-1062` |
| `RadLongNet1` `:1094-1110` | `TIME.FOR:1068-1082` |
| `AeroRes` `:1114-1160` | `TIME.FOR:1088-1159` |
| `UpdateEnergy` `:1166-1220` | `TIME.FOR:1166-1218` (`:1219` is blank; the file separator is `:1220`) |
| `Temper` `dtMaxT` block `:61-72` | the `dtMaxT` code is `TEMPER.FOR:58-70` (`if(lEnBal)` is `:61`, its `end if` is `:70`; `:72` is `return` and `:73` is `end`) |
| `Temper` skip of `HeatFl` override `:25` | correct (`TEMPER.FOR:25`) |
| `xLatent` `heat/vapor/kernels.rs:93` | `pub fn x_latent` is `heat/vapor/kernels.rs:94`; `:93` is its doc comment |
| `meteo/config.rs:185` | `if l_en_bal {` is `:185`; the `return Err(...)` is `:186` |
| `meteo/mod.rs:112` | the match arm `SurfaceEnergyBalanceUnsupported` is `meteo/mod.rs:111`; the message string is `:112`; the variant is `:57` |
| `heat/boundary.rs:268` | the comment is `:268`; the two subtractions are `heat/boundary.rs:269` and `:270` |
| `heat/config.rs:134` | correct (`if input.l_en_bal {`); the `Err` is `:135-137` |
| `heat/balance.rs:3` | correct (the header comment `:3` says no `lEnBal` terms) |
| `atmospheric.rs:610-650` | the two `trial_v_top` call sites are `atmospheric.rs:622` and `:644`, as the plan says; the whole `solve` closure and re-solve is `:606-658` |

All other anchors in the plan's Recon facts resolve as written (`HYDRUS.FOR:405-414`, `:451-466`,
`:490-495`, `:496-499`, `:251`, `:268`, `:530`; `WATFLOW.FOR:293`, `:400-407`; `TEMPER.FOR:166-171`;
`INPUT.FOR:966`, `:1026-1038`; `forcing.rs:88`; `driver.rs:147`; `atmospheric.rs:501`).

## 1. Call order per pass (`HYDRUS.FOR:403-499`)

`lWat`, `lTemp`, `lVapor` and `lEnBal` are true. One accepted step runs this loop twice (`iTemp=0`, then
`iTemp=1`). The `ADR 0022` re-solve in Rust is a step-level restart; in the source it is a retry
inside `WatFlow` (`WATFLOW.FOR:136-149`).

Before the first pass of a step (not per pass):

| Order | Anchor | What |
| --- | --- | --- |
| a | `HYDRUS.FOR:656` | `dtMaxA=min(dtMaxC,dtMaxT)`; `dtMaxT` is the value `Temper` returned on the previous step |
| b | `HYDRUS.FOR:659-662` | `TmCont` picks `dt` using `dtMaxA`; `t=t+dt` |
| c | `HYDRUS.FOR:672-689` | `call Meteo(3,...)` (call `:673`); with `lEnBal` and `.not.lMetDaily` it runs `MeteoInt(3,...)` at `TIME.FOR:420-424`, which interpolates `Rad`, `TMaxA`, `TMinA`, `Wind`, `RHMean`, `SunHours` at the new `t` (`TIME.FOR:894-903`) |

Per pass:

| Order | Anchor | What |
| --- | --- | --- |
| 1 | `HYDRUS.FOR:402-403` | `iTemp=0`; label `13 continue` |
| 2 | `HYDRUS.FOR:405-407` | `lEnBal`: `EpsiT=0.5`; `TempS=EpsiT*TempN(NumNP)+(1.-EpsiT)*TempO(NumNP)` |
| 3 | `HYDRUS.FOR:408-413` | `call Evapor(...)`: inputs `hNew(NumNP)`, `ThNew(NumNP)`, `Rad`, `TMaxA`, `TMinA`, `Wind`, `RHMean`, `SunHours`, `Prec`, `tPeriod`; outputs `HeatFl`, `rTop`, `Rns`, `Rnl`, `Rn`, `SensFlux`, `Evap`, `xLat` (arg `Lat`), `Const`, `r_H` |
| 4 | `HYDRUS.FOR:417-432` | `WatFlow` (with `ItCumO=ItCum` at `:418`); `rTop` from step 3 enters its top row; `WatFlow` sets `vTop` (section 4) |
| 5 | `HYDRUS.FOR:433-446` | `iNonConv` bookkeeping, optional stop |
| 6 | `HYDRUS.FOR:447` | `DayMeteoOut` guard: `lMeteo.and.lMetDaily.and..not.lEnBal` (not taken) |
| 7 | `HYDRUS.FOR:451-456` | `lEnBal`: `if(ItCum.gt.ItCumO+MaxIt.and..not.lMetDaily) call MeteoInt(3,...)` |
| 8 | `HYDRUS.FOR:457` | `TempS` recomputed with the same formula as step 2 (`TempN` may differ only after a `WatFlow` retry, `WATFLOW.FOR:140`) |
| 9 | `HYDRUS.FOR:458-461` | `M=MatNum(NumNP)`; `rLamb=amax1(0.,TPar(4,M)+TPar(5,M)*ThNew(NumNP)+TPar(6,M)*sqrt(ThNew(NumNP)))`; `dz=x(NumNP)-x(NumNP-1)` |
| 10 | `HYDRUS.FOR:462-465` | `call UpdateEnergy(t,vTop,rTop,HeatFl,TempS,Rns,Rnl,Rn,Evap,xLat,SensFlux,xConv,tConv,Const,TLevel,nPrStep,r_h,dz,rLamb,iTemp,lPrint,lMetDaily,TempA,RH_A,Rst)`; it mutates `Evap`, `SensFlux`, `HeatFl` |
| 11 | `HYDRUS.FOR:473-476` | `Veloc` (`vNew`, `vVNew`) |
| 12 | `HYDRUS.FOR:490-495` | `Temper(..., lEnBal, HeatFl, xConv, tConv, dtMaxT, iCampbell, iTemp)`; it reads the mutated `HeatFl` |
| 13 | `HYDRUS.FOR:496-499` | `if((lVapor.or.lEnBal).and.iTemp.lt.1) then iTemp=iTemp+1; goto 13` |

After the second pass (`iTemp=1`): solute (`:503-519`, `lChem=f`, skipped), `lEnd` test (`:523`),
`TLInf` at `:530` (it receives `rTop` as set by `Evapor`; `UpdateEnergy` does not change `rTop`), output, then `Update` (`HYDRUS.FOR:695`; `TempO=TempN`, `ThOld=ThNew`,
`hOld=hNew`, `WATFLOW.FOR:1079-1126`).

State seen by `Evapor` (`HYDRUS.FOR:408-413`):

- `TempN(NumNP)`: pass 0 holds the previous step's accepted temperature (`Update` sets `TempO=TempN`,
  `WATFLOW.FOR:1115`), so `TempS=TempO(NumNP)`. Pass 1 holds the pass-0 heat result.
- `hNew(NumNP)`: pass 0 is the `Update` predictor (`WATFLOW.FOR:1097-1103`; `lExtrap` defaults to true,
  `INPUT.FOR:1712`; `Update` does not extrapolate node `NumNP` when `KodTop>0`, `:1094`). Pass 1 is the
  pass-0 `WatFlow` result.
- `ThNew(NumNP)`: pass 0 is the value the previous step's last `WatFlow` left (after the `WATFLOW.FOR:154`
  correction; `HYDRUS.FOR:386` sets `ThNew=ThOld` only before the first step). Pass 1 is the pass-0 value after the
  same correction.
- Rust: `temperature_estimate` is `snapshot.temperatures` for pass one and `heat1` for pass two
  (`heat/vapor/driver.rs:638`, `:673`); `initial_heads` is `guess` and then `trial1.candidate.heads`
  (`:639`, `:674`).

## 2. Term table

Columns: ID; source anchor; term or branch; Rust status; reached by the case (`R` = reached from the
inputs; `R*` = reachable, decided by the trajectory, so only the run in task 34.2.2 settles it; `N` =
not reached, trigger given); precision; SI/HYDRUS conversions. Source precision is single (`implicit
real(A-H,L-Z)` in `Evapor`, `RadGlobal`, `Cloudiness`; default typing with no integer-named reals in
`RadLongNet1`, `AeroRes`, `UpdateEnergy`); `t` is `double precision` and enters as `sngl(t)`. "Ported"
means a Rust function with the same equation exists; "missing" means no Rust function.

### 2.1 `Evapor` (`TIME.FOR:913-1062`)

| ID | Anchor | Term / branch | Rust status | Reached | Precision | Conversions |
| --- | --- | --- | --- | --- | --- | --- |
| E1 | `TIME.FOR:960-964` | constants `Pi=3.141592654`, `g=9.81`, `xMol=0.018015`, `R=8.314`, `Ca=1200.0` | missing (`radiation.rs:14` has `PI` f32 only) | R | f32 | none |
| E2 | `TIME.FOR:967-969` | `.not.lMetDaily`: `TMean=(TMaxA+TMinA)/2.`; `TempA=TMean` | missing | R | f32 | none (degC) |
| E3 | `TIME.FOR:970-971` | `if(tPeriod.gt.0.) TempA=TMean+(TMaxA-TMinA)/2.*sin(2.*PI*sngl(t)/tPeriod-7.*PI/12.)` | missing | N: trigger `tPeriod>0` (`SELECTOR.IN:41`, second field) | f32, `sngl(t)` | `t` and `tPeriod` in model time unit |
| E4 | `TIME.FOR:973-974` | `TKelvS=TempS+273.15`, `TKelvA=TempA+273.15` | missing (`radiation.rs:23` `TEMP_OFFSET` is 273.16, used by `RadLongNet`) | R | f32 | degC to K |
| E5 | `TIME.FOR:975` | `rovsA=0.001*exp(31.3716-6014.79/TKelvA-0.00792495*TkelvA)/TKelvA` | formula exists as private f64 `vapor_saturation_density` (`heat/vapor/kernels.rs:124`); no f32 form | R | f32 | kg/m3 |
| E6 | `TIME.FOR:976` | `if(lMetDaily) RHMean=RH_A` | missing | N: trigger `lMetDaily=t` | f32 | none |
| E7 | `TIME.FOR:977` | `roa=RHMean/100.*rovsA` | missing | R | f32 | percent to fraction |
| E8 | `TIME.FOR:980`, `:1025-1027` | `iRadiation.ne.2` radiation block; else `Rn=Rad` | missing | `.ne.2`: R. Else-branch `Rn=Rad`: N, trigger `iRadiation=2` (then `Rns`, `Rnl` are not assigned in this call) | f32 | MJ/m2/d |
| E9 | `TIME.FOR:981` | `DayNo=mod(sngl(t),365.)` | missing | R | f32 (`mod` of a single) | `t` in hours is passed unchanged; no `TTConv` here, unlike `SetMeteo` (`TIME.FOR:498`) |
| E10 | `TIME.FOR:982` | `call RadGlobal(Ra,Latitude,DayNo,Omega,xx,yy,SC)` | ported: `meteo/radiation.rs:150` (see 2.2) | R | f32 | none |
| E11 | `TIME.FOR:983-984` | `call Cloudiness(CloudF,iSunSh,SunHours,Omega,LongWaveRadB,LongWaveRadA,n_N,Cover,Tt)` | ported: `meteo/radiation.rs:206` (see 2.3) | R | f32 | none |
| E12a | `TIME.FOR:985-986` | `iRadiation.eq.0`: `Rad=Ra*(ShortWaveRadA+ShortWaveRadB*n_N)` | missing | N: trigger `iRadiation=0` | f32 | MJ/m2/d |
| E12b | `TIME.FOR:987-1002` | `iSunSh.eq.3`: `iMetHour.eq.1` sub-branch `:988-997` (`RaH`, night `Cover=0.6`, else `Tt=min(Rad/RaH,1.)`, `Cover=max(0.1,min(1.,2.330-3.330*Tt))`) and daily sub-branch `:998-1001` | missing | N: trigger `iSunSh=3` | f32 | none |
| E13a | `TIME.FOR:1004-1008` | `iRadiation.eq.0.or.iMethour.eq.0`: `if(iSunSh.ne.2) Tt=Rad/Ra`; `HourNo=24.*mod(DayNo,1.)`; `sine=xx+yy*cos(2.*Pi/24.*(HourNo-12.))`; `RadH=max(SC*Tt*sine,0.)` | missing | R: `iMetHour=0` for this case (E13c); so `RadH` is the hourly distribution of the daily `Rad`, not `Rad` | f32 | `HourNo` in hours; `DayNo` is in the model time unit (hours), so `mod(DayNo,1.)` is the fractional hour. See Facts F1 |
| E13b | `TIME.FOR:1004`, `:1005` | `if(iSunSh.ne.2)` guard (skip `Tt=Rad/Ra` when `iSunSh=2`) | missing | N: trigger `iSunSh=2` | f32 | none |
| E13c | `TIME.FOR:500-505` | origin of `iMetHour`: `(tAtm-tInit).le.0.9999*TTConv` gives `1`, else `0`; evaluated once, `iInit=1`, at `TIME.FOR:368` | missing (no `iMetHour` field in `MeteoConfig`/`MeteoRecord`) | first record `tAtm=24`, `tInit=0`, `TTConv=24*60*60*tConv=24`: `24 <= 23.9976` is false, so `iMetHour=0` | integer | none |
| E13d | `TIME.FOR:1009-1011` | `else RadH=Rad` | missing | N: trigger `iRadiation.ne.0` with `iMetHour=1`, i.e. first record at most 0.9999 day after `tInit` | f32 | none |
| E14a | `TIME.FOR:1014` | `Albedo=0.25` default | missing | N: trigger `ThNew(NumNP)<=0.1` (`hNew(NumNP)<=-1754 cm` for this soil); the `\|KodTop\|=4` clamp at `hCritA=-1000` (`WATFLOW.FOR:97-98`) keeps `theta>=0.1126` | f32 | none |
| E14b | `TIME.FOR:1015` | `if(ThetaT.gt.0.25) Albedo=0.1` | missing | R: initial `ThNew=0.2852` (existing fixture, `liquid_moisture`) | f32 | none |
| E14c | `TIME.FOR:1016` | `if(ThetaT.gt.0.1.and.ThetaT.le.0.25) Albedo=0.35-ThetaT` | missing | R*: needs `hNew(NumNP)<=-133.9 cm`; in the `lEnBal=f` T-level sidecar `h_top` crosses it at `t=5.7 h` (proxy only: `lEnBal` changes `rTop`) | f32 | none |
| E14d | `TIME.FOR:1013-1016` | note: the `Albedo` read from `Meteo.in` (`0.23`) is overwritten here for `iRadiation.ne.2` | n/a | R (input `0.23` is unused) | f32 | none |
| E15 | `TIME.FOR:1018` | `if(lMetDaily) RadH=Rst` | missing | N: trigger `lMetDaily=t` | f32 | none |
| E16 | `TIME.FOR:1019` | `Rns=(1.-Albedo)*RadH` (eq. 51) | `net_shortwave` ported (`radiation.rs:370`, rejects `albedo` outside 0..1 and `rad<0`) | R | f32 | MJ/m2/d |
| E17 | `TIME.FOR:1022`, `:1024` | `call RadLongNet1(...)`; `Rn=Rns+Rnl` | `RadLongNet1` missing (row 2.4); `Rn` sum is `net_radiation` (`radiation.rs:391`) but with the opposite sign (`rns - rnl`) | R | f32 | MJ/m2/d |
| E18 | `TIME.FOR:1030` | `call AeroRes(r_v,TempHeight,WindHeight,Wind,TKelvS,TKelvA,Ca,g)` | missing (see 2.5; `aerodynamic_terms` `evaporation.rs:68` is `Aero`) | R | f32 | `TempHeight`, `WindHeight` cm to m inside `AeroRes` |
| E19a | `TIME.FOR:1033` | `r_s=10.0` | missing | R | f32 | s/m |
| E19b | `TIME.FOR:1034` | `if(ThetaT.lt.0.15) r_s=10.0*exp(35.63*(0.15-ThetaT))` | missing | R*: needs `hNew(NumNP)<=-412.3 cm`; proxy sidecar crosses at `t=34.7 h` | f32 | s/m |
| E20 | `TIME.FOR:1037-1038` | `r_h=r_v`; `SensFlux=Ca*(TempS-TempA)/r_h` | missing | R | f32 | W/m2 |
| E21 | `TIME.FOR:1040-1041` | `h=hTop/xConv`; `Hr=exp(h*xMol*g/R/TkelvS)` (`hTop` dummy is `hNew(NumNP)`) | missing | R | f32 | cm to m by `xConv` |
| E21b | `TIME.FOR:1042` | commented-out line (`hCritA`, `TempS1`); not code | n/a | n/a | n/a | n/a |
| E22a | `TIME.FOR:1043-1044` | `rovsS` (same form as E5 at `TKelvS`); `rov=rovsS*Hr` | as E5 | R | f32 | kg/m3 |
| E22b | `TIME.FOR:1045` | `Evap=max(0.,(rov-roa)/(r_v+r_s))` | missing | positive part: R. The `0.` clamp (`rov<=roa`): R*, trigger `rov<=roa` (humid air, cold soil, strong suction) | f32 | kg/m2/s |
| E22c | `TIME.FOR:1046` | `row=(1.-7.37e-6*(TempS-4.)**2+3.79e-8*(TempS-4.)**3)*1000.` | f64 form exists as private `liquid_density` (`kernels.rs:119`) | R | f32 | kg/m3 |
| E22d | `TIME.FOR:1047` | `Lat=xLatent(TempA)/row` | `x_latent` exists (`heat/vapor/kernels.rs:94`, **f64**, returns `Result`, rejects `T+273.15<=0`); `xLatent` source is `TEMPER.FOR:310-322` (`real function`) | R | f32 in source; f64 in Rust | J/kg (volumetric `xLatent(TempA)` divided by `row` at `TempS`) |
| E23 | `TIME.FOR:1050-1051` | `rConv=1000000./86400.`; `HeatFlux=Rn*rConv-SensFlux-Lat*Evap` | missing | R | f32 | MJ/m2/d to W/m2 |
| E24a | `TIME.FOR:1054` | `Evap1=Evap/row*xConv/tConv` | missing | R | f32 | kg/m2/s to HYDRUS length/time (cm/h) |
| E24b | `TIME.FOR:1055` | `Const=Lat*row/xConv*tConv/tConv/tConv/tConv` (left to right; equals `Lat*row/xConv/tConv**2`) | missing | R | f32 | J/m3 to HYDRUS units |
| E24c | `TIME.FOR:1056` | `rTop=-Prec+Evap1` (signed `Prec`, no `abs`) | missing | R (`Prec>=0` in `ATMOSPH.IN`; for `Prec<0` this differs from `SetBC`, `TIME.FOR:131`, which uses `-abs(Prec)`) | f32 | HYDRUS L/T |
| E24d | `TIME.FOR:1059` | `HeatFlux=-HeatFlux/tConv/tConv/tConv` (negative into the profile) | missing | R | f32 | W/m2 to HYDRUS M/T3 |

### 2.2 `RadGlobal` (`TIME.FOR:672-689`)

| ID | Anchor | Term | Rust status | Reached | Precision | Conversions |
| --- | --- | --- | --- | --- | --- | --- |
| G1 | `TIME.FOR:676-677` | `PI`, `SC=118.08` | ported: `radiation.rs:14`, `:17` | R | f32 | MJ/m2/d |
| G2 | `TIME.FOR:679-680` | `Lat1=(Latitude-aint(Latitude))*(5./3.)+aint(Latitude)`; `Lat2=Lat1*PI/180.` | ported: `parse_latitude_deg_min` (`radiation.rs:111`) | R (`-30.0`) | f32 | deg.min to rad |
| G3 | `TIME.FOR:681` | `SolDeclin=sin(2.*PI/365.*DayNo-1.39)*0.4093` (eq. 22) | ported (`radiation.rs:150`, left-to-right as the source) | R | f32 | none |
| G4 | `TIME.FOR:682` | `Omega=acos(-tan(SolDeclin)*tan(Lat2))` | ported; Rust clamps the `acos` argument to `[-1,1]` (the source does not) | R; clamp never active at latitude -30 for day numbers up to 240 h/365 (`DayNo` is in hours, see F1) | f32 | rad |
| G5 | `TIME.FOR:683-684` | `xx`, `yy` (eq. 18a) | ported | R | f32 | none |
| G6 | `TIME.FOR:685` | `dr=(1.+0.033*cos((2.*Pi/365.)*DayNo))` | ported | R | f32 | none |
| G7 | `TIME.FOR:686` | `Ra=SC/PI*dr*(Omega*xx+sin(Omega)*yy)` | ported (`(SC/PI)*dr*(...)`) | R | f32 | MJ/m2/d |

### 2.3 `Cloudiness` (`TIME.FOR:698-721`)

| ID | Anchor | Term / branch | Rust status | Reached | Precision | Conversions |
| --- | --- | --- | --- | --- | --- | --- |
| C1 | `TIME.FOR:704-708` | `iSunSh=0`: `NN=24./PI*Omega`; `n_N=min(SunHours/NN,1.)`; `CloudF=LongWaveRadB+LongWaveRadA*n_N`; `Cover=1.-n_N` | ported: `cloudiness_factor`, `SunshineMode::SunshineHours` (`radiation.rs:206`); Rust returns `n_n=0` when `nn<=0` (the source has no guard) | R | f32 | hours |
| C2 | `TIME.FOR:709-712` | `iSunSh=1` (cloudiness input) | ported (`SunshineMode::Cloudiness`) | N: trigger `iSunSh=1` | f32 | none |
| C3 | `TIME.FOR:713-717` | `iSunSh=2` (transmission coefficient) | ported (`SunshineMode::TransmissionCoeff`) | N: trigger `iSunSh=2` | f32 | none |
| C4 | `TIME.FOR:698-721` | `iSunSh=3`: no branch; `CloudF`, `n_N`, `Cover` are not assigned here (assigned in `Evapor`, E12b) | not ported (Rust `ClearSkySolar` is a different, dynamic form) | N: trigger `iSunSh=3` | n/a | n/a |

### 2.4 `RadLongNet1` (`TIME.FOR:1068-1082`)

| ID | Anchor | Term / branch | Rust status | Reached | Precision | Conversions |
| --- | --- | --- | --- | --- | --- | --- |
| L1 | `TIME.FOR:1071` | `sigma=4.899e-09` (MJ/m2/d/K4) | missing (`radiation.rs:20` `SIGMA_COEFF` is the `RadLongNet` coefficient `0.00000000245`) | R | f32 | MJ/m2/d |
| L2 | `TIME.FOR:1072` | `Es=0.6108*exp((17.27*TempA)/(TempA+237.3))` (eq. 10) | ported as `saturation_vapor_pressure` (`radiation.rs:270`) | R | f32 | kPa |
| L3 | `TIME.FOR:1073` | `Ea=RHMean/100.*Es` | missing | R | f32 | kPa |
| L4 | `TIME.FOR:1074` | `Epsi=1.24*(Ea/TkelvA)**(1./7.)` (Brutsaert) | missing | R | f32 | none |
| L5 | `TIME.FOR:1075` | `EpsiA=max(0.,min((1.-0.84*Cover)*Epsi+0.84*Cover,1.))` | missing | R; the `min(...,1.)` and `max(0.,...)` limits: R*, trigger value outside `[0,1]` (not expected for these inputs) | f32 | none |
| L6 | `TIME.FOR:1076` | `EpsiS=min(0.9+0.18*ThetaT,1.)` | missing | R; the `1.` limit: N, trigger `ThetaT>0.5556` (`ths=0.43`, so unreachable with this soil) | f32 | none |
| L7 | `TIME.FOR:1077-1079` | `Rlu=EpsiS*sigma*TKelvS**4`; `Rld=EpsiA*sigma*TKelvA**4`; `Rnl=Rld-Rlu` | missing; sign: `Rnl` here is downward-minus-upward (added in `Rn=Rns+Rnl`, `TIME.FOR:1024`), unlike `RadLongNet`/`net_longwave` (`radiation.rs:329`, outward positive, `Rn=Rns-Rnl`, `TIME.FOR:579`) | R | f32 | MJ/m2/d |

### 2.5 `AeroRes` (`TIME.FOR:1088-1159`)

| ID | Anchor | Term / branch | Rust status | Reached | Precision | Conversions |
| --- | --- | --- | --- | --- | --- | --- |
| A1 | `TIME.FOR:1102-1108` | `rK=0.41`, `zm=zh=0.001`, `dl=0.`; `THeight=TempHeight/100.`; `WHeight=WindHeight/100.` | missing | R (`190 cm`, `200 cm`) | f32 | cm to m |
| A2 | `TIME.FOR:1111` | `Wind.gt.0.` | missing | R: `Wind=Wind_kmd/86.4` (`TIME.FOR:515`); records give 1.74-3.01 m/s and linear interpolation keeps `Wind>0` | f32 | km/d to m/s |
| A3 | `TIME.FOR:1112-1116` | neutral: `abs(TKelvS-TKelvA).lt.0.01`: `r_v=1./Wind/rK/rK*alog((THeight-dl)/zh)*alog((WHeight-dl)/zm)`; `goto 12` | missing | R*: needs `\|TempS-TempA\|<0.01 K` (not expected; decided by the run) | f32 | s/m |
| A4 | `TIME.FOR:1117-1121` | stability loop start: `psim=psih=0`; `do 11 i=1,6`; `uu=Wind*rK/(alog((WHeight-dl+zm)/zm)+psim)`; `r_v=1./uu/rK*(alog((THeight-dl+zh)/zh)+psih)` | missing | R | f32 | m/s, s/m |
| A5 | `TIME.FOR:1122-1125` | `i.eq.1`: `rvMin=0.1*r_v`, `rvMax=10.0*r_v` | missing | R | f32 | s/m |
| A6 | `TIME.FOR:1126-1131` | `i>1`: `r_v>rvMax` gives `r_v=rvMax`, `goto 12`; `r_v<rvMin` gives `r_v=rvMin`, `goto 12` | missing | R*: needs the stability correction to move `r_v` by more than a factor 10 (extreme `TempS-TempA`; not expected) | f32 | s/m |
| A7 | `TIME.FOR:1134-1135` | `Mo=-Ca*TKelvA*uu*uu*uu/rK/g/(Ca*(TKelvS-TKelvA)/r_v)`; `zeta=(THeight-dl)/Mo` | missing | R | f32 | m |
| A8 | `TIME.FOR:1136-1140` | `zeta.lt.0.` unstable: `xx=(max(0.,1.-16*zeta))**0.25`; `psih`, `psim` | missing | R*: `TempS>TempA`; sign flips with the diurnal and record-to-record air temperature | f32 | none |
| A9 | `TIME.FOR:1141-1144` | `zeta.gt.0` stable, `zeta.lt.1`: `psih=5.*zeta`; `psim=psih` | missing | R*: `TempS<TempA` (initial `TempS=25`, `TMean=27` for the first record) | f32 | none |
| A10 | `TIME.FOR:1145-1148` | `zeta.ge.1`: `psih=5.`; `psim=psih` | missing | R*: needs `THeight/Mo>=1` (strongly stable; not expected) | f32 | none |
| A11 | `TIME.FOR:1136`, `:1141` | `zeta=0` exactly: no `psi` update | missing | N: trigger `TKelvS=TKelvA` exactly after the `0.01 K` neutral test (cannot occur: the test at `:1112` returns first) | f32 | none |
| A12 | `TIME.FOR:1150` | loop ends after 6 passes without a clamp; `r_v` is the value from pass 6 | missing | R | f32 | s/m |
| A13 | `TIME.FOR:1151-1155` | no wind: `Diff0=2.12e-5`; `DiffT=Diff0*(TKelvA/273.15)**2`; `r_v=THeight/DiffT` | missing | N: trigger `Wind<=0` (a record with `Wind=0` or `Wind<0`) | f32 | s/m |

### 2.6 `UpdateEnergy` (`TIME.FOR:1166-1218`)

| ID | Anchor | Term / branch | Rust status | Reached | Precision | Conversions |
| --- | --- | --- | --- | --- | --- | --- |
| U1 | `TIME.FOR:1182` | `DeltaE=0.` | missing | R | f32 | none |
| U2 | `TIME.FOR:1183` | guard `rTop.gt.0..and.rTop.gt.vTop` | missing | R*: needs potential evaporation `rTop>0` and `rTop>vTop` (`rTop<=0` while `Prec>0`, record `tAtm=144`, since `rTop=-Prec+Evap1`) | f32 | both `rTop`, `vTop` in HYDRUS L/T, positive outward |
| U3 | `TIME.FOR:1184` | `row=(1.-7.37e-6*(TempS-4.)**2+3.79e-8*(TempS-4.)**3)*1000.` | f64 form private (`kernels.rs:119`) | R when U2 | f32 | kg/m3 |
| U4 | `TIME.FOR:1185-1186` | `DeltaE=(rTop-amax1(0.,vTop))*Const`; `DeltaE=DeltaE*tConv*tConv*tConv` | missing | R when U2 | f32 | HYDRUS M/T3 to kg/s3 |
| U5 | `TIME.FOR:1187` | guard `DeltaE.gt.0..and.abs(vTop).gt.0.` | missing | R* when U2; the `vTop=0` exclusion: N, trigger `vTop` exactly 0 | f32 | none |
| U6 | `TIME.FOR:1188-1190` | `Ca=1200.0`, `Cw=4180000.0`; `rLamb=rLamb/xConv*tConv*tConv*tConv` | missing | R when U5 | f32 | to kg/m/s3/K; `rLamb` is a dummy changed in place, recomputed at `HYDRUS.FOR:459` before each call |
| U7 | `TIME.FOR:1191` | `DeltaT=DeltaE/(Ca/r_h+rLamb/(dz/xConv)-Cw*(vTop*tConv/xConv))` | missing | R when U5 | f32 | `dz/xConv` m; `vTop*tConv/xConv` m/s |
| U8 | `TIME.FOR:1192-1193` | `DeltaSens=Ca*DeltaT/r_h`; `SensFlux=SensFlux+DeltaSens` | missing | R when U5 | f32 | kg/s3 (W/m2) |
| U9 | `TIME.FOR:1194` | `HeatFl=HeatFl-(DeltaE-DeltaSens)/tConv/tConv/tConv` | missing | R when U5 | f32 | to HYDRUS M/T3 |
| U10 | `TIME.FOR:1195` | `Evap=Evap-(rTop-amax1(0.,vTop))/xConv*tConv*row` | missing | R when U5 | f32 | HYDRUS L/T to kg/m2/s |
| U11 | `TIME.FOR:1200-1202` | `rConv=1000000./86400.`; `Balance=Rn-SensFlux/rConv-Lat*Evap/rConv+HeatFl/rConv*tConv*tConv*tConv` | missing (`heat/balance.rs:3`: no `lEnBal` terms) | R | f32 | W/m2 to MJ/m2/d |
| U12 | `TIME.FOR:1203-1204` | write guard `lPrint` and print cadence `nPrStep` and `iTemp.eq.1` | missing | R: cadence `nPrStep` as `SELECTOR.IN:34` (`1`, so every step) and second pass only | f32 `float(...)` | none |
| U13 | `TIME.FOR:1205-1207` | `.not.lMetDaily`: `write(43,110) t,Rns,Rnl,Rn,SensFlux/rConv,Lat*Evap/rConv,HeatFl/rConv*tConv*tConv*tConv,Balance` | missing | R | `t` double; others f32 | W/m2 to MJ/m2/d |
| U14 | `TIME.FOR:1208-1212` | `lMetDaily`: `write(43,120)` with `TempA`, `RH_A`, `Rst` appended | missing | N: trigger `lMetDaily=t` | f32 | none |
| U15 | `TIME.FOR:1216-1217` | formats `110` and `120`, both `12e13.5` | missing | `110`: R | n/a | n/a |

### 2.7 `Temper`/`SetUpHeat` `lEnBal` parts (`TEMPER.FOR`) and `TempAdj` interplay

| ID | Anchor | Term / branch | Rust status | Reached | Precision | Conversions |
| --- | --- | --- | --- | --- | --- | --- |
| T1 | `TEMPER.FOR:25-33` | `if(kTopT.lt.0.and..not.lEnBal)` override of `HeatFl` (`Cw*tTopA*...` plus vapor terms) | ported for the non-`lEnBal` flux top: `heat/transport.rs:224-243` (`top_heat_flux_vapor_terms`, `heat/vapor/adjust.rs:131`); no way to supply an external `HeatFl` | skipped under `lEnBal` (the `lEnBal` branch is taken: R); the override branch is N (trigger `lEnBal=f` with `kTopT<0`) | f32 | none |
| T2 | `TEMPER.FOR:43-44` | `SetUpHeat(...,lEnBal,...,HeatFl,...)` | ported without `lEnBal` (`heat/boundary.rs`) | R | f32 | none |
| T3 | `TEMPER.FOR:144-147` | `SetUpHeat` `kTopT.gt.0` Dirichlet top | ported | N under `lEnBal` (`kTopT` is forced to `-1`, `HYDRUS.FOR:268`); R for the `lEnBal=f` met case | f32 | none |
| T4 | `TEMPER.FOR:148-165` | `SetUpHeat` `kTopT.lt.0` flux top rows, levels 1 and 2 | ported (`heat/boundary.rs:255-271` region) | R | f32 | none |
| T5 | `TEMPER.FOR:166-168` | `.not.lEnBal`: `F(N)=F(N)-HeatFl`; `F(N)=F(N)-min(0.,HeatFl)` | ported: `heat/boundary.rs:269`, `:270` (comment at `:268` says `lEnBal` is false in the Supported set) | N under `lEnBal` (trigger `lEnBal=f`) | f32 | none |
| T6 | `TEMPER.FOR:169-171` | `lEnBal`: `F(N)=F(N)-HeatFl` once | missing | R | f32 | none |
| T7 | `TEMPER.FOR:48-50`, `:249-261` | `TempAdj` flux-top branch (`kTopT.lt.0`), including `if(kTopT.eq.-1) F(N)=F(N)-tTopA*Cv*(vVNew(N)+vVOld(N))/2.` at `:255` | ported: `heat/vapor/adjust.rs:72-128` (`adjust_boundary_rows`, `k_top_t == -1` at `:112`) | R: first time this branch is taken in a met case (the existing met case has `kTopT=1`); `tTopA=25` from `ATMOSPH.IN` since `tPeriod=0` | f32 | `Cv=1.8e+6/xConv/tConv/tConv` |
| T8 | `TEMPER.FOR:58-60` | `dtMaxT=1.e+30`; `Cv=1.8e+6/xConv/tConv/tConv` | missing | R | f32 | none |
| T9 | `TEMPER.FOR:61-66` | `lEnBal`, `iTemp.eq.0`: `dtMaxT=abs(Cap(N)*(x(N)-x(N-1))/(max(0.1,TempN(N))*(Cw*vNew(N)+Cv*vVNew(N))))` | missing (no `dt_max_t`/`dtMaxT` in `crates/hydrus-core/src`; controller `driver.rs:878` has no `dtMaxT` input) | R (pass 0 only; no division guard for a zero denominator) | f32 | none |
| T10 | `TEMPER.FOR:67-69` | `dTempMax=2.`; `dTemp=abs(TempN(N)-TempO(N))`; `dtMaxT=min(dtMaxT,dTempMax/max(0.1,dTemp)*dt)` | missing | R (both passes) | f32 | none |
| T11 | `TEMPER.FOR:20-22` | `tTopA=tTop+Ampl*sin(2.*PI*sngl(t)/tPeriod-7.*PI/12.)` when `tPeriod.gt.0.` | missing (`heat/config.rs:168-170` rejects `t_period>0`) | N: trigger `tPeriod>0` (`tTopA=tTop`) | f32 | none |

### 2.8 `MeteoInt` and `Meteo` parts that reach `Evapor` (`TIME.FOR`)

| ID | Anchor | Term / branch | Rust status | Reached | Precision | Conversions |
| --- | --- | --- | --- | --- | --- | --- |
| M1 | `TIME.FOR:872-885` | `MeteoInt(1)` (init): `O=N`, current `=N` for all six series | missing (`MetForcing` keeps no raw series) | R (`TIME.FOR:370`) | f32 | none |
| M2 | `TIME.FOR:886-893` | `MeteoInt(2)` (record advance): `tAtm2O=tAtm2`, `O=N` | missing | R (`TIME.FOR:386`, at each record boundary) | f32 (`tAtm2` double) | none |
| M3 | `TIME.FOR:895-896` | `Rad=RadO+(RadN-RadO)*...`; `if(lEnBal) Rad=RadN` | missing | R: `Rad` is the later record's value for the whole interval | f32 | none |
| M4 | `TIME.FOR:897-900` | linear interpolation of `TMaxA`, `TMinA`, `Wind`, `RHMean` with `(sngl(t)-tAtm2O)/(tAtm2-tAtm2O)` | missing | R | f32 with a double `tAtm2` operand | none |
| M5 | `TIME.FOR:901-903` | `SunHours` interpolation; `if(lEnBal) SunHours=SunHoursN` | missing | R | f32 | none |
| M6 | `TIME.FOR:420-424` | `lEnBal.and..not.lMetDaily` call of `MeteoInt(3)` inside `Meteo(3)` (every step, before the passes) | missing | R | n/a | n/a |
| M7 | `HYDRUS.FOR:451-456` | the post-`WatFlow` `MeteoInt(3)` call | missing | N unless a `WatFlow` retry occurs (section 5) | n/a | n/a |
| M8 | `TIME.FOR:516`, `:1507` | `if(lEnBal) return` in `SetMeteo` and `SetDayMet`: `CropRes`, `TAver`, Penman-Monteith terms, `Prec`/`rSoil` are skipped | n/a (Rust computes bare-soil `EvapP` for the lEnBal=f case) | R (`SetMeteo`); `SetDayMet` N (trigger `lMetDaily=t`) | n/a | n/a |
| M9 | `INPUT.FOR:1024-1038` | `METEO.OUT` header: `lEnBal`, `.not.lMetDaily` writes `write(43,110)` (`:1027`) | missing | R | n/a | n/a |
| M10 | `HYDRUS.FOR:251`, `:268` | `if(lEnBal) iCrop=0`; `if(lEnBal) kTopT=-1` | `heat/config.rs:134` and `meteo/config.rs:185` reject `lEnBal` | R (`iCrop` already `0`; `kTopT` changes from `1` to `-1`) | integer | none |

### 2.9 Facts that bear on the table

- F1. `Evapor` receives `t` in model time units (hours) and uses `DayNo=mod(sngl(t),365.)` and `HourNo=24.*mod(DayNo,1.)`.
  With `tConv=1/3600`, `DayNo` is hours, so `RadGlobal` runs on a day number of up to 240, and `HourNo` is 24 times the
  fractional hour. `SetMeteo` converts to days (`DayNo=sngl(tAtm)/TTConv`, `TIME.FOR:498`) but `Evapor` does not. This is
  source behavior; port literally. The Rust daily path builds `day_no=(a.t_atm/tt_conv) as f32` (`meteo/forcing.rs:151`)
  and so is in days.
- F2. `RadLongNet1` takes `Cover` from `Cloudiness` (`1-n_N` for `iSunSh=0`); the Rust `calculate_net_radiation` is a
  different, daily path.
- F3. `xLatent` has volumetric units; `Lat=xLatent(TempA)/row` divides by `row` at `TempS`, not `TempA` (`TIME.FOR:1047`).
  The result equals mass latent heat only when `TempA=TempS`. Candidate for the source-defect register; not
  confirmed numerically here.

## 3. Branches reached and not reached

For the `vapor_met_enbal_bare_soil_on` inputs (`iRadiation=1`, `iSunSh=0`, `lMetDaily=f`, `iMetHour=0`,
`tPeriod=0`, `Wind>0`, `iCrop=0`).

Reached from the inputs (`R`):

- `HYDRUS.FOR:405-414`, `:451` condition evaluation (`:457-466`), `:462-465`, `:496-499`; `Temper` with `lEnBal`
  (`TEMPER.FOR:61-70`, `:169-171`); `TempAdj` flux top (`TEMPER.FOR:249-261`).
- `Meteo(3)` `MeteoInt(3)` every step (`TIME.FOR:420-424`, `:894-903`) with `Rad=RadN`, `SunHours=SunHoursN`.
- `Evapor`: E1, E2, E4, E5, E7, E8 (`iRadiation.ne.2`), E9-E11, E13a (via `iMetHour=0`), E13c, E14b, E14d, E16-E18,
  E19a, E20-E22a, E22c-E24d.
- `RadGlobal`: G1-G7. `Cloudiness`: C1. `RadLongNet1`: L1-L5, L7.
- `AeroRes`: A1, A2, A4, A5, A7, A12.
- `UpdateEnergy`: U1, U11, U12, U13, U15 (110).

Reachable, decided by the trajectory (`R*`; the run of task 34.2.2 settles them): E14c, E19b, E22b (`Evap` clamp),
A3 (neutral), A6 (`r_v` clamps), A8/A9 (unstable/stable), A10 (`zeta>=1`), L5 limits, U2-U10 (correction branch;
needs `rTop>0` and `rTop>vTop`).

Not reached, with the trigger that would reach each:

| IDs | Branch | Trigger |
| --- | --- | --- |
| E3, T11 | `tPeriod.gt.0.` sinusoid | `tPeriod>0` (heat record `SELECTOR.IN:41`) |
| E6, E15, U14, M8 (`SetDayMet`) | `lMetDaily` branches | `lMetDaily=t` |
| E8 else | `Rn=Rad` | `iRadiation=2` |
| E12a, E13a (second operand) | `iRadiation.eq.0` | `iRadiation=0` |
| E12b, C4 | `iSunSh.eq.3` and its `iMetHour` sub-branches | `iSunSh=3` |
| E13b, C3 | `iSunSh=2` | `iSunSh=2` |
| C2 | `iSunSh=1` | `iSunSh=1` |
| E13d | `RadH=Rad` | `iMetHour=1` and `iRadiation.ne.0` (first record at most 0.9999 day after `tInit`) |
| E14a | `Albedo=0.25` | `ThNew(NumNP)<=0.1` (`hNew(NumNP)<=-1754 cm` here; needs `hCritA<=-1754` or other soil parameters) |
| L6 limit | `EpsiS=1` | `ThetaT>0.5556` |
| A11 | `zeta=0` | cannot occur after the `0.01 K` test |
| A13 | no-wind branch | `Wind<=0` |
| U5 (`vTop=0` part) | `abs(vTop).gt.0.` false | `vTop` exactly 0 |
| T3, T5 | `kTopT>0` Dirichlet top; `.not.lEnBal` double subtraction | `lEnBal=f` |
| M7 | post-`WatFlow` `MeteoInt(3)` | a `WatFlow` call with more than `MaxIt` iterations (a retry); see section 5 |
| E24c (sign) | `Prec<0` in `rTop=-Prec+Evap1` | negative `Prec` in `ATMOSPH.IN` |

## 4. `vTop` mapping

`vTop` is a single real variable (`WATFLOW.FOR` dummy `vTop`, `HYDRUS.FOR:431`). It is assigned in two places
and `UpdateEnergy` reads whichever assigned it last in the final `WatFlow` call of the pass
(`HYDRUS.FOR:462`). Both assign "positive outward".

`WatFlow` iteration (one Picard pass): `SetMat` (`:64`), `Reset` (`:78`), `Shift` (`:86`), `hTemp=hNew`
(`:90-92`), `Gauss` (`:93`), `Iter=Iter+1`, `ItCum=ItCum+1` (`:102-103`), convergence test (`:106-127`), loop or
accept (`:128-156`). The last iteration's `Reset` and `Shift` both run before that iteration's `Gauss`, so both
see the heads, `ThNew` and conductivities of the start of the last iteration (`hTemp`), not the accepted heads.

Reset (`WATFLOW.FOR:173-304`):

- `ThNew(i)=ThOld(i)+(ThEq(i)-ThOld(i))*Rate` at `:193-195` (before the `:154` correction), `Rate=1` here.
- `vTop` at `WATFLOW.FOR:293`, assembled before `PT=PT-rTop` (`:294`):
  `vTop=-sngl(ST)*hNew(N-1)-sngl(RT)*hNew(N)+sngl(PT)`, with
  `ConA=(Con(N)+Con(N-1))/2` (`:273`; arithmetic, `lGeom=.false.` at `:190`), `B=ConA*Grav` (`:276`),
  `ConA=ConA+(ConVh(N)+ConVh(N-1))/2.` (`:277`, `lVapor`), `dxA=x(N)-x(N-1)`, `dx=dxA/2` (`:271-272`),
  `F2=Cap(N)*dx/dt*fRE*Rate` (`:282`), `RT=ConA/dxA+F2`, `ST=-ConA/dxA` (`:283-284`),
  `PT=F2*hNew(N)-(ThNew(N)-ThOld(N))*dx/dt*fRE-Sink(N)*dx-B` (`:285`) and, for `lVapor`,
  `PT=PT-ConTA*(Temp(N)-Temp(N-1))/dxA-(ThVNew(N)-ThVOld(N))*dx/dt` (`:291`, `ConTA` from `ConVT`).
  `ST`, `RT`, `PT` are `double precision`; `sngl` rounds each before the sum (`:293`). The `F2*hNew(N)` terms
  cancel mathematically; in single precision they cancel only to rounding.
- Net form: `vTop = -ConA*(hNew(N)-hNew(N-1))/dxA - B - (ThNew(N)-ThOld(N))*dx/dt - Sink(N)*dx
  - ConTA*(Temp(N)-Temp(N-1))/dxA - (ThVNew(N)-ThVOld(N))*dx/dt`, all at the start-of-iteration heads.

Shift (`WATFLOW.FOR:359-429`): the `vTop` assignment is at `:400-407`, only when `TopInf` and `abs(KodTop).eq.4`
(or `abs(KodTop)=1` with `rTop>0`) (`:393-394`) and `KodTop.gt.0` (`:395`): 
`vTop=-(Con(N)+Con(M))/2.*((hNew(N)-hNew(M))/dx+Grav*fRE)-(ThNew(N)-ThOld(N))*fRE*dx/2./dt-Sink(N)*dx/2.`
(`:400-401`), then `-(ConVh(N)+ConVh(M))/2.*(hNew(N)-hNew(M))/dx-(ConVT(N)+ConVT(M))/2.*(Temp(N)-Temp(M))/dx`
for `lVapor` (`:405-407`), with `M=N-1`, `dx=x(N)-x(M)`. All `real` (single). It then sets `KodTop=-4` if
`abs(vTop).gt.abs(rTop).or.vTop*rTop.le.0.` (`:408-410`) or the `hCritA` condition (`:411-412`). When
`KodTop.lt.0` at `Shift` entry, the `else` branch (`:413-426`) can set `KodTop=4` and `hTop` but never assigns
`vTop`.

Mapping to the two top modes of the case (`KodTop=-4` start; `TopInf=t`):

| Top mode in the last (accepted) iteration | `vTop` read by `UpdateEnergy` | Anchor |
| --- | --- | --- |
| Flux (`KodTop.lt.0` at `Shift` entry) | the `Reset` value of that iteration: `-ST*hNew(N-1)-RT*hNew(N)+PT` at the start-of-iteration heads, `ThNew` from `Reset`, vapor storage term included | `WATFLOW.FOR:293` |
| Head (`KodTop.gt.0` at `Shift` entry) | the `Shift` value, which overwrites the `Reset` value in the same iteration: same heads and `ThNew`, vapor storage term absent, `Sink` and storage on the half cell as above | `WATFLOW.FOR:400-407` |
| Flux in the last iteration but flipped to `-4` by `Shift` in it (`:409`) | the `Shift` value (computed before the flip) | `WATFLOW.FOR:400-410` |
| Head mode entered by the `else` branch of `Shift` in the last iteration (`KodTop` `-4` to `4`, `:421-425`) | the `Reset` value of that iteration (the `Shift` `else` branch does not assign `vTop`) | `WATFLOW.FOR:293`, `:413-426` |

Difference between the two forms at equal heads: only the vapor storage term `-(ThVNew(N)-ThVOld(N))*dx/dt`
(`WATFLOW.FOR:291`, `dx=dxA/2`), present in `Reset` and absent in `Shift`; the `Shift` conductance terms
(`:400-407`) and the `Reset` terms (`:273-292`) are otherwise the same expressions.

A `WatFlow` retry (`:136-149`) restarts at label `11` (`:149`); `vTop` of the discarded attempt is overwritten.

Rust values (stored per-iteration data):

| Quantity | Rust location | What it is |
| --- | --- | --- |
| `VaporWaterTrial.pre_solve_heads` | `heat/vapor/mod.rs:636`, filled from `iterate_heads` (`water_solver.rs:309`, moved `:531`, `:554`, `:626`) | heads at the start of the accepted (last) Picard iteration: the Fortran `hTemp` seen by `Reset`/`Shift` |
| `VaporWaterTrial.pre_solve_liquid_water_contents` | `heat/vapor/mod.rs:637`; `liquid_theta` `water_solver.rs:329`, `:529`, `:627` | the `Reset` `ThNew` (`WATFLOW.FOR:193-195` analogue), before the `:154` correction |
| `VaporWaterTrial.pre_solve_liquid_capacities` | `heat/vapor/mod.rs:638` | `capacities` of that iteration |
| `VaporWaterTrial.properties` | `heat/vapor/mod.rs:641`, struct `:536-543` (`liquid_conductivities`, `vapor_head_conductivities`, `vapor_thermal_conductivities`, `vapor_contents`, `effective_hydraulic_capacities`); computed at `water_solver.rs:343` | `Con`, `ConVh`, `ConVT`, `ThVNew` and capacities of that iteration |
| `VaporWaterTrial.timestep`, `iterations`, `retries` | `heat/vapor/mod.rs:633` (`timestep`), `:634` (`iterations`), `:635` (`retries`) | step `dt` and iteration/retry counts |
| `VaporWaterTrial.candidate`, `.liquid_face_fluxes`, `.vapor_face_fluxes` | `heat/vapor/mod.rs:630`, `:642-643`; filled `water_solver.rs:560-609` | converged heads and `theta` (corrected), and top-face fluxes from the converged heads |
| `vapor_upper_flux_row` | `heat/vapor/water.rs:347-382` | the Rust `ST`/`RT`/`PT` of `Reset`: `lower=-con_a/dx_a`, `diagonal=con_a/dx_a+storage`, `rhs=storage*h+... -(vapor_water_new-vapor_water_old)*half/dt` (`:370-380`); the `-rTop` is applied later by `transform_boundary_row` (`water_solver.rs:419-430`, `:438-451`) |
| `VaporAtmosphericState.v_top` | `atmospheric.rs:382` (struct `:372`) | set to `trial_v_top(...)` of the kept trial (`atmospheric.rs:622`, `:644`, stored `:673`); doc says "the `vTop` of `Shift`" |
| `VaporSwitchRecord.v_top` | `atmospheric.rs:425` | the `v_top` used at each switch decision |

What is and is not stored:

- Stored: the start-of-last-iteration heads, `ThNew` and per-node properties (rows above). Every input of
  `vapor_upper_flux_row` and `trial_v_top`'s `Shift` form for the last iteration is available from the trial plus caller-owned
  data (`temperature_estimate`, `sink`, accepted old state). `water_solver.rs` does not need changes to expose those.
- Not stored: the `ST`/`RT`/`PT` row values. `vapor_upper_flux_row` is called inside the iteration only for the
  `ClosedFlux`, `FreeDrainage` and `FixedHeadLowerFluxUpper` boundary pairs (`water_solver.rs:363-399`; this case in
  flux mode is `FixedHeadLowerFluxUpper`, `:391-399`) and the row is consumed by `transform_boundary_row`
  (`:437-456`) and then dropped. There is no per-iteration `vTop` and no per-iteration top-mode record: Rust decides the
  mode at step level (`atmospheric.rs:583-658`, "D-10"), with `VaporSwitchStage::{Reset,PreSolve,PostSolve}`
  (`atmospheric.rs:407-417`).
- Flux-mode `vTop` is therefore reproducible as `-row.lower*h[n-2] - row.diagonal*h[n-1] + row.rhs` from the stored
  `pre_solve_heads` and a rebuilt `VaporWaterRowsInput` (as `water_solver.rs:344-358`), or by storing the value at
  `water_solver.rs:371-398`. Head-mode `vTop` is reproducible from the same stored fields with the `Shift` expression
  (`WATFLOW.FOR:400-407`). Rust is f64; the source rounds to single (`sngl`, `real`).

Does `trial_v_top` (`atmospheric.rs:501-510`) equal either?

`trial_v_top = liquid_face_fluxes[n-1] + vapor_face_fluxes[n-1] - (candidate.theta[N] - state.theta[N])*dx/2/dt - sink[N]*dx/2`
(`:505-509`). No, it equals neither exactly:

- It has the `Shift` structure (`WATFLOW.FOR:400-407`): face liquid flux, `ConVh` and `ConVT` vapor face fluxes (built at
  `water_solver.rs:593-609`), half-cell storage and sink, no vapor storage term.
- It differs from the head-mode `Shift` value by the evaluation point: converged heads (`candidate.heads`) instead of
  `pre_solve_heads`, and the corrected `candidate.water_contents` (`water_solver.rs:564`) instead of the `Reset` `ThNew`.
  The conductivities and capacities are the last iteration's (`properties`).
- It differs from the flux-mode `Reset` value by the same two points and additionally by the missing vapor storage term
  `-(vapor_water_new-vapor_water_old)*half/dt` (present at `heat/vapor/water.rs:379`).
- The size of the evaluation-point difference is not measured here.

## 5. `MeteoInt(3,...)` reach (`HYDRUS.FOR:451-456`)

Condition: `ItCum.gt.ItCumO+MaxIt.and..not.lMetDaily`, with `MaxIt=20` (`SELECTOR.IN:17`). `ItCumO=ItCum` is set before each
`WatFlow` call (`HYDRUS.FOR:418`) and `ItCum` rises by one per Picard iteration (`WATFLOW.FOR:103`), so the condition is "this
call used more than 20 iterations".

Within one `WatFlow` attempt the loop exits when `Iter.ge.MaxIt` (`WATFLOW.FOR:129-130`), so a converged attempt uses at most
`MaxIt` iterations. A call can exceed `MaxIt` only after a retry: a failed attempt ends at `Iter=MaxIt`
(`:128-150`), adds `MaxIt` iterations to `ItCum`, cuts `dt` to `dt/3`, resets `t=tOld+dt` (`:144-146`) and restarts
(`:149`); the next attempt adds at least two more (`Iter.le.1` forces a second iteration, `:128`). Hence the condition
holds if and only if a retry occurred in that call, and a retry always shortens the step (`dt/3`), which breaks the
`0.1 h` grid.

Evidence in the existing met fixture (`lEnBal=f`; read-only):

- `reference/vapor_fortran/fixtures/vapor_met_bare_soil_on.json` has 11 print times (0, 24, ..., 240 h) and no iteration
  counts. `reference/vapor_fortran/fixtures/vapor_met_bare_soil_on_tlevel.json.gz` has 2400 rows with no `Iter`/`ItCum`
  field (`T_LEVEL.OUT` format 170, `OUTPUT.FOR:286`, carries none). The iteration counts of the Fortran run are not stored.
- The `_tlevel` rows are on an exact `0.1 h` grid: the times run from `0.1` to `240.0` and every one of the 2399
  consecutive differences is `0.1`. A retry (`dt/3`) would leave a non-`0.1` step, so no `WatFlow` retry occurred in that run,
  hence `ItCum-ItCumO<=MaxIt` for every call and `MeteoInt(3)` at `:452` never fires there.
- `crates/hydrus-core/tests/vapor_met_parity.rs:13-14` records that the source "stops at at most two Picard iterations" for
  this case; that is a comment, not a stored count.
- The case is `lEnBal=t`, with `rTop` and `HeatFl` from `Evapor`, so its iteration counts can differ from the `lEnBal=f` run.
  Section 5 is a judgement from the `lEnBal=f` run, not a measurement of the new case.

Judgement: not reached for this case unless a retry occurs; the `0.1 h` grid check in task 34.2.2 (G-0) detects a retry.
Trigger: any `WatFlow` call in the run with more than 20 iterations, which needs a non-converged attempt and a
`dt/3` retry.

Reach of the other `MeteoInt(3)` call (`TIME.FOR:420-424` inside `Meteo(3)`): reached on every step (M6).
A post-`WatFlow` call (`:452`) would re-interpolate at the retried `t` and affect only the next pass's `Evapor`
inputs, because step 3 (`Evapor`) of the same pass has already run.

## 6. Data `Evapor` needs that `MetForcing` does not provide

`MetForcing` (`meteo/forcing.rs:88-91`) holds `records: Vec<(f64, AtmosphericRates)>` and `top_temperatures: Vec<f64>`.
`MetForcing::new` (`:95`) computes the per-record bare-soil `evap_p` via `calculate_bare_soil_et` (`:147-166`) and then
discards the raw `Rad`, `TMax`, `TMin`, `RHMean`, `Wind`, `SunHours`. `AtmosphericRates` carries `precipitation` (absolute value,
`:169`) and `evaporation` (`evap_p*r_conv/tt_conv`, `:170`); `top_temperatures` is `(t_max+t_min)/2` (`:174`).

Per-step (per-pass) values `Evapor` needs:

| Need | Source | Available now |
| --- | --- | --- |
| `TMaxA`, `TMinA`, `Wind` (m/s), `RHMean`, linear in `t` between record `O` and record `N` | `MeteoInt(3)` (`TIME.FOR:897-900`) | no. Raw record values are not retained; only `MeteoRecord` inputs to `new` (`meteo/series.rs:12-27`) |
| `Rad` = later record's value, `SunHours` = later record's value | `TIME.FOR:896`, `:903` | no (same) |
| record times `tAtm2O`, `tAtm2` | `MeteoInt(2)` (`TIME.FOR:887`) | partly: record `tAtm` is in `records` (`forcing.rs:89`); the interpolation window is not exposed |
| first-record `iMetHour` | `TIME.FOR:500-505` (`tAtm(1)-tInit` vs `0.9999*TTConv`) | no: not in `MeteoConfig` (`meteo/config.rs:20-`) or `MeteoRecord` |
| `Latitude`, `LongWaveRadA`, `LongWaveRadB`, `WindHeight`, `TempHeight`, `iRadiation`, `iSunSh` | `Meteo.in` | yes: `MeteoConfig` (`meteo/config.rs:20-45`; `latitude`, `radiation.long_wave_rad_a/b` `meteo/mod.rs:212-`, `wind_height`, `temp_height`, `i_radiation`, `i_sun_sh`) |
| `ShortWaveRadA/B`, `Albedo` input, `LongWaveRadA1/B1` | `Meteo.in` | present in `RadiationParams` (`meteo/mod.rs:212-`) but not used by `Evapor` for this case (`iRadiation=1`; `RadLongNet1` takes no `A1/B1`; `Albedo` is recomputed) |
| `tPeriod` | heat deck (`SELECTOR.IN:41`) | `HeatConfigInput.t_period` (`heat/config.rs:116`) exists, but `HeatConfig::new` rejects `t_period>0` (`heat/config.rs:168-170`, `SinusoidalTopNotSupported`); not in `MetForcing` |
| `t` as single precision (`sngl(t)`) | `Evapor` | the driver tracks `f64` time |
| signed `Prec` | `ATMOSPH.IN` | partly: `AtmosphericRecord.precipitation` is signed (`forcing.rs:23`), but `MetForcing` stores `abs` (`:169`) |
| `TempS` = `0.5*TempN(NumNP)+0.5*TempO(NumNP)` | `HYDRUS.FOR:407` | driver-owned: `snapshot.temperatures` and `heat1` (`heat/vapor/driver.rs:638`, `:673`) |
| `hNew(NumNP)`, `ThNew(NumNP)` of the pass | `HYDRUS.FOR:408-413` | driver/water-owned: `guess`/`trial1.candidate.heads`, `candidate.water_contents` (see section 1) |
| `xConv`, `tConv` | `INPUT.FOR:187-199` | yes: `VaporConfig::x_conv`, `t_conv` (`heat/vapor/mod.rs:141`, `:144`); `MetForcing::new` takes them (`forcing.rs:99-100`) |
| for `UpdateEnergy`: `vTop`, `rLamb` (`TPar(4..6,M)`, `ThNew(NumNP)`), `dz=x(NumNP)-x(NumNP-1)`, `TLevel`, `nPrStep`, `lPrint` | `HYDRUS.FOR:458-465` | `vTop`: section 4. `rLamb`: needs `heat_materials` (`VaporWaterHeatDriver.heat_materials`, `heat/vapor/driver.rs:152`) and the top `theta`. `dz`: `x` (`heat/vapor/driver.rs:150`). Print cadence: test harness only |

Also needed and absent: an `Evapor` result carrier for the per-pass `HeatFl`, `rTop`, `Evap`, `SensFlux` and `Balance`, and the
`METEO.OUT` row (`t`, `Rns`, `Rnl`, `Rn`, `SensFlux/rConv`, `Lat*Evap/rConv`, `HeatFl/rConv*tConv**3`, `Balance`) for the second
pass only (`TIME.FOR:1203-1207`).

Related behavior: `rTop` under `lEnBal` is set by `Evapor` every pass (`TIME.FOR:1056`), whereas the Rust atmospheric step
holds `r_top` constant over a forcing record (`atmospheric.rs:541-556`) and sets it from `rates.evaporation-rates.precipitation`.
The `Shift` decision reads `rTop` (`WATFLOW.FOR:408`).

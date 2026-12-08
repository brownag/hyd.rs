# Fortran source defects register

Suspected defects in the pinned HYDRUS Fortran source (`src_reference/*.FOR`)
that the Rust compatibility port (`crates/hydrus-core/src/solute_fortran_compat/`)
reproduces on purpose, so its output matches the reference program.

## Rules

- The compatibility port keeps each defect exactly as the source has it. A fix
  belongs in a separate, documented non-compat mode and must not claim
  Fortran parity.
- Each entry has an ID (`SD-NNN`). Code that reproduces it carries a comment
  naming the ID and this file.
- Each entry has at least one pinning test named `source_defect_sdNNN_*`, with
  a doc comment naming the ID. The test must fail if the defect is "fixed".
  `cargo test -p hydrus-core source_defect_` runs them all.
- Add an entry only after checking the behaviour against every other site in
  the source that computes the same quantity. A pattern that is consistent
  everywhere is a modelling choice, not a defect (see "Not defects").

## Entries

### SD-001 — `MassInit` scales Henry's constant by the sorption temperature coefficient

- **Source:** `SOLUTE.FOR:1933` (`MassInit`):
  `Par(6)=ChPar(jjj+10,M)*exp(TDep(jjj+ 7)*TT) !xKH`
- **Expected:** `TDep(jjj+10)`. All ten other Henry's-constant sites use it,
  e.g. `SOLUTE.FOR:80,210,329,462,544,890,923,1529`.
- **Effect:** wrong liquid concentration from total-mass initialization
  (`lMassIni`) when the gas phase matters (`xKH≠0`), the temperature differs
  from the reference, and `TDep(jjj+7)≠TDep(jjj+10)`.
- **Port:** `solute_fortran_compat/initialization.rs` (`mass_init`).
- **Pinning test:** `initialization::tests::source_defect_sd001_mass_init_xkh_uses_xks_temperature_factor`.
- **Status:** reproduced; not reported upstream.
- **Modern HYDRUS:**
  - **Version:** untested
  - **Date:** untested
  - **Verdict:** untested
  - **Evidence:** untested

### SD-002 — Bacteria second-site sorption uses the first site's rates

- **Source:** `SOLUTE.FOR:1942` (`MassInit`) and `SOLUTE.FOR:1698` (`NonEqInit`):
  `xKs2=Theta(i)*rKa1/.../rKd1`. `rKa2`/`rKd2` are computed just before
  (`:1940–1941`, `:1696–1697`) and never used.
- **Expected:** `rKa2/.../rKd2`.
- **Effect:** with bacteria transport (`lBact`) and two sites with different
  rates, initialization sets the second site as a copy of the first:
  `Sorb2` in `NonEqInit`, and `Par(3)=2·xKs1` in `MassInit`.
- **Port:** `solute_fortran_compat/initialization.rs` (`mass_init`, `non_eq_init`).
- **Pinning tests:**
  `initialization::tests::source_defect_sd002_mass_init_xks2_reuses_first_site_rates`,
  `initialization::tests::source_defect_sd002_bacteria_xks2_reuses_first_site_rates`.
- **Status:** reproduced; not reported upstream.
- **Modern HYDRUS:**
  - **Version:** untested
  - **Date:** untested
  - **Verdict:** untested
  - **Evidence:** untested

### SD-003 — `Solute` overwrites the water iterate `hTemp` through its `vCorr` argument

- **Source:** `HYDRUS.FOR:510-511` passes `hTemp` in the `vCorr` position of
  `call Solute(...)`; `SOLUTE.FOR:11,30` declare it `vCorr(NumNP)` and
  `SOLUTE.FOR:741` assigns `vCorr(i)=ThG*Dg*TauG*derK` for every node.
- **Expected:** a separate scratch array. `hTemp` is the previous water iterate
  that `SetMat` (`WATFLOW.FOR:470,473`), `Reset` and `Update` read on the next step.
- **Effect:** after each solute step with `lChem`, `hTemp` holds the gas-diffusion
  velocity correction (0 when `Dg=0` or the Henry gradient is 0). `Update`
  rewrites `hTemp` at most nodes, so the alias shows at nodes it does not
  rewrite (Dirichlet boundary nodes) through the `hi1` blend in `SetMat`, which
  changes `Con`, `Cap` and `ThEq`, and so step selection.
- **Port:** `solute_fortran_compat/compat_runner.rs` (`alias_h_temp_to_v_corr`,
  called after the solute step). It copies the solver's final `v_corr`
  (`driver.rs`, `st.v_corr`), not zero, so decks with `Dg>0` are exact.
- **Pinning test:** `compat_runner::tests::source_defect_sd003_htemp_aliases_vcorr_on_dirichlet_nodes`.
- **Status:** reproduced; not reported upstream.
- **Modern HYDRUS:**
  - **Version:** untested
  - **Date:** untested
  - **Verdict:** untested
  - **Evidence:** untested

### SD-004 — `SetMat` table interpolation reads row `NTab+1`

- **Source:** `WATFLOW.FOR:482-484` (`Con`) and `:515-518` (`Cap`, `Theta`):
  `iT=int((alog10(-hiM)-alh1)/dlh)+1`, then `hTab(iT+1,1)`, `ConTab(iT+1,M)`,
  `CapTab(iT+1,M)`, `TheTab(iT+1,M)`. `iT` is not bounded by `NTab-1`.
- **Expected:** `iT` limited to `NTab-1`. The `iModel.eq.nTabMod` branches
  (`:491-497`, `:527-533`) loop `j=1,NTab-1` and cannot overrun, so the
  `lTable` branches are the only unbounded sites.
- **Effect:** when `hiM` is within rounding of the last node `hTab(NTab)`,
  `iT=NTab` and the interpolation reads row `NTab+1`. The tables are
  `ConTab(NTabD,NMatD)` with `NTabD=100`, `NMatD=20` (`HYDRUS.FOR:48-50,75,90`)
  and `NTab(1)=100` (`INPUT.FOR:1590`), stored column-major, so
  `ConTab(101,M)` is `ConTab(1,M+1)`: the next material's first row, and zero
  for the last material. Only column 1 of `hTab` is generated for
  `iModel<nTabMod` (`INPUT.FOR:774-781`), so `hTab(101,1)` is `hTab(1,2)=0`.
- **Port:** `solute_fortran_compat/water_compat.rs` (`tab_elem` and the `lTable`
  branches of `set_mat`). The old clamp `iT<=NTab-2` is gone; `tab_elem`
  reproduces the column-major read with the same `NTabD`/`NMatD`.
- **Pinning test:** `water_compat::tests::source_defect_sd004_set_mat_reads_past_table`
  (two materials; fails if the read is clamped).
- **Status:** reproduced; not reported upstream.
- **Modern HYDRUS:**
  - **Version:** untested
  - **Date:** untested
  - **Verdict:** untested
  - **Evidence:** untested

### SD-005 — Node-1 row assembles `c1=c2` for total-flux inflow at zero velocity

- **Source:** `SOLUTE.FOR:816-818` (`MatSet`, Level 2, `kBotCh.eq.-1` with
  `vN(1).le.0`): `D(1)=-1.`, `E(1)=1.`, `F(1)=0.`.
- **Expected:** the natural row of the same branch used when `vN(1).gt.0`
  (`SOLUTE.FOR:811-814`, `D(1)=D1`, `E(1)=E1`, `F(1)=F1+F2+...`). The node-N
  rows (`SOLUTE.FOR:894-915`) use the same natural form with no `c_N=c_{N-1}`
  replacement.
- **Effect:** with `kTopCh=0` and zero water flux, the `diffusion_cosine` case
  reaches the `c1=c2` row on every step, and dissolved-plus-sorbed inventory
  falls below the exact value (1.72). The 22.4.2 study measured an error of
  -3.8e-3 at 17 nodes, t=1.0 (`planning/master/M5V_STUDY_22_DIFFUSION.md:115`).
  The pinning test measures 3.66e-3 absolute (2.1e-3 relative).
- **Port:** `solute_fortran_compat/boundary.rs` (`assemble_lower`).
- **Pinning test:** `source_defect_sd005_diffusion_end_row_loses_inventory`
  (`crates/hydrus-core/tests/source_defect_sd005.rs`).
- **Status:** reproduced; not reported upstream.
- **Modern HYDRUS:**
  - **Version:** untested
  - **Date:** untested
  - **Verdict:** untested
  - **Evidence:** untested

### SD-006 — Campbell thermal conductivity carries an `xConv/tConv**3` factor the default branch lacks

- **Source:** `TEMPER.FOR:300` (`TempCap`, Campbell branch):
  `Cond(i)=amax1(0.,XLamb*xConv/tConv/tConv/tConv)`. The default branch at
  `TEMPER.FOR:286` (`Cond(i)=amax1(0.,TPar(4,M)+TPar(5,M)*th+TPar(6,M)*sqrt(th))`)
  applies no unit factor. Conversion factors come from `Conversion` (`INPUT.FOR:182-201`):
  `xConv=100` for `LUnit="cm"`, `tConv=1/3600` for `TUnit="hours"`.
- **Expected:** the two branches of one conductivity routine on the same unit basis.
  The source does not settle which basis is intended: the default branch (`:286`) is
  unscaled and the Campbell branch (`:300`) is scaled by about 4.7e12 at cm and hours. The
  manual that would decide is absent. Other conductivities are scaled, e.g. the water
  conductivity `WATFLOW.FOR:880` (`Con/xConv*tConv`) and the vapor conductivities
  `WATFLOW.FOR:919-922` and `:995`, so the unscaled default branch is the outlier. The
  pinning test uses the Fortran value with the factor.
- **Effect:** at cm and hours, Campbell conductivity is about 4.7e12 times the default
  branch for the same material. With a flux top (`kTopT<0`), a zero-gradient bottom
  (`kBotT==0`, `TEMPER.FOR:108-111`) and `iCampbell=1`, the unpivoted tridiagonal solve
  (`SOLUTE.FOR:949-957`, `BanSol`, called from `TEMPER.FOR:53`) produces Inf and then NaN from
  the first print at `t=6` (node 1). Reproduced on the pinned build with the case
  `reference/heat_fortran/cases/heat_flux_top_zero_bot_campbell`; the producer refuses it
  (`refusal.json` in that case directory; no fixture written). Removing only the factor
  in a scratch build removes the NaN. Each of these also removes the NaN, one at a time:
  `iCampbell=0`, `kBotT=1`, `kTopT=1`. Campbell with a Dirichlet bottom and a flux top
  stays finite (`heat_flux_top_dir_bot_campbell`).
- **Port:** `heat/capacity.rs` (`campbell_conductivity`, the factor kept as written).
- **Pinning test:** `heat::capacity::tests::source_defect_sd006_campbell_scale_applies_xconv_tconv_cubed`.
  Expected `0.205 * 100 * 3600^3 = 9.56448e11` (the test asserts this at `th=0`, `clay=0.25`,
  `xConv=100`, `tConv=1/3600`). Without the factor it returns `0.205`.
- **Status:** reproduced; not reported upstream.
- **Modern HYDRUS:**
  - **Version:** untested
  - **Date:** untested
  - **Verdict:** untested
  - **Evidence:** untested

### SD-007 — `Evapor` passes model-unit time into the day number

- **Source:** `TIME.FOR:981` (`Evapor`): `DayNo=mod(sngl(t),365.)`, and `:1006`
  (also `:989`): `HourNo=24.*mod(DayNo,1.)`. `t` is the model time in model time units
  (`double precision`, hours for `TUnit="hours"`). `SetMeteo` converts first:
  `DayNo=sngl(tAtm)/TTConv` (`TIME.FOR:498`, `TTConv=24*60*60*tConv`, `:481`), then
  `DayNo=mod(DayNo,365.)` (`:535`) and `HourNo=24.*mod(DayNo,1.)` (`:557`).
  `SetDayMet` also treats its `tAtm` as a day number (`:1432` "Current DOY", `:1468`).
- **Expected:** `DayNo` in days, as at every other site: `DayNo=mod(sngl(t)/TTConv,365.)`
  (hence `HourNo` in hours of the day). The other `DayNo`/`HourNo` sites (`:498`, `:535`,
  `:557`, `:1468`, `:1485`) were checked; `Evapor` is the only one that skips the conversion.
- **Effect:** with `tConv=1/3600`, `DayNo` is the model time in hours (up to 240 in the
  met energy-balance case), so `RadGlobal` (`:681`, `:685`) gets a wrong day number and
  `HourNo=24*mod(DayNo,1)` is 24 times the fractional hour, so the hourly radiation
  distribution (`:1007`) is wrong. It reaches the `iRadiation.ne.2` radiation block under
  `lEnBal` (`HYDRUS.FOR:408`). With `tConv=1/86400` (days) the two agree.
- **Port:** `meteo/energy.rs` (the `Evapor` port; added by the G20 port), the conversion
  omitted as written.
- **Pinning test:** `meteo::energy::tests::source_defect_sd007_evapor_day_number_uses_model_time`
  (added by the G20 port, task 34.3.1). It asserts that, for `t` in hours, `DayNo` equals
  `mod(sngl(t),365.)` and not `mod(t/24,365.)`.
- **Status:** reproduced by reading the source; not yet reproduced on the pinned build
  (the energy-balance case does so); not reported upstream.
- **Modern HYDRUS:**
  - **Version:** untested
  - **Date:** untested
  - **Verdict:** untested
  - **Evidence:** untested

## Probe procedure

To determine whether a source defect persists or has been resolved in modern or closed-source HYDRUS builds:

1. **Paired probe decks:** Each register entry is probed using two input deck pairs:
   - **Defect pair:** Varies only the parameter that correct code would read and the defect ignores. On pinned Fortran (defect present), both runs yield identical output.
   - **Control pair:** Varies a parameter that every version reads at the same site, verifying that the output file and variable respond to changes. On any working solver, runs yield different outputs.
2. **Execution:** Run the probe decks on the target HYDRUS build and collect output files (e.g. `NOD_INF.OUT` or `OBS_NODE.OUT`).
3. **Automated comparison:** Run `python3 tools/compare_defect_probe.py --manifest <path> --outputs <dir>`:
   - Defect pair values are compared for exact match (`identical`).
   - Control pair values are compared against a relative threshold (`different`).
4. **Verdicts:**
   - `defect present`: Defect pair is identical and control pair differs.
   - `defect fixed`: Both defect pair and control pair differ.
   - `inconclusive`: Control pair is identical (test lacked sensitivity), or outputs are missing/unparsable.
5. **Register update:** Record the build version, date, verdict, and evidence path in the entry's **Modern HYDRUS** field.

## Not defects

- **Freundlich exponent `fExp` has no temperature factor.** The `TDep` factor
  is commented out at every site (`SOLUTE.FOR:328,461,543,1377,1382,1408,1413,1684,1932`),
  so this is consistent and treated as intended.

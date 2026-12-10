# M10 Legacy Deck Parser (`hydrus-core::deck`) & CLI Contract (`hydrus-cli`)

Status: **design contract, 2026-12-10** (task 35.1.2, goal G30).
Governing plan: [EXECUTION_PLAN_35.md](../EXECUTION_PLAN_35.md) (D-2, D-3; downstream tasks `35.3.1`, `35.4.1`, `35.5.1`).
Relevant ADRs: [ADR 0010](../../docs/decisions/0010-preserve-source-operation-order-and-precision.md), [ADR 0011](../../docs/decisions/0011-add-dependencies-only-by-approved-plan-amendment.md), [ADR 0021](../../docs/decisions/0021-couple-heat-transport-one-way-after-the-accepted-water-step-and-reject-unsupported-heat-configurations.md).

This contract audits the four legacy HYDRUS-1D input files in `src_reference/` and existing M4/M6 decks under `reference/`, defines the filesystem-free `&str` parser API in `hydrus-core::deck`, specifies the zero-dependency `crates/hydrus-cli` binary interface, deterministic JSON summary schema, optional text tables, and fixes the typed rejection matrix for unsupported flags.

---

## 1. Legacy Deck Format Audit

### 1.1 Committed Deck Inventory & Observed Variations

Across `reference/` (excluding M5 solute cases under `reference/fortran_reference/solute/`), 34 non-solute decks exist on disk:

| Family | Count | Files present | Key variations observed |
|---|---:|---|---|
| `reference/fortran_reference/smoke/` | 1 | `SELECTOR.IN`, `PROFILE.DAT`, `ATMOSPH.IN` | Water-only M4 (`lWat=t lChem=f lTemp=f`); `TUnit=days`; `PROFILE.DAT` counts line has trailing column labels (`2 0 0 1 x h Mat Lay Beta Axz Bxz Dxz`); `PROFILE.DAT` node rows have **9** columns (no `Temp`); `ATMOSPH.IN` has **9** columns (`RootDepth` trailing column ignored when `iRootIn != 0`). |
| `reference/heat_fortran/cases/` | 5 | `SELECTOR.IN`, `PROFILE.DAT` | `lWat=t lChem=f lTemp=t`; `TUnit=hours`; `iCampbell` `0` or `1`; `kTopT`/`kBotT` in `{1, -1, 0}`; `TopInf=f BotInf=f AtmBC=f`; `PROFILE.DAT` node rows have **10** columns (includes `Temp`). |
| `reference/vapor_fortran/cases/` (non-met) | 26 | `SELECTOR.IN`, `PROFILE.DAT` | `lWat=t lChem=f lTemp=t lVapor=f/t`; `KodTop` `1` or `-1`; `FreeD=t` (`KodBot=-5`), `KodBot=1`, or `KodBot=-1` (when both `TopInf=f KodTop=-1` or `!BotInf && KodBot=-1 && !FreeD`, the `rTop rBot rRoot` record is present: 46-line vs 44-line `SELECTOR.IN`). |
| `reference/vapor_fortran/cases/` (met / enbal) | 2 | `SELECTOR.IN`, `PROFILE.DAT`, `ATMOSPH.IN`, `Meteo.in` | `lMeteo=t lVapor=t AtmBC=t TopInf=t KodTop=-4`; `ATMOSPH.IN` has **11** columns; `Meteo.in` has `lEnBal=f` (`vapor_met_bare_soil_on`) or `lEnBal=t` (`vapor_met_enbal_bare_soil_on`). |

Note on `vapor_met.rs` (`crates/hydrus-core/tests/support/vapor_met.rs`): that test helper hardcodes `f.len() == 10` (`:339`), `n == 41` (`:346`), `v.len() != 11` (`:369`), and `X_CONV=100.0`/`T_CONV=1.0/3600.0`. `hydrus-core::deck` must NOT inherit those test-harness shortcuts; it must implement the general `INPUT.FOR` / `TIME.FOR` rules below.

Note on `solute_fortran_compat/deck_reader.rs`: that module is `pub(crate)`, unconditionally skips to `BLOCK D` (`:641`), reads `CASE.json` (`:1049`), parses `PROFILE.DAT` `NumNP ii NS` with `parse_tokens::<usize>` (`:873`, which rejects trailing column-label text as in `smoke/PROFILE.DAT`), and skips `TempIn`/`RootIn`/`SinkIn`. `solute_fortran_compat/deck_reader.rs` stays untouched for M5 solute (D-3); `hydrus-core::deck` is a separate clean public module.

### 1.2 Global Fortran Read Rules (`INPUT.FOR`)

1. **File version (`iGetFileVersion`, `INPUT.FOR:1498-1538`):** If line 1 begins with `Pcp_File_Version=`, parse the integer `iVer` (`0..=4`) and advance; otherwise `iVer = 0` and rewind to line 1.
2. **List-directed `read(unit,*)` semantics:** Tokens on a record are separated by whitespace and/or commas (`meteo/config.rs:58-63`). A data line may carry trailing tokens/comments beyond the variables read on that line (e.g. `smoke/PROFILE.DAT` line 4, `smoke/ATMOSPH.IN` line 10); the parser consumes the required prefix tokens in order and ignores trailing tokens on the same line, except multi-line arrays (`TPrint(1..MPL)` at `INPUT.FOR:892`, observation node list at `INPUT.FOR:361`) which consume across subsequent lines until `N` values are collected.
3. **Boolean parsing:** Fortran list-directed logicals accept `t`, `true`, `.true.`, `f`, `false`, `.false.` (case-insensitive; `meteo/config.rs:81-93` also checks leading `.t`/`.f`; legacy decks use `t`/`f`). Only valid Fortran logicals (plus `"1"`/`"0"` if encountered? Keep strict Fortran logicals `t`/`f`/`true`/`false`/`.true.`/`.false.` to avoid silent numeric-to-bool confusion, matching `INPUT.FOR` list-directed `logical`).
4. **Master initialization order (`HYDRUS.FOR:123-350`):**
   - `Init` (`INPUT.FOR:1560-1721`) sets defaults: `CosAlf=1.0`, `NTab=100`, `iDualPor=0`, `iRootIn=-1`, `iEnhanc=1`, `iCrop=0`, `iSunSh=0`, `iRelHum=0`, `lVaporOut=true`, `lExtrap=true`, `lDensity=false`, `lCentrif=false`, `TauW=0.0`.
   - `BasInf` reads `SELECTOR.IN` Blocks A & B (flow control & BCs).
   - `NodInf` reads `PROFILE.DAT`.
   - `MatIn` continues `SELECTOR.IN` (hydraulic model, `hTab1/hTabN`, material rows).
   - `TmIn` continues `SELECTOR.IN` (Block C time control & `TPrint`) AND, if `TopInF || BotInF || AtmBC`, reads the `ATMOSPH.IN` header (`MaxAL`, flags, `hCritS`).
   - `MeteoIn` (if `lMeteo`) reads `Meteo.in` header (`MeteoConfig`).
   - `RootIn` (if `lRoot`), `TempIn` (if `lTemp`), `ChemIn` (if `lChem`), `SinkIn` (if `SinkF`) continue `SELECTOR.IN` in that exact order (`HYDRUS.FOR:256-349`).

### 1.3 `SELECTOR.IN` Format Specification (`INPUT.FOR:3-204, 536-728, 866-930, 1070-1460`)

1. **Header & `BasInf` (`INPUT.FOR:21-164`):**
   - Version line (`iVer`), Block A banner line (skipped), 1 header line (skipped), 2 title lines (`Hed` = line 1, plus description line; `INPUT.FOR:24` reads 1 `Hed` line, wait: in `v4` GUI decks there are 2 lines before `LUnit TUnit MUnit`! Let's anchor accurately: `INPUT.FOR:22-25` skips 2 lines (`BLOCK A` + blank/comment), reads `Hed` (`(a)`), skips 1 line (`LUnit TUnit MUnit` header), then reads 3 `(a)` lines: `LUnit`, `TUnit`, `MUnit`. Wait: if an arbitrary deck has 2 description lines before `LUnit TUnit MUnit` as in `vapor_met_bare_soil_on/SELECTOR.IN:3-4` — notice line 2 is `*** BLOCK A...`, line 3 is description 1, line 4 is description 2, line 5 is `LUnit TUnit MUnit`! In Fortran `INPUT.FOR:22-25`: line 22 `read(30,*)` reads line 2 (`*** BLOCK A`), line 23 `read(30,*)` reads line 3, line 24 `read(30,'(a)') Hed` reads line 4, line 25 `read(30,*)` reads line 5 (`LUnit TUnit MUnit`)! Then lines 26-28 read lines 6, 7, 8 (`cm`, `hours`, `kg`).).
   - **Unit conversion (`Conversion`, `INPUT.FOR:182-204`):**
     - `x_conv`: `"cm"` -> `100.0`, `"mm"` -> `1000.0`, else (`"m"` etc.) `1.0`.
     - `t_conv`: `"min"` -> `1.0/60.0`, `"hours"` -> `1.0/3600.0`, `"days"` -> `1.0/86400.0`, `"years"` -> `1.0/(86400.0*365.0)`, else (`"s"` etc.) `1.0`.
     - Note `BasInf` stores `LUnit` trimmed for comparison; Fortran compares `character*5` (`"cm  "`, `"min "`, `"hours"`, `"days"`, `"years"`), which equals trimmed string equality.
   - **Logical flags line 1 (`INPUT.FOR:31-32`):** Skip 1 header line, read 10 booleans: `lWat`, `lChem`, `lTemp`, `SinkF`, `lRoot`, `ShortO`, `lWDep`, `lScreen`, `AtmBC`, `lEquil`.
   - **Logical flags line 2 (`INPUT.FOR:33-40`):**
     - If `iVer == 3`: skip 1 header line, read 4 booleans (`lSnow`, dummy, dummy, dummy).
     - If `iVer == 4`: skip 1 header line, read 6 booleans (`lSnow`, `lHP1`/dummy, `lMeteo`, `lVapor`, `lActRSU`, `lFlux`).
     - Side effect (`INPUT.FOR:40`): `if (lSnow && !lTemp) { lSnow = false; }`.
   - **Mesh/material counts & gravity (`INPUT.FOR:41-46, 150-154`):** Skip 1 header line, read `NMat`, `NLay`, `CosAlf`.
     - If `CosAlf > 1.0`, `lCentrif = true` and `CosAlf = CosAlf*CosAlf / (9.80665 * xConv / tConv / tConv)`; else `lCentrif = false`.
   - **Block B (`INPUT.FOR:47-115`):**
     - Skip 2 lines (`*** BLOCK B` banner + `MaxIt TolTh TolH` header), read `MaxIt`, `TolTh`, `TolH`.
     - Skip 1 header, read `TopInF`, `WLayer`, `KodTop`, `lInitW`. If `KodTop == 0`, `lVarBC = true`.
     - Skip 1 header: if `iVer <= 3` read `BotInF, qGWLF, FreeD, SeepF, KodBot, [qDrain]` (`hSeep = 0.0`); if `iVer >= 4` read `BotInF, qGWLF, FreeD, SeepF, KodBot, qDrain, hSeep`.
     - Conditional `rTop, rBot, rRoot` (`INPUT.FOR:63-72`): read (skip 1 header + 1 data line) iff `(!TopInF && KodTop == -1) || (!BotInF && KodBot == -1 && !qGWLF && !FreeD && !SeepF && !qDrain)`. Always set `rRoot = rRoot.abs()`.
     - Conditional `GWL0L, Aqh, Bqh` (`INPUT.FOR:73-76`): read (skip 1 header + 1 data line) iff `qGWLF`.
     - Conditional `qDrain` (`INPUT.FOR:77-98`): if `qDrain`, skip 1 + read `iPosDr`, skip 1 + read `zBotDr, rSpacing, Entres`, skip 1 + read `1..7` drain parameters depending on `iPosDr in 1..=5`.
     - **Boundary code normalization (`INPUT.FOR:100-115`):**
       - `hCritA = -1.0e10_f32` (default before `ATMOSPH.IN` overrides it).
       - `if TopInF { KodTop = if KodTop >= 0 { 3 } else { -3 }; }` (Fortran `isign(3, KodTop)`).
       - `if BotInF { KodBot = if KodBot >= 0 { 3 } else { -3 }; }`.
       - `if AtmBC && KodTop < 0 { hCritS = 0.0; KodTop = -4; }`.
       - `if WLayer { KodTop = -KodTop.abs(); }`.
       - `if qGWLF { KodBot = -7; }`, `if FreeD { KodBot = -5; }`, `if SeepF { KodBot = -2; }`.
       - Save `kTOld = KodTop`, `kBOld = KodBot`.

2. **`MatIn` (`INPUT.FOR:548-681`):**
   - Skip 1 header, read `hTab1, hTabN`.
   - Skip 1 header, read `iModel, iHyst`.
   - If `iModel < 9` (`nTabMod = 10` in `Init` at `:1685`; `MatIn:569` tests `iModel < nTabMod`):
     - `h1 = -hTab1.abs().min(hTabN.abs())`, `hN = -hTab1.abs().max(hTabN.abs())`.
     - `lTable = !((h1 > -0.00001 && hN > -0.00001) || h1 == hN)`.
     - If `!lTable`, reset `h1 = -0.0001 * xConv`, `hN = -100.0 * xConv` (`INPUT.FOR:573-578`).
   - If `iHyst > 0`, skip 1 header and read `iKappa` (`INPUT.FOR:583-588`), else `iKappa = -1`.
   - Parameter columns per material row (`INPUT.FOR:611-667`), after skipping 1 header line:
     - `iHyst == 0`:
       - `iModel in {0, 2, 3, 4}` -> `6` params (`thr, ths, Alfa, n, Ks, l`).
       - `iModel == 1` -> `10` params (`thr, ths, Alfa, n, Ks, l, Qm, Qa, Qk, Kk`).
       - `iModel == 5` -> `9` params (`thr, ths, Alfa, n, Ks, l, W2, Alfa2, n2`).
       - `iModel == 6` -> `9` params (`thr, ths, Alfa, n, Ks, l, QrIm, QsIm, Omega`), and **mutates** `iModel = 0`, `iDualPor = 1` (`INPUT.FOR:617-620`).
       - `iModel == 7` -> `11` params (`thr, ths, Alfa, n, Ks, l, QrIm, QsIm, Alfa2, n2, Omega`), and **mutates** `iModel = 0`, `iDualPor = 2` (`INPUT.FOR:621-624`).
       - `iModel == 8` -> dual-permeability (Fortran stops at `:562-568`; must reject cleanly).
       - `iModel == 9` (or `nTabMod = 10`) -> `3` params (`Qr, Qs, Ks`, external `Mater.in` table).
     - `iHyst > 0` (`INPUT.FOR:647-667`): `10` params (`ParD(1..7), QsW, AlfaW, KsW`).

3. **Block C `TmIn` (`INPUT.FOR:878-893, 922`):**
   - Skip 2 lines (`*** BLOCK C` banner + `dt dtMin...` header), read `dt, dtMin, dtMax, dMul, dMul2, itMin, itMax, MPL`.
   - Skip 1 header, read `tInit, tMax`.
   - If `iVer > 2`: skip 1 header, read `lPrintD, nPrStep, tPrintInt, lEnter`.
   - Skip 1 header (`TPrint(1...MPL)`), read `MPL` `f64` values across one or more lines; append `tMax` as `TPrint(MPL + 1)` (`INPUT.FOR:922`).

4. **Conditional trailing sections of `SELECTOR.IN` (`HYDRUS.FOR:256-349`):**
   - **`RootIn` (only if `lRoot`, `INPUT.FOR:1139-1201`):**
     - Skip 1 banner; if `iVer == 4`, skip 1 + read `iRootIn`; if `iRootIn == 1`, skip 1 + read `nGrowth`, skip 1 + read `nGrowth` pairs `(t, xRoot)`; if `iVer < 4 || iRootIn == 2`, sets `iRootIn = 2`, skip 1 + read `iRFak, tRMin, tRMed, tRHarv, xRMin, xRMed, xRMax[, tRPeriod]`.
   - **`TempIn` (only if `lTemp`, `INPUT.FOR:1205-1252`):**
     - Skip 2 lines (banner + `TPar` column header); read `NMat` rows of 9 `f64`/`f32` values (`Beta, Qn, Qo, B1, B2, B3, Cn, Co, Cw`).
     - Skip 1 header; if `iVer <= 2` read `Ampl, tPeriod` (`iCampbell=0`); if `iVer == 3` read `Ampl, tPeriod, iCampbell, SnowMF`; if `iVer >= 4` read `Ampl, tPeriod, iCampbell, SnowMF, lSnowInput` (if `lSnowInput`, skip 2 lines).
     - Skip 1 header; read `kTopT, tT, kBotT, tB` (`tTop = tT` if `!TopInf`, `tBot = tB` if `!BotInf`; `HYDRUS.FOR:268` forces `kTopT = -1` if `lEnBal`).
   - **`ChemIn` (only if `lChem`, `INPUT.FOR:1289-1460`):** Present in M5 solute decks; skipped or parsed only up to rejection when `lChem=true` (see Section 4).
   - **`SinkIn` (only if `SinkF`, `INPUT.FOR:1070-1135`):**
     - Skip 2 lines; read `iMoSink, cRootMax(1..NS), [OmegaC if iVer > 2]`.
     - Skip 1 header; if `iMoSink == 0` (`lMoSink=true`), read `P0, P2H, P2L, P3, r2H, r2L` then skip 1 + read `POptm(1..NMat)` (and negate `P0, P2L, P2H, P3`); else read `P0, P3`.
     - If `lChem`, read `lSolRed` and optional osmotic / active-uptake blocks (`INPUT.FOR:1104-1128`).

### 1.4 `PROFILE.DAT` Format Specification (`INPUT.FOR:208-468`)

1. Optional `Pcp_File_Version=N` line (`INPUT.FOR:223`).
2. Line `n_headers` (`usize`, `INPUT.FOR:224`), followed by `n_headers` skipped title lines (`:225-227`).
3. Counts line (`INPUT.FOR:228`): reads first 3 integers `NumNP, ii, NS` (ignoring any trailing column labels on the line, such as `1 x h Mat Lay Beta Axz Bxz Dxz` in `smoke/PROFILE.DAT`).
4. **Node records (`INPUT.FOR:239-310`):**
   - `PROFILE.DAT` stores nodes **top-first** (`orig_n = 1` at surface `x = 0`, `orig_n = NumNP` at bottom).
   - `NodInf` reverses them into **bottom-first** arrays (`index = NumNP - orig_n` in 0-based Rust; `n = NumNP - n + 1` in 1-based Fortran, `:253`).
   - Columns per row depend on `(lChem, lTemp, lEquil, NS)` (`:242-252`):
     - `!lChem && !lTemp`: **9** tokens (`n, x, h, Mat, Lay, Beta, Ah, AK, ATh`); `TempO = 20.0`.
     - `!lChem && lTemp`: **10** tokens (`..., Temp`).
     - `lChem && lEquil`: `10 + NS` tokens (`..., Temp, Conc(1..NS)`).
     - `lChem && !lEquil`: `10 + 2*NS` tokens (`..., Temp, Conc(1..NS), Sorb(1..NS)`).
   - **Sparse node interpolation (`INPUT.FOR:274-306`):** If intermediate node indices are omitted between consecutive lines (so `orig_n` jumps by > 1), `NodInf` linearly interpolates `hOld, Beta, Ah, AK, ATh, TempO` (and `Conc/Sorb`) by coordinate `x` and propagates `MatNum`/`LayNum` from the upper node. Note: coordinates `x` for intermediate nodes are assumed present or consecutive when not sparse; if `j - n > 0` without pre-populated `x(i)`, Fortran relies on `x(i)` already being non-equal (in practice GUI decks list all `NumNP` rows; if a row is omitted, `hydrus-core::deck` should reject sparse omitted-coordinate rows cleanly or linearly interpolate `x` too—specifying rejection `SparseProfileUnsupported` if rows < `NumNP` keeps geometry deterministic while noting `INPUT.FOR:274`).
   - **Root uptake normalization (`INPUT.FOR:312-323`):** Trapezoidal integral `SBeta` over `Beta[1..NumNP]` (`Beta(1)` bottom node is excluded in Fortran `:317` loop `do 20 i=2,NumNP`, wait: check `:317` vs `root_uptake.rs`: `INPUT.FOR:313-322` integrates `Beta(NumNP)*(x(NumNP)-x(NumNP-1))/2` plus interior nodes `i=2..NumNP-1`, then divides `Beta(2..NumNP)` by `SBeta` if `SBeta > 0`).
5. **Observation nodes (`INPUT.FOR:355-364`):** Read `NObs`; if `NObs > 0`, read `NObs` 1-based top-first node numbers and reverse each to bottom-first (`num_np - node`).

### 1.5 `ATMOSPH.IN` Format Specification (`INPUT.FOR:894-919`, `TIME.FOR:59-109`)

Only read when `TopInF || BotInF || AtmBC` (`HYDRUS.FOR:179`, `INPUT.FOR:894`).

1. **Header (`TmIn`, `INPUT.FOR:895-918`):**
   - Optional `Pcp_File_Version=iVerA`.
   - Skip 2 lines (`*** BLOCK I` banner + `MaxAL` header), read `MaxAL`.
   - If `iVerA == 4`: skip 1 header, read 5 booleans `lDayVar, lSinPrec, lLAI, lBCCycles, lInterc`.
     - If `lLAI`: skip 1 header, read `rExtinct`.
     - If `lBCCycles`: skip 1 header, read `nCycles`.
     - If `lInterc`: skip 1 header, read `aInterc`.
   - Skip 1 header, read `hCritS`.
   - Skip 1 column-header line (`tAtm Prec rSoil rRoot ...`).
2. **Records (`SetBC`, `TIME.FOR:73-100`):**
   - Each record line until a line starting with `end` (case-insensitive trim):
     - Prefix columns read depend on `(lTemp, lChem, NS, iRootIn)`:
       - `!lTemp && !lChem`: **8** tokens (`tAtm, Prec, rSoil, rRoot, hCritA, rB, hB, hT`).
       - `lTemp && !lChem`: **11** tokens (`..., tTop, tBot, Ampl`).
       - `lChem`: `11 + 2*NS` tokens (`..., (cT(j), cB(j), j=1..NS)`).
       - Plus `+1` token (`xRoot`) if `iRootIn == 0`.
     - Trailing tokens on a line (e.g. `RootDepth` in `smoke/ATMOSPH.IN`) are ignored.
   - Sign conventions (`TIME.FOR:120-148`): `hCritA = -hCA.abs()`; `rRoot = rR.abs()`; when `!lMeteo && !lVarBC`, `rTop = rSoil.abs() - Prec.abs()`; when `lMeteo`, `rTop = -Prec.abs()` (before `SetMeteo` adds `rSoil`).

### 1.6 `Meteo.in` Format Specification (`INPUT.FOR:934-1066`, `TIME.FOR:484-497`)

Only read when `lMeteo == true` (`HYDRUS.FOR:186, 243`).

- **Already implemented & public:** `hydrus_core::meteo::parse_meteo_deck(text: &str, path: &str) -> Result<(MeteoConfig, Vec<MeteoRecord>), MeteoError>` (`crates/hydrus-core/src/meteo/series.rs:118`, `crates/hydrus-core/src/meteo/config.rs:149`).
- `MeteoConfig::parse` validates `Pcp_File_Version >= 4`, `MaxAL`, `iRadiation` (only `1`), `lHargr`, `lEnBal`, `lMetDaily` (only `false`), `Latitude`, `Altitude`, radiation coefficients, `WindHeight`/`TempHeight`, `iCrop` (`0` only; checks `iGrowth <= 1000` if `2`), `iSunSh` (`0` only), `iRelHum` (`0` only), `Albedo` in `[0, 1]`, and bare-soil height check `validate_heights(0.1, wind_height, temp_height)`.
- `parse_records` reads strictly increasing `tAtm_h`, `Rad`, `TMax`, `TMin`, `RHMean`, `Wind_kmd`, `SunHours` until `end` and validates physical bounds.
- `hydrus-core::deck` will **reuse `hydrus_core::meteo::parse_meteo_deck`** directly (no duplicated `Meteo.in` parser).

---

## 2. `hydrus-core::deck` (`&str` Parser API)

### 2.1 Module Layout & Invariants

- Files in `crates/hydrus-core/src/deck/`:
  - `mod.rs` — public structs (`ParsedCaseDeck`, `CaseDeckTexts<'a>`, `DeckError`), `parse_case_decks`, re-exports.
  - `selector.rs` — `parse_selector_in(&str) -> Result<SelectorDeck, DeckError>` (`BasInf` + `MatIn` + `TmIn` + optional `RootIn`/`TempIn`/`ChemIn`-header/`SinkIn`).
  - `profile.rs` — `parse_profile_dat(&str, ProfileParseOptions) -> Result<ProfileDeck, DeckError>`.
  - `atmosph.rs` — `parse_atmosph_in(&str, AtmosphParseOptions) -> Result<AtmosphDeck, DeckError>`.
- `crates/hydrus-core/src/lib.rs` exports `pub mod deck;` (and does **not** import `std::fs` or `std::path`, preserving `public_contract_has_no_filesystem_surface` in `crates/hydrus-core/tests/water_solver.rs:314-318`).
- Zero new external dependencies (uses `std` + existing `crate::meteo` only; ADR 0011).

### 2.2 Public Data Types

```rust
pub struct CaseDeckTexts<'a> {
    pub selector_in: &'a str,
    pub profile_dat: &'a str,
    pub atmosph_in: Option<&'a str>,
    pub meteo_in: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedCaseDeck {
    pub selector: SelectorDeck,
    pub profile: ProfileDeck,
    pub atmosph: Option<AtmosphDeck>,
    pub meteo: Option<(crate::meteo::MeteoConfig, Vec<crate::meteo::MeteoRecord>)>,
}
```

#### `SelectorDeck` (`selector.rs`)
- `file_version: i32`
- `title: String`
- `length_unit: String`, `time_unit: String`, `mass_unit: String`
- `x_conv: f64`, `t_conv: f64` (exact `Conversion` factors)
- `physics: SelectorPhysics`:
  - `l_wat: bool`, `l_chem: bool`, `l_temp: bool`, `sink_f: bool`, `l_root: bool`, `short_o: bool`, `l_w_dep: bool`, `l_screen: bool`, `atm_bc: bool`, `l_equil: bool`
  - `l_snow: bool`, `l_hp1: bool`, `l_meteo: bool`, `l_vapor: bool`, `l_act_rsu: bool`, `l_flux: bool`
- `n_mat: usize`, `n_lay: usize`, `cos_alpha: f64`, `l_centrif: bool`
- `flow: SelectorFlow`:
  - `max_it: usize`, `tol_th: f64`, `tol_h: f64`
  - `top_inf: bool`, `w_layer: bool`, `kod_top: i32`, `l_init_w: bool`, `l_var_bc: bool`
  - `bot_inf: bool`, `q_gwl_f: bool`, `free_d: bool`, `seep_f: bool`, `kod_bot: i32`, `q_drain: bool`, `h_seep: f64`
  - `r_top: f64`, `r_bot: f64`, `r_root: f64`
  - `h_crit_s: f64`, `h_crit_a: f64` (initialized to `-1.0e10`)
  - `gwl0l: f64`, `aqh: f64`, `bqh: f64`
- `materials: SelectorMaterials`:
  - `h_tab1: f64`, `h_tab_n: f64`, `l_table: bool`
  - `i_model: i32` (after `6->0 / 7->0` mapping), `raw_i_model: i32`, `i_hyst: i32`, `i_dual_por: i32`, `i_kappa: i32`
  - `par: Vec<Vec<f64>>` (`n_mat` rows; `6`, `9`, `10`, `11`, or `3` elements per row depending on `raw_i_model`/`i_hyst`)
- `time: SelectorTime`:
  - `dt: f64`, `dt_min: f64`, `dt_max: f64`, `d_mul: f64`, `d_mul2: f64`, `it_min: usize`, `it_max: usize`, `mpl: usize`
  - `t_init: f64`, `t_max: f64`
  - `l_print_d: bool`, `n_pr_step: usize`, `t_print_int: f64`, `l_enter: bool`
  - `t_print: Vec<f64>` (`mpl + 1` elements; last is `t_max`)
- `heat: Option<SelectorHeat>` (populated when `l_temp == true`):
  - `t_par: Vec<[f64; 9]>` (`n_mat` rows)
  - `ampl: f64`, `t_period: f64`, `i_campbell: i32`, `snow_mf: f64`, `l_snow_input: bool`
  - `k_top_t: i32`, `t_top: f64`, `k_bot_t: i32`, `t_bot: f64`
- `sink: Option<SelectorSink>` (parsed when `sink_f == true` & `!l_chem`, storing `i_mo_sink`, `omega_c`, `p0`, `p2h`, `p2l`, `p3`, `r2h`, `r2l`, `p_optm`).

Note: `SelectorDeck` stores `f64` fields parsed with `d`/`D`->`e` exponent normalization and `is_finite()` checks, preserving full deck text precision; callers converting to `f32` kernels (e.g. `MeteoConfig`) preserve source precision as needed.

#### `ProfileDeck` (`profile.rs`)
- `ProfileParseOptions { pub l_chem: bool, pub l_temp: bool, pub l_equil: bool, pub ns: usize }`
- `ProfileDeck` (stored **bottom-first**, index `0` = deepest node, index `num_np - 1` = surface node, matching `Mesh1D` and `WaterState`):
  - `file_version: i32`
  - `num_np: usize`, `ns: usize`
  - `x: Vec<f64>`, `h_old: Vec<f64>`
  - `mat_num: Vec<usize>` (0-based), `lay_num: Vec<usize>` (0-based)
  - `beta: Vec<f64>`, `ah: Vec<f64>`, `ak: Vec<f64>`, `ath: Vec<f64>`
  - `temp_o: Vec<f64>` (`20.0` when `!l_temp && !l_chem`)
  - `n_obs: usize`, `node_obs: Vec<usize>` (0-based bottom-first)

#### `AtmosphDeck` (`atmosph.rs`)
- `AtmosphParseOptions { pub l_temp: bool, pub l_chem: bool, pub ns: usize, pub i_root_in: i32 }`
- `AtmosphRow`: `t_atm: f64`, `prec: f64`, `r_soil: f64`, `r_root: f64`, `h_crit_a: f64`, `r_b: f64`, `h_b: f64`, `h_t: f64`, `t_top: Option<f64>`, `t_bot: Option<f64>`, `ampl: Option<f64>`.
- `AtmosphDeck`:
  - `file_version: i32`
  - `max_al: usize`
  - `l_day_var: bool`, `l_sin_prec: bool`, `l_lai: bool`, `l_bc_cycles: bool`, `l_interc: bool`
  - `r_extinct: Option<f64>`, `n_cycles: Option<usize>`, `a_interc: Option<f64>`
  - `h_crit_s: f64`
  - `rows: Vec<AtmosphRow>`

### 2.3 `DeckError` & `parse_case_decks`

```rust
#[derive(Clone, Debug, PartialEq)]
pub enum DeckError {
    InvalidSyntax { file: &'static str, line: usize, reason: String },
    MissingBlock { file: &'static str, block: &'static str },
    MissingRequiredFile { file: &'static str, reason: &'static str },
    UnsupportedFeature { file: &'static str, field: &'static str, value: String },
    DimensionMismatch { file: &'static str, reason: String },
    Meteo(crate::meteo::MeteoError),
}
```
- `parse_case_decks(texts: CaseDeckTexts<'_>) -> Result<ParsedCaseDeck, DeckError>`:
  1. Parses `SELECTOR.IN`; if `l_chem == true`, stops cleanly with `DeckError::UnsupportedFeature { file: "SELECTOR.IN", field: "lChem", value: "true".into() }` (solute transport uses `solute_fortran_compat::deck_reader` and is out of G30 scope per D-3).
  2. Validates `PROFILE.DAT` with `(l_chem=false, l_temp, l_equil, ns=0)` and checks `mat_num[i] < selector.n_mat` for all nodes.
  3. If `selector.requires_atmosph()` (`top_inf || bot_inf || atm_bc`), requires `texts.atmosph_in.is_some()` (else `MissingRequiredFile { file: "ATMOSPH.IN", .. }`) and parses `ATMOSPH.IN`.
  4. If `selector.physics.l_meteo`, requires `texts.meteo_in.is_some()` (else `MissingRequiredFile { file: "Meteo.in", .. }`) and parses via `crate::meteo::parse_meteo_deck(meteo_text, "Meteo.in").map_err(DeckError::Meteo)`.

---

## 3. `crates/hydrus-cli` Interface, Dispatch & Output Contracts

### 3.1 Package & CLI Invocation (`std::env::args`, zero external deps)

- `crates/hydrus-cli/Cargo.toml`: `hydrus-core = { path = "../hydrus-core" }` ONLY (no `clap`, no `serde_json` direct dependency in `hydrus-cli`; deterministic JSON is serialized via `std::fmt::Write` in `src/output.rs`).
- Binary name: `hydrus-cli`.
- Subcommands & flags:
  - `hydrus-cli run <CASE_DIR> [OPTIONS]`
    - `--json` — emit deterministic JSON summary to stdout (default output format when neither `--profile-table` nor `--tlevel-table` is given, or combined via `--json-out <PATH>` if writing files—wait: keep stdout clean: `--format json|text` OR default `--json` with optional `--profile-table` / `--tlevel-table`? Better: `--json` (default if no table flag is passed; emits JSON summary on stdout), `--profile-table` (prints profile table to stdout; if combined with `--json`, `--json-out <PATH>` or `--out-dir <DIR>` writes files? Let's make it crisp and composable):
      - Default (`hydrus-cli run <CASE_DIR>`): prints deterministic JSON summary to stdout.
      - `--json` (explicit, same as default when no `--format` override; `--no-json` suppresses stdout JSON when only text tables are wanted).
      - `--profile-table` — emits final (and print-time) nodal profile text table to stdout (after JSON only if `--no-json` is not set; recommended in tests with `--no-json --profile-table` or `--out-dir <DIR>`).
      - `--tlevel-table` — emits accepted-step / print-time time-level text table to stdout.
      - `--out-dir <DIR>` — writes `summary.json`, plus `profile.txt` (if `--profile-table`) and `t_level.txt` (if `--tlevel-table`), leaving stdout clean (or printing `summary.json` path).
      - `--timestep-mode <adaptive|fixed>` — default `adaptive` (`TmCont` / `VaporTimestepController` using Block C `dt, dtMin, dtMax, dMul, dMul2, itMin, itMax`, capping `dtMax` by pass-2 `dtMaxT` when `lEnBal=t`); `fixed` uses initial `dt` clipped to `TPrint` and forcing events.
      - `--max-steps <N>` — optional step cap for smoke/debug runs.
  - `hydrus-cli --help` / `-h` — prints usage to stdout, exits `0`.
  - `hydrus-cli --version` / `-V` — prints `hydrus-cli <pkg_version>`, exits `0`.
- **Exit codes:**
  - `0`: simulation completed cleanly.
  - `2`: CLI argument/usage error.
  - `3`: filesystem I/O error reading `<CASE_DIR>` or writing `--out-dir`.
  - `4`: deck parse / schema validation error (`DeckError` / `MeteoError`).
  - `5`: unsupported physics / flag / boundary combination (typed rejection from `hydrus-core` or CLI preflight).
  - `6`: solver runtime failure (`NonConverged`, `EnergyBalanceWaterRetryUnsupported`, etc.).

### 3.2 Runner Dispatch (`crates/hydrus-cli/src/runner.rs`)

Case directory files read by `hydrus-cli`: `SELECTOR.IN`, `PROFILE.DAT`, plus `ATMOSPH.IN` (when `top_inf || bot_inf || atm_bc`) and `Meteo.in` (when `l_meteo`). Filename lookup uses canonical HYDRUS casing (`SELECTOR.IN`, `PROFILE.DAT`, `ATMOSPH.IN`, `Meteo.in`) with case-insensitive fallback (`Selector.in`, `Profile.dat`, `Atmosph.in`, `METEO.IN`) if needed on Linux.

1. **Common hydraulic & mesh setup:**
   - Validate `n_mat == 1` (`WaterProductConfig::new(i_model, 1)`), `i_model == 0`, `i_hyst == 0`, `i_dual_por == 0`, `cos_alpha` valid, `ah == 1 && ak == 1 && ath == 1` for all nodes (or reject scaled heterogeneity if not yet supported in `Mesh1D`).
   - Build `VanGenuchtenModel` from `par[0][0..5]`, `HydraulicTables` (`100` entries over `[h_tab_n, h_tab1]` when `l_table`, or `[-100*x_conv, -0.0001*x_conv]`) with analytic fallback outside the table span (`SpanModel`, matching `vapor_met.rs:190-216`), and `Mesh1D`.
   - Map `LowerBoundaryMode`:
     - `kod_bot == 1` (or `bot_inf && kod_bot == 3`) -> `LowerBoundaryMode::FixedHead` (with initial/event `h_bot` and `BoundaryRow { lower: 0.0, diagonal: 1.0, upper: 0.0, rhs: h_bot }`).
     - `kod_bot == -1` (or `bot_inf && kod_bot == -3`) -> `LowerBoundaryMode::PrescribedFlux { flux: r_bot }`.
     - `free_d` (`kod_bot == -5`) -> `LowerBoundaryMode::FreeDrainage`.
     - `seep_f` (`kod_bot == -2`) -> `LowerBoundaryMode::Unsupported(UnsupportedLowerBoundaryMode::SeepageFace)`.
     - `q_gwl_f` (`kod_bot == -7`) -> `LowerBoundaryMode::Unsupported(UnsupportedLowerBoundaryMode::WaterTable)`.
2. **Mode A — M4 Water-only (`l_wat && !l_temp && !l_chem`):**
   - If `atm_bc`: builds `ForcingSchedule` from `ATMOSPH.IN` (`precipitation = Prec.abs()`, `evaporation = rSoil.abs()`, `h_crit_a = -hCritA.abs()`) and calls `advance_atmospheric_step`.
   - Else (`!atm_bc`): calls `advance_water_step` with `UpperBoundary::Head` (`kod_top > 0`, `head = profile.h_old[n-1]`) or `UpperBoundary::Flux` (`kod_top < 0`, `flux = -r_top`, noting sign: `INPUT.FOR` positive `rTop` is outward/evaporation or wait — verify `rTop` sign in `WATFLOW.FOR`: in `vapor_closed_flux_off` / `vapor_flux_known_off`, `r_top = -1.0e-4` means downward infiltration flux into soil = `-r_top = +1.0e-4`; verify exact sign against `vapor_fortran_parity.rs` during `35.4.1`).
3. **Mode B — M6 Heat-only or Heat+Vapor, non-Met (`l_wat && l_temp && !l_meteo && !l_chem`):**
   - Build `HeatConfig::new(...)` and `TempMaterial::from_tpar(...)`.
   - If `!l_vapor`: dispatch `HeatWaterDriver::new` + `step` (accepts fixed/flux water BCs; rejects `atm_bc` with `CliError::UnsupportedCombination`).
   - If `l_vapor`: dispatch `VaporWaterHeatDriver::new` + `step` (covers all 26 non-met cases in `reference/vapor_fortran/cases/`).
4. **Mode C — M6 Met+Vapor / Energy Balance (`l_wat && l_temp && l_meteo && l_vapor && !l_chem`):**
   - Build `MetForcing::new(&meteo_config, &meteo_records, &atm_records, x_conv, t_conv)` and `ForcingSchedule`.
   - If `!meteo_config.l_en_bal`: dispatch `VaporWaterHeatDriver::step_atmospheric`.
   - If `meteo_config.l_en_bal`: build `HeatConfig::new_energy_balance(...)` and `EnergyBalanceInput`, dispatch `VaporWaterHeatDriver::step_atmospheric_energy_balance`.

### 3.3 Deterministic JSON Summary Schema (`hydrus-cli-summary-v1`)

All object keys are emitted in fixed alphabetical/schema order; all floats are finite (non-finite internal state fails before output with exit code `6`) formatted deterministically (`{val:.12e}` or `{val}` via standard Rust `f64` Ryu formatting which is lossless and deterministic across platforms):

```json
{
  "schema_version": "hydrus-cli-summary-v1",
  "mode": "water_only | heat_only | vapor_coupled | vapor_met | vapor_met_enbal",
  "units": { "length": "cm", "time": "hours", "mass": "kg", "x_conv": 100.0, "t_conv": 0.0002777777777777778 },
  "domain": { "node_count": 41, "material_count": 1, "z_bottom": -40.0, "z_top": 0.0 },
  "time": { "t_init": 0.0, "t_max": 240.0, "final_time": 240.0, "timestep_mode": "adaptive", "accepted_steps": 2400, "cumulative_iterations": 4800, "retries": 0 },
  "balance": { "cumulative_storage_change": 0.0, "cumulative_boundary_flux": 0.0, "cumulative_sink": 0.0, "final_absolute_residual": 0.0, "final_normalized_residual": 0.0 },
  "final_state": { "head_min": -100.0, "head_max": -100.0, "theta_min": 0.14, "theta_max": 0.14, "temp_min_c": 15.0, "temp_max_c": 25.0 },
  "print_times": [
    {
      "time": 24.0,
      "top_head": -100.0,
      "bottom_head": -100.0,
      "top_theta": 0.14,
      "bottom_theta": 0.14,
      "top_temp_c": 25.0,
      "bottom_temp_c": 15.0,
      "v_top": 0.0,
      "v_bot": 0.0
    }
  ],
  "energy_balance": null
}
```
When `mode == "vapor_met_enbal"`, `energy_balance` is `{ "last_rns": ..., "last_rnl": ..., "last_rn": ..., "last_sens_flux": ..., "last_lat_evap": ..., "last_heat_fl": ..., "last_balance": ... }`; otherwise `null`. For `mode == "water_only"`, `temp_min_c`, `temp_max_c`, `top_temp_c`, `bottom_temp_c` are `null`.

### 3.4 Optional Text Tables

- **`--profile-table`** (`NOD_INF.OUT`-style, top-first node index `1..=NumNP`, fixed precision columns):
  ```text
  # PROFILE TABLE (final t = <time> <time_unit>)
  Node        Depth            h        theta         Temp       v_total
     1       0.0000  -1.0000e+02     0.140000      25.0000    0.0000e+00
  ```
- **`--tlevel-table`** (`T_LEVEL.OUT`-style, one row per `TPrint` checkpoint):
  ```text
  # T_LEVEL TABLE
          Time        dt  Iter  KodTop       hTop        vTop        vBot    StorageChg
       24.0000  0.100000     2      -4  -1.000e+02  0.0000e+00  0.0000e+00    0.0000e+00
  ```

---

## 4. Typed Rejection Matrix & Acceptance Mapping

### 4.1 Typed Rejection Matrix (D-2, D-3, ADR 0021)

Every unsupported flag or configuration fails explicitly with a typed error (never silent fallback or ignoring a flag). `hydrus-core::deck` parses `iModel`, `iHyst`, `iDualPor`, and `iKappa` so G29/G35 can reuse the deck parser later, while the CLI/solver preflight rejects them until G29/G35 land.

| Deck flag / condition | Scope status | Raising layer | Typed error variant |
|---|---|---|---|
| `lWat = f` | Rejected | CLI / runner preflight | `CliError::UnsupportedFlag { file: "SELECTOR.IN", field: "lWat", value: "false" }` |
| `lChem = t` | Deferred (M5 solute stays separate) | `hydrus-core::deck` | `DeckError::UnsupportedFeature { file: "SELECTOR.IN", field: "lChem", value: "true" }` |
| `lSnow = t` (with `lTemp = t`) | Rejected | CLI / runner preflight | `CliError::UnsupportedFlag { file: "SELECTOR.IN", field: "lSnow", value: "true" }` |
| `lWDep = t` | Rejected | `HeatConfig` / CLI | `HeatConfigError::TemperatureDependentWaterNotSupported { value: true }` |
| `lRoot = t` or `SinkF = t` | Rejected in M10 groundwork (unless root input provided via future flag) | `hydrus-core::deck` / CLI | `CliError::UnsupportedFlag { field: "lRoot" | "SinkF", .. }` |
| `NMat > 1` | Rejected (`WaterProductConfig` / `HeatConfig`) | `WaterProductConfig::new` / `HeatConfig::new` | `WaterStepError::UnsupportedConfiguration { name: "domain_count" }` / `HeatConfigError::DomainCountNotSupported` |
| `CosAlf > 1.0` (`lCentrif = t`) | Rejected | `VaporConfig::new` / CLI | `VaporError::UnsupportedBoolean { name: "centrifugal", value: true }` / `CliError::UnsupportedFlag` |
| `WLayer = t` | Rejected | CLI / `VaporAtmosphericCoupling` | `CliError::UnsupportedFlag { field: "WLayer", value: "true" }` |
| `KodTop == 0` (`lVarBC = t`) | Rejected | CLI / `deck` | `CliError::UnsupportedFlag { field: "KodTop", value: "0" }` |
| `qGWLF = t` (`KodBot = -7`) | Rejected | `LowerBoundaryMode::prepare` | `WaterStepError::UnsupportedLowerBoundary { mode: "water_table" }` |
| `SeepF = t` (`KodBot = -2`) | Rejected | `LowerBoundaryMode::prepare` | `WaterStepError::UnsupportedLowerBoundary { mode: "seepage_face" }` |
| `qDrain = t` | Rejected | CLI preflight | `CliError::UnsupportedFlag { field: "DrainF", value: "true" }` |
| `iModel = 8` (dual permeability) | Rejected (ADR 0021 / D-4) | `hydrus-core::deck` (`MatIn`) | `DeckError::UnsupportedFeature { file: "SELECTOR.IN", field: "iModel", value: "8" }` |
| `iModel != 0` (`1..=5, 9`) | Rejected (until respective M7/M8/model support) | `HydraulicModelSelector::from_i32` / `HeatConfig` | `HydraulicError::UnsupportedSelector { selector }` / `HeatConfigError::HydraulicModelNotSupported` |
| `iDualPor != 0` (`iModel = 6, 7`) | Rejected until G35 lands | `HeatConfig` / CLI preflight | `HeatConfigError::DualPorosityNotSupported { value }` / `CliError::UnsupportedFlag` |
| `iHyst != 0` (`1, 2, 3`) | Rejected until G29 lands | `VaporConfig` / CLI preflight | `VaporError::UnsupportedInteger { name: "hysteresis", value }` / `CliError::UnsupportedFlag` |
| `iCampbell != 0` (when `lVapor = t`) | Rejected | `HeatConfig::new` | `HeatConfigError::VaporSelectionNotSupported { name: "iCampbell" }` |
| `iCampbell` outside `0..=1` | Rejected | CLI / `deck` | `DeckError::UnsupportedFeature { file: "SELECTOR.IN", field: "iCampbell", .. }` |
| `kTopT == 0` or `kTopT < -1` (`lVapor=t`) | Rejected | `HeatConfig::new` | `HeatConfigError::TopBoundaryKindNotSupported` / `VaporSelectionNotSupported` |
| `tPeriod > 0.0` | Rejected | `HeatConfig::new` | `HeatConfigError::SinusoidalTopNotSupported { t_period }` |
| `lDayVar`, `lSinPrec`, `lLAI`, `lBCCycles`, `lInterc` (`true` in `ATMOSPH.IN`) | Rejected | CLI / `deck` | `DeckError::UnsupportedFeature { file: "ATMOSPH.IN", field: ..., value: "true" }` |
| `lMeteo = t` & `lVapor = f` | Rejected (met forcing uses vapor path) | CLI preflight | `CliError::UnsupportedCombination` |
| `lEnBal = t` & `lMetDaily = t` | Rejected | `MeteoConfig::parse` | `MeteoError::EnergyBalanceDailyMeteoUnsupported` |
| `lEnBal = t` & `iRadiation != 1` | Rejected | `MeteoConfig::parse` | `MeteoError::EnergyBalanceRadiationUnsupported` |
| `lEnBal = t` & `iSunSh != 0` | Rejected | `MeteoConfig::parse` | `MeteoError::EnergyBalanceSunshineUnsupported` |
| `iRadiation != 1`, `iCrop != 0`, `iSunSh != 0`, `iRelHum != 0`, `lMetDaily = t` | Rejected | `MeteoConfig::parse` | `MeteoError::UnsupportedMeteoSelection` |
| `lEnBal = t` & `tInit != 0` | Rejected | `VaporWaterHeatDriver::step_atmospheric_energy_balance` | `MeteoError::EnergyBalanceNonzeroStartUnsupported` |
| `lEnBal = t` & water step retry (`retries > 0`) | Rejected | `VaporWaterHeatDriver::step_atmospheric_energy_balance` | `MeteoError::EnergyBalanceWaterRetryUnsupported` |
| `ATMOSPH.IN` / `Meteo.in` record mismatch | Rejected | `MetForcing::new` | `MetForcingError::RecordCountMismatch` / `TAtmMismatch` |

### 4.2 Acceptance Mapping for Downstream Tasks

- **Task `35.3.1` (`hydrus-core::deck`):**
  - Parses all 34 non-solute decks under `reference/` (`smoke/`, `heat_fortran/cases/`, `vapor_fortran/cases/`).
  - Unit & integration tests in `crates/hydrus-core/tests/deck_parser.rs` verify `SELECTOR.IN` (44-line and 46-line variants, `Conversion`, `KodTop`/`KodBot` normalization, `iHyst`/`iDualPor` parsing), `PROFILE.DAT` (9-col and 10-col rows, bottom-first reversal, trailing labels on counts line), `ATMOSPH.IN` (9-col and 11-col rows, `end` termination, `iVerA=4` flag rejections), and `Meteo.in` delegation.
  - `cargo test -p hydrus-core --test deck_parser --test water_solver` passes (`public_contract_has_no_filesystem_surface` green).
- **Task `35.4.1` (`crates/hydrus-cli`):**
  - Workspace `Cargo.toml` adds `"crates/hydrus-cli"`; `crates/hydrus-cli/Cargo.toml` depends only on `hydrus-core`; `Cargo.lock` gains zero external dependencies.
  - Implements `main.rs`, `runner.rs`, `output.rs` per Section 3; `cargo build -p hydrus-cli && cargo test -p hydrus-cli` passes.
- **Task `35.5.1` (`cli_e2e` & acceptance):**
  - Runs `hydrus-cli` end-to-end against committed M4 water (`reference/fortran_reference/smoke/` plus synthetic/water-only temp-dir decks), M6 non-met vapor/heat cases, and M6 met/enbal cases (`vapor_met_bare_soil_on`, `vapor_met_enbal_bare_soil_on`), verifies deterministic JSON schema + optional text tables, and tests negative cases from Section 4.1 exiting with nonzero codes `4`/`5`.

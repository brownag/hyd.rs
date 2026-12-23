# M7 hysteresis (`iHyst=1,2,3`, `iKappa=±1`) source contract

Status: **scope, API, and source contract, 2026-12-10** (task `35.2.2`). Numerical parity bounds are not set here: they are measured in `35.7.1` and approved at **Gate H-1** before freezing `reference/hysteresis_fortran/criteria.json` in `35.8.1` (ADR 0006).  
Governing plan: [EXECUTION_PLAN_35.md](../EXECUTION_PLAN_35.md) (D-4, D-5; Tasks `35.2.2`, `35.3.2`, `35.3.3`, `35.6.1`, `35.7.1`, `35.8.1`).  
Source audit: [M7_HYSTERESIS_AUDIT.md](M7_HYSTERESIS_AUDIT.md).  
Decision record: [ADR 0025](../../docs/decisions/0025-water-only-hysteresis-with-rollback-safe-reversal-state.md).  
Source defects register: [FORTRAN_SOURCE_DEFECTS.md](../../docs/FORTRAN_SOURCE_DEFECTS.md) (not modified here; see `## Precision, Order, and Suspected Source Defects`).

Anchors below cite `FILE.FOR:line` in `src_reference/` (as verified in `M7_HYSTERESIS_AUDIT.md`) and `crates/hydrus-core/src/` paths.

---

## Source Map

| Routine / site | Pinned source | Contract role |
|---|---|---|
| Selector & material input (`MatIn`) | `INPUT.FOR:551-681` | Reads `iModel`, `iHyst`, `IKappa`; rejects `iModel=8`; derives `ParW`, `AhW`, `AThW`, `AKW`; sets `AThS=1, AKS=1, ThRR=Qr, ConR=0`. |
| Initial condition (`InitW`) | `INPUT.FOR:472-504` | Converts initial $\theta$ to head via `ParD` (`Kappa=-1`) or `ParW` (`Kappa=+1`). |
| Initial material evaluation | `HYDRUS.FOR:223-233` | `iHyst=1,2`: `SetMat` with `IterW=0` (`ConO=Con`). `iHyst=3`: `Hyst(..., iKod=1)` runs `HysterIni` + `Path` + `UpdateHyst`. |
| `WatFlow` Picard loop & exit gate | `WATFLOW.FOR:48-169` | Dispatches `SetMat` + `Iter==2` `Hyster` (`iHyst=1,2`) or `Hyst(..., iKod=2)` (`iHyst=3`); forces `Iter >= 3` (`:128`). |
| `WatFlow` retry / rollback | `WATFLOW.FOR:135-150` | Fortran restores `Kappa=KappaO` (`:137`) but leaves `AThS/ThRR/AKS/ConR` mutated; Rust performs atomic rollback (`ADR 0025`). |
| `WatFlow` convergence commit | `WATFLOW.FOR:153-166` | `iHyst=1,2`: `ThNew += Cap*(hNew-hTemp)*Rate`. `iHyst=3`: `Hyst(..., iKod=3)` calls `UpdateHyst` and overwrites `ThNew = SW*QsD`. |
| `SetMat` hysteretic scaling | `WATFLOW.FOR:469-476, 549-558` | Evaluates base drying curve at `h_m = 0.1*h_1 + 0.9*h_2`, scales `K, C, \theta` for `Kappa=±1`; updates `ConO` at `Iter=0`. |
| `Hyster` reversal & scanning update | `WATFLOW.FOR:778-842` | Kool–Parker (`iHyst=1,2`) `TolTh` reversal test and `Ths, Ks, AThS, ThRR, AKS, ConR` updates at `Iter=2`. |
| `Hyst`, `HysterIni`, `PATH`, `HAWPATH` | `HYSTER.FOR:6-436` | Lenhard (`iHyst=3`) normalization, initialization (`IKappa=±1`), 7-path stack transitions, and closure. |
| `DRAIN`, `DRY`, `WET`, `UPDATEHYST` | `HYSTER.FOR:444-755` | Lenhard (`iHyst=3`) apparent/effective saturation, entrapped air, `DWW`, `PERMW`, and post-convergence stack commit. |

---

## Supported Selection & Rust API Contract

### Supported Physics Scope (Plan 35 D-4)

All items must hold together:

- Single-domain, water-only Richards equation (`domain_count == 1`).
- Van Genuchten hydraulic model (`iModel == 0`).
- Hysteresis mode `iHyst ∈ {1, 2, 3}` with initial branch `iKappa ∈ {-1, +1}` (drying = `-1`, wetting = `+1`).
  - `iHyst = 1`: Kool & Parker (1987) retention hysteresis (`AKW = 1`, `AKS = 1`, `ConR = 0`; conductivity still shifts head by `1/(Ah * AhW)` when `Kappa = +1` per `WATFLOW.FOR:473-474`).
  - `iHyst = 2`: Kool & Parker (1987) retention + conductivity hysteresis (`AKW = KsW / KsD`, dynamic `AKS` and `ConR`).
  - `iHyst = 3`: Lenhard (Nov 2004) K–S–P retention + conductivity hysteresis with entrapped air (`HYSTER.FOR`).
- Validated finite mesh (`node_count >= 3`, strictly increasing coordinates), finite boundary conditions (`FixedHead`, `Flux`, `FreeDrainage`, `Atmospheric`), and finite sink / optional Feddes root uptake.
- **Dynamic node count:** Rust sizes `HysteresisState` and `WaterWorkspace` hysteresis buffers dynamically to `node_count >= 3` (no static `1001`-node cap; Fortran's static `NumNP <= 1001` limit in `HYSTER.FOR:17-18` applies only when executing the pinned Fortran binary in `35.3.2`).
- **Non-hysteretic invariance:** When `iHyst = 0` (`WaterState::new`, no hysteresis state), `advance_water_step` takes the unchanged non-hysteretic path with bit-identical results and zero inner-loop allocations.

### API Types (`hydraulics::hysteresis`, `hydraulics::mod`, `water_state`, `water_solver`)

Task `35.3.3` defines the pure hydraulic types and kernels under `crates/hydrus-core/src/hydraulics/hysteresis.rs` and re-exports them through `crates/hydrus-core/src/hydraulics/mod.rs` (keeping `lib.rs` untouched in `35.3.3` and `35.6.1`). Task `35.6.1` integrates state, workspace buffers, solver dispatch, and error variants into `water_state.rs`, `water_solver.rs`, and `error.rs`:

1. **`HysteresisMode` (`hydraulics::hysteresis`):**
   ```rust
   #[derive(Clone, Copy, Debug, Eq, PartialEq)]
   pub enum HysteresisMode {
       /// iHyst = 1: Kool-Parker (1987) retention-only hysteresis.
       KoolParkerRetention,
       /// iHyst = 2: Kool-Parker (1987) retention + conductivity hysteresis.
       KoolParkerRetentionAndConductivity,
       /// iHyst = 3: Lenhard (2004) water-wet K-S-P hysteresis with entrapped air.
       LenhardEntrappedAir,
   }
   ```
   Provides `HysteresisMode::from_i32(selector: i32) -> Result<Option<Self>, HydraulicError>` (`0 => Ok(None)`, `1 => Ok(Some(KoolParkerRetention))`, `2 => Ok(Some(KoolParkerRetentionAndConductivity))`, `3 => Ok(Some(LenhardEntrappedAir))`, `_ => Err(HydraulicError::UnsupportedSelector { selector })`) and `to_i32(self) -> i32`.

2. **`InitialBranch` (`hydraulics::hysteresis`):**
   ```rust
   #[derive(Clone, Copy, Debug, Eq, PartialEq)]
   pub enum InitialBranch {
       /// iKappa = -1 (main drainage / drying).
       Drying,
       /// iKappa = +1 (main wetting / imbibition).
       Wetting,
   }
   ```
   Provides `InitialBranch::from_i32(kappa: i32) -> Result<Self, HydraulicError>` (`-1 => Drying`, `1 => Wetting`, `_ => Err(HydraulicError::InvalidParameter { name: "i_kappa", reason: "must be -1 or +1" })`) and `sign(self) -> i32`.

3. **`HystereticVanGenuchtenParameters` (`hydraulics::hysteresis`):**
   - Fields:
     - `drying: VanGenuchtenParameters` (`ParD(1..6)`: `qr`, `qs_d`, `alpha_d`, `n`, `ks_d`, `pore_connectivity`)
     - `wetting_saturated_water_content: f64` (`ParW(2)`: `qs_w`)
     - `wetting_alpha: f64` (`ParW(3)`: `alpha_w`)
     - `wetting_saturated_conductivity: f64` (`ParW(5)`: `ks_w`)
   - Validation (`validate(&self) -> Result<(), HydraulicError>`):
     - Validates `drying.validate()?`.
     - Finite checks on `qs_w`, `alpha_w`, `ks_w` (`NonFiniteParameter`).
     - `qr < qs_w <= qs_d` (`InvalidParameter { name: "wetting_saturated_water_content", reason: ... }`). Note `qs_w == qs_d` is valid (`AThW = 1.0`, `SARWI = 0.0`).
     - `alpha_w > 0.0` (`InvalidParameter { name: "wetting_alpha", reason: "must be positive" }`).
     - `ks_w >= 0.0` (`InvalidParameter { name: "wetting_saturated_conductivity", reason: "must be non-negative" }`), and if `ks_d == 0.0` then `ks_w == 0.0` (prevents `0.0 / 0.0` in `AKW = KsW / KsD`).
   - Derived quantities:
     - `ah_w() = alpha_d / alpha_w` (`INPUT.FOR:655`)
     - `a_th_w() = (qs_w - qr) / (qs_d - qr)` (`INPUT.FOR:656`)
     - `a_kw(mode) = 1.0` for `iHyst = 1`, `ks_w / ks_d` (or `1.0` when `ks_d == 0.0 && ks_w == 0.0`) for `iHyst = 2` (`INPUT.FOR:657-658`)
     - `s_m() = qr / qs_d` (`HYSTER.FOR:61`), `sar_wi() = (qs_d - qs_w) / (qs_d - qr)` (`HYSTER.FOR:65`), `r_aw()` (`1.0 / sar_wi - 1.0` if `sar_wi > 0.0` else `0.0`, `HYSTER.FOR:256-260`).

4. **`HystereticVanGenuchtenModel` (`hydraulics::hysteresis`) & `HydraulicModel` (`hydraulics/mod.rs`):**
   - `HydraulicModel` gains one non-breaking defaulted method:
     ```rust
     fn hysteresis_parameters(&self) -> Option<&HystereticVanGenuchtenParameters> {
         None
     }
     ```
     Existing implementations (`VanGenuchtenModel`, test models) need no changes.
   - `HystereticVanGenuchtenModel::new(parameters: HystereticVanGenuchtenParameters)` implements `HydraulicModel`:
     - `evaluate` / `derivatives` delegate to the drying `VanGenuchtenModel` for non-hysteretic contexts.
     - `hysteresis_parameters` returns `Some(&self.parameters)`.

5. **`HysteresisState` & `WaterState` / `WaterWorkspace` Integration (`hydraulics::hysteresis`, `water_state.rs`):**
   - `HysteresisState` holds per-node state sized to `node_count >= 3`:
     - `KoolParker(KoolParkerState)` for `iHyst = 1, 2`: `mode` (`KoolParkerRetention` or `KoolParkerRetentionAndConductivity`), `kappa: Vec<i8>` (`-1` or `+1`), `kappa_old: Vec<i8>`, `a_th_s: Vec<f64>` (init `1.0`), `th_rr: Vec<f64>` (init `ParD(1, Mat)`), `a_ks: Vec<f64>` (init `1.0`), `con_r: Vec<f64>` (init `0.0`), `con_o: Vec<f64>` (initialized at setup from `SetMat` `Iter = 0` evaluation on initial state).
     - `Lenhard(LenhardState)` for `iHyst = 3`: `rhsw: Vec<[f64; 7]>`, `rasw: Vec<[f64; 7]>`, `rswaw: Vec<f64>`, `sarw: Vec<f64>`, `phsw: Vec<f64>`, `jjh: Vec<i32>`, `ipsw: Vec<i32>`, `mpsw: Vec<i32>`, `kappa: Vec<i8>` (`-1` if `jjh == 0` else `+1`). Initialized via `HysterIni` + `iKod = 1` (`HYDRUS.FOR:231-232`) from initial heads and materials.
   - `WaterState`:
     - Keeps `WaterState::new(time, heads, water_contents)` unchanged (`hysteresis: None`).
     - Adds `WaterState::with_hysteresis(self, hysteresis: HysteresisState) -> Result<Self, WaterStepError>` (validating `hysteresis.node_count() == self.heads.len()` and finite/valid state invariants) and `pub fn hysteresis(&self) -> Option<&HysteresisState>`.
   - `WaterWorkspace`:
     - Adds `WaterWorkspace::with_hysteresis(node_count: usize, transition_capacity: usize, mode: HysteresisMode) -> Result<Self, WaterStepError>` (or `enable_hysteresis(&mut self, mode: HysteresisMode)`), preallocating:
       - `snapshot_hysteresis: Option<HysteresisState>` and `trial_hysteresis: Option<HysteresisState>` (mirroring `snapshot_heads`/`trial_heads`, with `copy_from` in-place slice copies and zero heap allocations during `advance_water_step`),
       - `pre_solve_heads: Vec<f64>` (`hTemp` / `hOld` tracking for `SetMat` mixed head and `Cap*(hNew - hTemp)` post-convergence theta correction),
       - `trial_lenhard_scratch` / `trial_kool_parker_scratch` fixed-size scalars (`no Vec` allocations inside Picard loop).
     - `WaterWorkspace::snapshot(state)` and `WaterWorkspace::restore(state)` copy all hysteresis state (`kappa`, `kappa_old`, `a_th_s`, `th_rr`, `a_ks`, `con_r`, `con_o` for `iHyst = 1, 2`; all `LenhardState` arrays for `iHyst = 3`) in place without reallocation.

6. **`WaterProductConfig` & Cross-Physics Guard (`water_solver.rs`):**
   - Keep `WaterProductConfig::new(i_model, domain_count)` unchanged for existing callers (`i_hyst = 0`).
   - Add `WaterPhysicsFlags` (`chem: bool`, `temp: bool`, `vapor: bool`, `meteo: bool`, `dual_porosity: i32`) and `WaterProductConfig::new_with_hysteresis(i_model, domain_count, i_hyst, i_kappa, physics) -> Result<Self, WaterStepError>` (or builder) enforcing D-4 and rejecting all unsupported combinations before simulation starts.
   - `advance_water_step` accepts unchanged `WaterStepInput` + `WaterState` + `WaterWorkspace` + `WaterStepPolicy`:
     - When `state.hysteresis` is `None`: rejects if any material provides `hysteresis_parameters().is_some()`, else runs the pre-existing `iHyst = 0` path verbatim.
     - When `state.hysteresis` is `Some(_)`: validates `workspace` has matching preallocated hysteresis buffers, all used materials provide `hysteresis_parameters().is_some()`, `input.root_uptake` is compatible (water-only), and executes the hysteretic Picard/rollback loop below.
     - Note: coupled entry points (`solve_vapor_water_trial`, `HeatConfig`, `SoluteConfig`, `MeteoConfig`) must reject `state.hysteresis().is_some()` if ever called with a hysteretic `WaterState`.

---

## Equations & Call Order

### 1. Initialization (`tInit`)

- **`iHyst = 1, 2` (`INPUT.FOR:589-592, 676-679`, `HYDRUS.FOR:224-229`):**
  For each node `i`, set `kappa[i] = kappa_old[i] = i_kappa`, `a_th_s[i] = 1.0`, `th_rr[i] = qr`, `a_ks[i] = 1.0`, `con_r[i] = 0.0`, and evaluate `SetMat` at `(h_old = heads[i], h_new = heads[i])` (`Iter = 0`) to initialize `con_o[i] = con[i]`.
- **`iHyst = 3` (`HYDRUS.FOR:231-232`, `HYSTER.FOR:124-233`):**
  For each node `i`, initialize `HysterIni`:
  - `mpsw[i] = 3`, `sarw[i] = 0.0`, `rhsw[i][0] = 0.0`, `rasw[i][0] = 1.0`, `rasw[i][2..7]` alternating `0.0` (indices `2, 4, 6` i.e. 1-based cols `3, 5, 7`) and `1.0` (indices `3, 5` i.e. 1-based cols `4, 6`).
  - If `i_kappa == -1`: `rhsw[i][1] = 0.0`, `rasw[i][1] = 1.0`, `jjh[i] = 0`, `phsw[i] = 0.0`, `rswaw[i] = 1.0`, `ipsw[i] = 1`.
  - If `i_kappa == +1`: `rhsw[i][1] = 1.0e3`, `rasw[i][1] = 0.0`, `jjh[i] = 1`, `phsw[i] = 1.0e3`, `rswaw[i] = 0.0`, `ipsw[i] = 2`.
  - Evaluate `Hyst(..., iKod = 1)` at `heads[i]` (`phsw[i] = -heads[i]`), running `PATH` and `UpdateHyst` to commit initial `th_old = sw * qs_d`, `kappa[i]`, and initial scanning endpoints. (Rust initializes `rhsw[i][2..7]` deterministically to `0.0` rather than leaving Fortran columns `3..7` uninitialized.)

### 2. Kool & Parker (`iHyst = 1, 2`) Equations

1. **`SetMat` evaluation (`WATFLOW.FOR:469-476, 549-558`):**
   At node `i` with material `M`, let `h_sat = source_h_sat(ParD_M)` (`INPUT.FOR:792`), `a_h_eff = 1.0` if `kappa == -1` else `ah_w` (`Ah = AT = 1.0` in uniform water-only mode):
   $$h_1 = \min\!\left(h_{\text{sat}}, \frac{h_{\text{temp},i}}{a_{h,\text{eff}}}\right), \quad h_2 = \min\!\left(h_{\text{sat}}, \frac{h_{\text{new},i}}{a_{h,\text{eff}}}\right), \quad h_M = 0.1\,h_1 + 0.9\,h_2$$
   Evaluate base drying curve `(Coni, Capi, Thei) = evaluate_model_zero(ParD_M, h_M)`:
   - **Drying (`kappa == -1`):**
     $$K_i = \text{Coni} \cdot a_{KS,i}, \quad C_i = \text{Capi} \cdot a_{\theta S,i}, \quad \theta_i = \theta_{r,M} + (\text{Thei} - \theta_{r,M}) a_{\theta S,i}$$
   - **Wetting (`kappa == +1`):**
     $$K_i = K_{R,i} + \text{Coni} \cdot a_{KS,i} \cdot a_{KW,M}, \quad C_i = \text{Capi} \cdot \frac{a_{\theta S,i} a_{\theta W,M}}{a_{hW,M}}, \quad \theta_i = \theta_{RR,i} + a_{\theta W,M} a_{\theta S,i} (\text{Thei} - \theta_{r,M})$$
   At Picard iteration `Iter == 0` (1-based `iteration == 1`): set `con_o[i] = K_i` (`WATFLOW.FOR:558`).

2. **`Hyster` reversal & scanning update at `Iter == 2` (`iteration == 3`, `WATFLOW.FOR:778-842`):**
   For each node `i` (`th_new` is `trial_water[i]` from the previous Picard iteration, `th_old` is `state.water_contents[i]`, `h_old` is `state.heads[i]`, `tol_th` is `policy.water_tolerance`):
   - Set `kappa_old[i] = kappa[i]`.
   - If `(th_new - th_old) * (kappa[i] as f64) >= -tol_th`: no reversal; keep scanning parameters.
   - Otherwise flip `kappa[i] = -kappa[i]`:
     - **Reversal to Wetting (`kappa[i] == +1`, `WATFLOW.FOR:803-830`):**
       - Air entrapment saturation `Ths`: if $\theta_{sW} \ge 0.999\,\theta_{sD}$ then $\theta_s = \theta_{sD}$; else $R_R = \frac{1}{\theta_{sD} - \theta_{sW}} - \frac{1}{\theta_{sD} - \theta_r}$, $\;\theta_s = \theta_{sD} - \frac{\theta_{sD} - \theta_{\text{old}}}{1 + R_R(\theta_{sD} - \theta_{\text{old}})}$.
       - Air entrapment conductivity `Ks`: if $K_{sW} \ge 0.999\,K_{sD}$ then $K_s = K_{sD}$; else $R_R = \frac{1}{K_{sD} - K_{sW}} - \frac{1}{K_{sD}}$, $\;K_s = K_{sD} - \frac{K_{sD} - K_{O,i}}{1 + R_R(K_{sD} - K_{O,i})}$.
       - Retention scanning (`WATFLOW.FOR:820-823`): $S_{eW} = S_{e}(\text{ParW}_M, h_{\text{old}})$ (`FS`), default `a_th_s = 1.0`; if $S_{eW} < 0.999$: $a_{\theta S,i} = \frac{\theta_{\text{old}} - \theta_s}{(1 - S_{eW})(\theta_r - \theta_{sW})}$; $\theta_{RR,i} = \theta_s - a_{\theta S,i}(\theta_{sW} - \theta_r)$.
       - Conductivity scanning (`WATFLOW.FOR:824-830`): default `a_ks = 1.0`, `con_r = 0.0`. If `iHyst == 2`: $K_W = K(\text{ParW}_M, h_{\text{old}})$ (`FK`); if $K_W < 0.999\,K_{sW}$: $a_{KS,i} = \frac{K_{O,i} - K_s}{K_W - K_{sW}}$, $K_{R,i} = K_s - a_{KS,i} K_{sW}$.
     - **Reversal to Drying (`kappa[i] == -1`, `WATFLOW.FOR:831-839`):**
       - Retention (`WATFLOW.FOR:832-834`): $a_{\theta S,i} = \frac{\theta_{\text{old}} - \theta_r}{S_e(\text{ParD}_M, h_{\text{old}})(\theta_{sD} - \theta_r)}$, $\;\theta_{RR,i} = \theta_r$.
       - Conductivity (`WATFLOW.FOR:835-839`): `a_ks = 1.0`, `con_r = 0.0`; if `iHyst == 2`: $a_{KS,i} = \frac{K_{O,i}}{K(\text{ParD}_M, h_{\text{old}})}$.

### 3. Lenhard (`iHyst = 3`) Equations

1. **Path selection (`PATH`, `HAWPATH`, `HYSTER.FOR:256-436`):**
   Given $h_{aw} = \max(0.0, -h_{\text{new}})$ and `phsw[i] = -h_old` (`:70`), read `J = jjh[i]`, `Ip = ipsw[i]`, `Mp = mpsw[i]`, `R_SW = rswaw[i]` (`:271-274`). If `R_SW == 0.0`, `sarw_local = sar_wi` else `sarw[i]` (`:275-276`):
   - **Main drainage check (`:317-324`):** if $h_{aw} \ge \text{rhsw}[i][1]$ (1-based col 2), select `DRAIN` with `ILSW=0, JJJH=0, IPSW1=1, MPSW1=3`.
   - **Wetting branch (`:329-376`):** entered when $[((h_{aw} < \text{phsw}[i] \land J=0) \lor (h_{aw} \le \text{phsw}[i] \land J=1)) \land M_p=3] \lor (M_p=1) \lor (J=1 \land h_{aw}=0)$:
     - Handle `Ip == 7 && h_aw > rhsw[i][6]` overflow jump (`MPSW1=0, IPSW1=6` -> drying).
     - Handle `h_aw == 0.0` direct closure (`IPSW1=2, JJJH=1`, `MPSW1=3` if `<7`) -> `WET(0)`.
     - If `J == 0 && Mp == 3`: advance `IPSW1 = Ip + 1` (if `>= 7`: `MPSW1=1, IPSW1=7`).
     - Loop `L = 0, 2, ...` up to `IPSW2 - 1` scanning `rhsw[i][Ip - 2 - L] < h_aw < rhsw[i][Ip - 1 - L]` (0-based indices for Fortran `Ip-1-L .. Ip-L`); on match set `IPSW1 = IPSW1 - L`, `ILSW = L`, `JJJH = 1`, call `WET`.
   - **Drying branch (`:380-435`):** entered when $[((h_{aw} > \text{phsw}[i] \land J=1) \lor (h_{aw} \ge \text{phsw}[i] \land J=0)) \land M_p=3] \lor (M_p=0)$:
     - Handle `IPSW1 == 1` -> `DRAIN`, `IPSW1 == 7 && h_aw < rhsw[i][6]` overflow jump (`MPSW1=1, IPSW1=6` -> wetting), `J == 1 && Mp == 3` reversal (`IPSW1 = Ip + 1`, saturate at `7` with `MPSW1=0`), and loop `L = 0, 2, ...` scanning `rhsw[i][Ip - 1 - L] < h_aw < rhsw[i][Ip - 2 - L]` -> `DRY`.
   - **No-change fallback (`:327-436`):** if neither entry condition holds (e.g., `Mp == 2`), or exact inner-point match falls through (`SD-cand-6`), return `HydraulicError::InvalidHysteresisDomain` if `HAWPATH` fails to classify a valid path rather than reading stale local scratch.

2. **Branch evaluation (`DRAIN`, `DRY`, `WET`, `HYSTER.FOR:444-645`):**
   - `DRAIN`:
     $$A_{SW} = \min\!\big((1 + (\alpha_D h_{aw})^n)^{-X_M},\; 1\big), \quad E_{SW} = A_{SW}, \quad E_{\text{sat}} = 0, \quad S_W = E_{SW}(1 - S_m) + S_m$$
     If $A_{SW} < R_{SW}$, local $R_{SW} = A_{SW}$ and $S_{RAW} = (1 - A_{SW})/(1 + R_{AW}(1 - A_{SW}))$ (if $S_{ar,Wi} \ne 0$, else `0`).
     $$X_1 = A_{SW}^{XX_M}, \quad D_{WW} = (1 - S_m)\alpha_D(n - 1) X_1 (1 - X_1)^{X_M}, \quad P_0 = 1 - (1 - E_{SW}^{XX_M})^{X_M}, \quad k_{rw} = E_{SW}^{0.5} P_0^2$$
   - `DRY` (`\alpha_D, n, X_M`) and `WET` (`\alpha_I, n_W, X_{MW}`):
     $$A_{SW} = \min\!\left(R_{ASW, I_p-1} + \frac{S_{W*}(h_{aw}) - S_{\text{lo}}}{S_{\text{hi}} - S_{\text{lo}}}\big(R_{ASW, I_p} - R_{ASW, I_p-1}\big),\; 1\right)$$
     $$E_{\text{sat}} = S_{RAW}\frac{A_{SW} - R_{SW}}{1 - R_{SW}}, \quad E_{SW} = A_{SW} - E_{\text{sat}}, \quad S_W = E_{SW}(1 - S_m) + S_m, \quad S_{AT} = E_{\text{sat}}(1 - S_m)$$
     $$C_{\text{sat},W} = \frac{S_{RAW}}{1 - R_{SW}}, \quad P_0 = 1 - (1 - A_{SW}^{XX_M})^{X_M}, \quad P_3 = C_{\text{sat},W}\Big[(1 - R_{SW}^{XX_M})^{X_M} - (1 - A_{SW}^{XX_M})^{X_M}\Big], \quad k_{rw} = E_{SW}^{0.5}(P_0 - P_3)^2$$
     Derivative $D_{WW}$ scales by $X_7 = \max(0, 1 - C_{\text{sat},W})$ and scanning slope $X_8$ (`HYSTER.FOR:571-574, 629-632`). Note: if `R_SW >= 1.0` (`1 - R_SW == 0`) or `PERMW < 0 || PERMW > 1` (`:519-523, 578-582, 636-640`), return a typed error (`HydraulicError::InvalidHysteresisDomain`).
   - Output mapping (`:77-82`): $\theta = S_W \cdot \theta_{sD}$, $K = K_{sD} \cdot k_{rw}$, $C = D_{WW} \cdot \theta_{sD}$, $\kappa = -1$ if `JJJH == 0` else `+1`.

3. **Post-convergence commit (`UPDATEHYST`, `HYSTER.FOR:652-755`):**
   Executed only on `iKod = 1` (init) and `iKod = 3` (step acceptance), updating `rswaw, sarw, rhsw, rasw, jjh, ipsw, mpsw` in exact `HYSTER.FOR:669-755` order.

### 4. Picard Loop, Retry, and Acceptance Sequencing (`water_solver.rs`)

For every step in `advance_water_step` when `state.hysteresis` is `Some(_)`:

1. `workspace.snapshot(state)` saves `heads`, `water_contents`, `time`, `accounting`, `atmospheric`, and `hysteresis`. `pre_solve_heads` (`hTemp`) starts equal to `state.heads` (`hOld`), `trial_heads` starts equal to `state.heads`, `trial_water` starts equal to `state.water_contents`.
2. For `iteration in 1..=policy.max_iterations` (mapping Fortran `Iter = iteration - 1 = 0, 1, 2, ...`):
   - **Material evaluation (`SetMat` or `Hyst(..., iKod=2)`):**
     - `iHyst = 1, 2`: evaluate `SetMat` using `pre_solve_heads` (`hTemp`) and `trial_heads` (`hNew`), writing `evaluated_theta`, `evaluated_conductivity`, `evaluated_capacity`. On `iteration == 1` (`Iter == 0`), set `trial_hysteresis.con_o[i] = evaluated_conductivity[i]`. At `iteration == 3` (`Iter == 2`), run `Hyster` *after* `SetMat` and *before* `Reset` assembly (reproducing the `Iter == 2` lag in `WATFLOW.FOR:64-73`).
     - `iHyst = 3`: evaluate `Hyst(..., iKod = 2)` read-only at `trial_heads` and `phsw = -state.heads` (`HYSTER.FOR:68-70`), writing `evaluated_theta`, `evaluated_conductivity`, `evaluated_capacity`.
   - **`Reset` assembly & tridiagonal solve:** assemble `lower, diagonal, upper, rhs` (`WATFLOW.FOR:78-84`), apply lower/upper boundaries (including atmospheric active-set if selected), record `pre_solve_heads[i] = trial_heads[i]` (`WATFLOW.FOR:90-92`), and solve `solve_tridiagonal_in_place` into `rhs` (`hNew`).
   - **Residual & convergence check (`WATFLOW.FOR:106-128`):**
     - Note `HYDRUS` convergence check (`WATFLOW.FOR:106-127`) evaluates `eps_th` from `Cap_i * |hNew_i - hTemp_i|` (or `next_theta - previous_theta`) against `policy.water_tolerance` (`TolTh`) and `|hNew_i - hTemp_i|` against `policy.head_tolerance` (`TolH`), plus `|hNew_i| <= 0.999 * SOURCE_R_MAX`.
     - **Exit gate (`WATFLOW.FOR:128`):** convergence is accepted ONLY if `active_set_stable && node_converged && iteration >= 3` (`Iter >= 2`, i.e. at least 3 Picard iterations for all `iHyst = 1, 2, 3`). Consequently `policy.max_iterations < 3` can never converge and fails cleanly with `NonConverged`.
   - **End-of-iteration update:** if not converged, set `trial_heads = solved_heads` and `trial_water = evaluated_theta` (`ThEq`/`ThNew` seen by `Iter == 2` `Hyster`, `WATFLOW.FOR:78-84, 793`).
3. **On convergence:**
   - `iHyst = 1, 2`: apply linearized water-content correction `trial_water[i] = evaluated_theta[i] + evaluated_capacity[i] * (trial_heads[i] - pre_solve_heads[i])` (`WATFLOW.FOR:153-155`, `Rate = 1.0`), then compute mass balance and commit `heads`, `water_contents`, and `trial_hysteresis` to `state`.
   - `iHyst = 3`: execute `Hyst(..., iKod = 3)` (`UpdateHyst`) on `trial_hysteresis` at `trial_heads`, overwriting `trial_water[i] = sw * qs_d` (`WATFLOW.FOR:164-166`), then compute mass balance and commit `heads`, `water_contents`, and `trial_hysteresis` to `state`.
4. **On `MaxIt` failure (retry or `NonConverged`):**
   - Call `workspace.restore(state)` (restores **all** `state` fields including `state.hysteresis` atomically). Cut `timestep = (timestep / policy.retry_factor).min(remaining)`; if `next < policy.minimum_timestep`, return `Err(WaterStepError::NonConverged { .. })` leaving `state` bit-identical to pre-step state.

---

## Precision, Order, and Suspected Source Defects

- **Precision (`ADR 0010`, `ADR 0025`):** All `hydraulics::hysteresis` kernels and `water_solver.rs` computations execute analytically in `f64` (consistent with `van_genuchten.rs`), without `GenMat` `f32` lookup tables (`lTable`) or `sngl` narrowing casts. Parity deltas between `f64` Rust and single-precision `f32` Fortran (`ParD`, `ParW`, `SetMat`, `Hyster`, and `HYSTER.FOR` `sngl` interface) are measured in `35.7.1` before Gate H-1.
- **Disposition of `M7_HYSTERESIS_AUDIT.md` §7 suspected defect candidates (no edits to `docs/FORTRAN_SOURCE_DEFECTS.md` here):**

| Audit ID | Fortran Site & Symptom | Contract Disposition in Rust (`35.3.3` / `35.6.1`) |
|---|---|---|
| `SD-cand-1` | `INPUT.FOR:752-754`: `HysterIn` passes `TolTh=-1.`, inverting `Kappa` | **Not applicable to `WaterState` API.** `HysteresisState` initializes directly from `(HysteresisMode, InitialBranch)`. Any future `Hysteresis.in` reader must treat `SD-cand-1` explicitly if added. |
| `SD-cand-2` | `WATFLOW.FOR:136-141, 558`: `dt/3` retry restores `Kappa=KappaO` but leaves `AThS, ThRR, AKS, ConR` mutated | **Intentionally NOT reproduced (`ADR 0025`).** `WaterWorkspace::restore` atomically restores all `iHyst=1,2` reversal fields (`kappa`, `kappa_old`, `a_th_s`, `th_rr`, `a_ks`, `con_r`, `con_o`) on retry and failure. Documented divergence on `Iter=2` reversal + `MaxIt` retry paths. |
| `SD-cand-3` | `WATFLOW.FOR:822, 828, 832`: `ATh(i)` / `AK(i)` scaling inconsistency in `Hyster` | **Outside uniform-material scope.** `VanGenuchtenParameters` has no per-node `Ah/AK/ATh` scaling (`Ah=AK=ATh=1.0`). |
| `SD-cand-4` | `HYSTER.FOR:42-46`: `Hyst` hardcodes `iHyst=1` and maps `IKappa=-1->1, +1->2`, leaving `HysterIni:212-227` dead (`+183` OOB `I=N+1` in dead `IPATH=1` branch) | **Faithful to reachable Fortran.** Rust implements `IKappa=-1` and `IKappa=+1` initialization (`IPATH=7`) directly; dead `HysterIni:212-227` / `IPATH=1` branches are omitted. |
| `SD-cand-5` | `HYSTER.FOR:70`: `Hyst` overwrites `PHSW(n) = -hOld(n)` on every call | **Reproduced in `iHyst=3` kernel** (`phsw[i] = -h_old`) so reversal detection matches `HYSTER.FOR:70` and `HAWPATH`. |
| `SD-cand-6` | `HYSTER.FOR:364-365, 416-417`: `HAWPATH` strict `<`/`>` fails when `h_aw == RHSW(N, k)` ($k \ge 3$) | **Typed domain error instead of silent stale scratch.** Exact inner-reversal hit returns `HydraulicError::InvalidHysteresisDomain` if neither loop matches; unit-tested in `35.3.3`. |

---

## Typed Rejections

Tasks `35.3.3` and `35.6.1` reuse `HydraulicError` and `WaterStepError` (`crates/hydrus-core/src/error.rs`), adding only focused variants where existing ones lack specificity:

| Condition | Error Variant | Where Raised |
|---|---|---|
| `iHyst` not in `0..=3` | `HydraulicError::UnsupportedSelector { selector }` | `HysteresisMode::from_i32` |
| `iKappa` not in `{-1, +1}` | `HydraulicError::InvalidParameter { name: "i_kappa", reason }` | `InitialBranch::from_i32` |
| `iModel != 0` (incl. dual-perm `iModel = 6` or `8`) | `HydraulicError::UnsupportedSelector { selector }` | `HydraulicModelSelector::from_i32` / `WaterProductConfig::new_with_hysteresis` |
| `domain_count != 1` | `WaterStepError::UnsupportedConfiguration { name: "domain_count", value }` | `WaterProductConfig::new_with_hysteresis` |
| Cross-physics (`lChem`, `lTemp`, `lVapor`, `lMeteo`, `iDualPor > 0`) with `iHyst > 0` | `WaterStepError::UnsupportedConfiguration { name, value }` (e.g. `"chem_with_hysteresis"`, `"temp_with_hysteresis"`, `"vapor_with_hysteresis"`, `"meteo_with_hysteresis"`, `"dual_porosity_with_hysteresis"`) | `WaterProductConfig::new_with_hysteresis` & coupled solver entry points (`vapor`/`heat`/`solute`/`meteo`) |
| Non-finite or invalid wetting parameters (`qr >= qs_w`, `qs_w > qs_d`, `alpha_w <= 0`, `ks_w < 0`, `ks_d == 0 && ks_w > 0`) | `HydraulicError::NonFiniteParameter` / `HydraulicError::InvalidParameter` | `HystereticVanGenuchtenParameters::validate` |
| `iHyst = 3` domain guard (`PERMW < 0` or `> 1`, `RSW >= 1.0` in `DRY`/`WET`, `HAWPATH` unmatched exact inner point) | `HydraulicError::InvalidHysteresisDomain { reason }` (new variant in `HydraulicError`, mapped via `WaterStepError::Hydraulic`) | `hydraulics::hysteresis` (`Lenhard` branch eval) |
| `WaterState` has `hysteresis: Some(_)` with non-hysteretic material (or `None` with hysteretic material) | `WaterStepError::InvalidState { reason }` | `advance_water_step` validation (before mutation) |
| `HysteresisState` node count `!= heads.len()`, non-finite fields, or mode mismatch vs `WaterWorkspace` | `WaterStepError::InvalidState { reason }` / `WaterStepError::InvalidWorkspace { reason }` | `WaterState::with_hysteresis` / `advance_water_step` validation (before mutation) |
| Non-converged step after `dt` cuts reach `minimum_timestep` (or `max_iterations < 3` with `iHyst > 0`) | `WaterStepError::NonConverged { timestep, minimum_timestep, retries }` | `advance_water_step` (after `workspace.restore(state)`) |

---

## Fixture & Verification Matrix

### Pinned Fortran Cases (`35.3.2`: `tools/run_hysteresis_reference.py`, `reference/hysteresis_fortran/`)

All cases execute via the SHA-256-verified `hydrus-reference` binary (ADR 0003), preserving `src_reference/` and `reference/vapor_fortran/` untouched:

| Fixture ID | `iHyst` | `iKappa` | Physics / Trajectory Exercised | Key Verification Targets |
|---|---|---|---|---|
| `hyst_drain_i1` | `1` | `-1` | Monotonic drainage from near-saturation (`ParD` main drying) | `Theta, Con, Cap, Kappa` match `ParD`, no false reversal |
| `hyst_imbib_i1` | `1` | `+1` | Monotonic wetting from dry (`ParW` main wetting, `AKW=1`) | `Theta, Cap` match `ParW`; `Con` uses `ParD` at shifted head `h/(Ah*AhW)` with `AKW=1` |
| `hyst_imbib_i2` | `2` | `+1` | Monotonic wetting (`ParW` main wetting, `AKW = KsW/KsD`) | Distinct `Con` from `hyst_imbib_i1` (`KsW < KsD`) |
| `hyst_cycle_i1` | `1` | `-1` | Infiltration -> drainage -> re-wetting -> drainage (`-1 -> +1 -> -1 -> +1`) | `TolTh` deadband, `Ths` air entrapment (`QsW < 0.999*QsD`), `AThS`, `ThRR` |
| `hyst_cycle_i2` | `2` | `-1` | Same cycle as `hyst_cycle_i1` with conductivity hysteresis | `Ks` entrapment (`KsW < 0.999*KsD`), `AKS`, `ConR` |
| `hyst_cycle_i3_air` | `3` | `-1` | Lenhard multi-reversal cycle with `QsW < QsD` (`SARWI > 0`) | `IPSW` `1->2->3->4->5`, `ILSW > 0` inner-loop closure, `HAW=0` & main-drainage closure, `ESAT > 0` |
| `hyst_cycle_i3_noair` | `3` | `+1` | Lenhard wetting-start cycle with `QsW == QsD` (`SARWI == 0`) | `iKappa = +1` init (`IPSW = 2, JJJH = 1`), `RAW = 0`, `SARW = 0` |

### Rust Structural, Rollback, and Parity Tests (`35.3.3`, `35.6.1`, `35.7.1`, `35.8.1`)

- **Unit tests (`35.3.3`, `hydraulics::hysteresis`):** closed-form `iHyst=1,2,3` evaluations, `TolTh` deadband boundary, `0.999*ThsD`/`0.999*KsD` thresholds, `SARWI=0` vs `SARWI>0`, `IPSW` progression `1..=7` and inner-loop closure, `HAWPATH` exact-point error guard, and all parameter/selector rejections.
- **Integration & allocation tests (`35.6.1`):**
  - `water_solver`, `water_transaction`, `allocation_contract`: zero inner-loop heap allocations for `iHyst = 1, 2, 3`, bit-identical non-hysteretic (`iHyst = 0`) regressions, atomic `WaterState` preservation on forced `NonConverged` (including `max_iterations < 3` and `dt` exhaustion after an `Iter == 2` reversal).
- **Parity measurement & criteria freeze (`35.7.1` -> Gate H-1 -> `35.8.1`):**
  - `35.7.1` adds `crates/hydrus-core/tests/hysteresis_parity.rs` with structural/rollback tests + `#[ignore]`d parity measurement across all 7 pinned fixtures (`NOD_INF.OUT` `Head`, `Moisture`, `K`, `Capacity` + `T_LEVEL.OUT` fluxes/balance), recording empirical max errors and `f32`-vs-`f64` diagnostics in `M7_HYSTERESIS_MEASUREMENT.md`.
  - After user approval at **Gate H-1**, `35.8.1` freezes `reference/hysteresis_fortran/criteria.json`, pins its SHA-256 in `hysteresis_parity.rs`, and enables asserting parity tests.

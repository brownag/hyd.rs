# M8 Dual-Porosity (`iDualPor=1,2`) Source Contract

Status: **scope and source contract, 2026-12-10** (task `35.2.3`, milestone G35 / M8). Numerical parity bounds are not frozen here: they are measured in task `35.11.1` and approved at **Gate DP-1** before task `35.12.1` freezes `reference/dual_porosity_fortran/criteria.json`.
Governing plan: [EXECUTION_PLAN_35.md](../EXECUTION_PLAN_35.md) (D-4, D-5, D-6).
Source audit: [M8_DUAL_POROSITY_AUDIT.md](M8_DUAL_POROSITY_AUDIT.md).
Decision record: [ADR 0026](../../docs/decisions/0026-water-only-dual-porosity-with-immobile-storage-rollback.md).
Source defects register: [FORTRAN_SOURCE_DEFECTS.md](../../docs/FORTRAN_SOURCE_DEFECTS.md) (quirks Q-1..Q-6 logged below for triage).

Anchors are `FILE.FOR:line` in `src_reference/` and `path:line` under `crates/hydrus-core/src/` unless stated otherwise.

---

## Source Map

| Routine / site | Pinned Fortran source | Target Rust host | Contract role |
|---|---|---|---|
| `MatIn` (`iModel`, `ParD`) | `INPUT.FOR:551-568,610-668,714-723` | `crates/hydrus-core/src/hydraulics/dual_porosity.rs` (`35.9.2`) | Maps `iModel=6 -> iDualPor=1` (`NPar=9`), `iModel=7 -> iDualPor=2` (`NPar=11`); rejects `iModel=5` (Durner) & `iModel=8` (dual-perm). |
| `InitW` (`lInitW=.true.`) | `INPUT.FOR:472-504` | `crates/hydrus-core/src/hydraulics/dual_porosity.rs` (`35.9.2`) | Splits total input water content proportionally to `Qs / (Qs + QsIm)` and inverts mobile `FH`. |
| `InitDualPor` (`lInitW=.false.`) | `INPUT.FOR:508-532`; `HYDRUS.FOR:234-235` | `crates/hydrus-core/src/hydraulics/dual_porosity.rs` (`35.9.2`) | Initializes `ThNewIm`/`ThOldIm` (`SeIm = Se` for `iDualPor=1`; `FQ(0, hNew, ParD(7..10))` for `iDualPor=2`). |
| `GenMat` / `SetMat` | `INPUT.FOR:790-809`; `HYDRUS.FOR:219-229`; `WATFLOW.FOR:64-69,476` | [water_solver.rs](../../crates/hydrus-core/src/water_solver.rs) | Mobile domain only (`iModel=0`, `ParD(1..6,M)`). |
| `DualPor` | `WATFLOW.FOR:42-46,1027-1075`; `MATERIAL.FOR:18-79,350-374` | `crates/hydrus-core/src/hydraulics/dual_porosity.rs` (`35.9.2`) | Computes `SinkIm`, `ThNewIm`, and `WTransf` in `f32` (`f64` inside `FH`/`FK` with `1.e-37` `Ks` floor). |
| `WatFlow` retry / `Update` | `WATFLOW.FOR:48,131-150,1108-1112` | [water_state.rs](../../crates/hydrus-core/src/water_state.rs), [water_solver.rs](../../crates/hydrus-core/src/water_solver.rs) (`35.10.1`) | Per-trial `DualPor` evaluation (`solve_trial`), atomic snapshot/restore on retry & `NonConverged`. |
| `Reset` / `Shift` | `WATFLOW.FOR:223,255,286,293,377-378,400-402` | [water_solver.rs](../../crates/hydrus-core/src/water_solver.rs) (`35.10.1`) | Adds `SinkIm` to `workspace.trial_sink` in mobile nodal equations and boundary assembly. |
| `TLInf` / `SubReg` | `OUTPUT.FOR:31-38,81-83,137-151,426-445,547-552,643-660` | [water_solver.rs](../../crates/hydrus-core/src/water_solver.rs) (`35.10.1`) | Mobile + immobile storage balance and `WTransf * dt` cumulative transfer reporting. |
| Solute-compat `DualPor` | `WATFLOW.FOR:1027-1075` | [dual_domain.rs](../../crates/hydrus-core/src/solute_fortran_compat/dual_domain.rs) | Kept untouched for M5 solute compatibility ([ADR 0015](../../docs/decisions/0015-keep-precision-faithful-hydraulic-ports-in-compat-kernels.md)). |

---

## Supported Scope & `iModel` Taxonomy

### `iModel` vs `iDualPor` Reconciliation

| Source `iModel` | Remapped `(iModel, iDualPor)` | Physical meaning | G35 status | Anchor |
|---|---|---|---|---|
| `0` | `(0, 0)` | van Genuchten-Mualem (single-domain) | Existing baseline | `INPUT.FOR:552,611-612`; `MATERIAL.FOR:3,30` |
| `6` | `(0, 1)` | Mobile/immobile dual-porosity, water-content transfer (`NPar=9`) | **Supported (G35)** | `INPUT.FOR:558,617-620` |
| `7` | `(0, 2)` | Mobile/immobile dual-porosity, pressure-head transfer (`NPar=11`) | **Supported (G35)** | `INPUT.FOR:559,621-624` |
| `5` | `(5, 0)` | Durner bimodal retention & conductivity (`NPar=9`, single water domain; no immobile storage) | **Rejected** (distinct from `iDualPor=1,2`) | `INPUT.FOR:557,615-616`; `MATERIAL.FOR:8,169-186` |
| `8` | — | Dual-permeability (two interacting flow domains) | **Rejected** (per D-4 & `MatIn` `stop`) | `INPUT.FOR:560,562-568` |
| `1, 2, 3, 4, 9, -1` | `(iModel, 0)` | Modified VG (`1`), Brooks-Corey (`2`), VG 2 cm air-entry (`3`), Kosugi (`4`), tables (`9`), Orr (`-1`) | **Rejected** | `INPUT.FOR:553-556,561`; `MATERIAL.FOR:4-9` |

### Supported Configuration Contract

All items below must hold simultaneously for a G35 dual-porosity run:

| Selector / flag | Required state | Anchor / notes |
|---|---|---|
| Water-only physics | `lWat=t` only; `lChem=f`, `lTemp=f`, `lVapor=f`, `lEnBal=f`, `lDensity=f`, `lCentrif=f`, `lWTDep=f`, `TauW=0` | Plan 35 D-4; [ADR 0021](../../docs/decisions/0021-couple-heat-transport-one-way-after-the-accepted-water-step-and-reject-unsupported-heat-configurations.md) |
| Hysteresis | `iHyst == 0` (no hysteresis) | `INPUT.FOR:647-667` (`ParD(8..10)` collision); Plan 35 D-4 |
| Dual-porosity mode | `iDualPor` in `{1, 2}` (mapped from `iModel` `6` or `7`) | `INPUT.FOR:617-624` |
| Mobile hydraulics | `iModel=0` van Genuchten-Mualem (`ParD(1..6,M)` = `Qr, Qs, Alfa, n, Ks, l`) | `INPUT.FOR:793-797`; [hydraulics/mod.rs](../../crates/hydrus-core/src/hydraulics/mod.rs) |
| Immobile parameters (`iDualPor=1`) | `ParD(7..9,M)` = `QrIm, QsIm, Omega` (`[T^-1]`) | `INPUT.FOR:617-620,717-719` |
| Immobile parameters (`iDualPor=2`) | `ParD(7..11,M)` = `QrIm, QsIm, Alfa2, n2, KsIm` (header label `Omega`, `[L/T]`; tortuosity `l` = `ParD(6,M)`) | `INPUT.FOR:621-624,717-723`; `WATFLOW.FOR:1045-1052` |
| Boundaries | All existing `hydrus-core` lower (`LowerBoundaryMode`) and upper (`UpperBoundary`) modes, including atmospheric (`advance_atmospheric_step`) | [water_solver.rs](../../crates/hydrus-core/src/water_solver.rs) |
| Root uptake & sink | Caller `sink` slice + optional `RootUptakeInput` (evaluated on mobile `ThNew`) | `HYDRUS.FOR:482-487`; [water_solver.rs](../../crates/hydrus-core/src/water_solver.rs) |
| Materials & mesh | `NMat >= 1`, `NumNP >= 3`, `FaceAveraging::{Arithmetic, Geometric}` | `WaterState::new`, `Mesh1D` |

---

## Rejected Matrix (Typed Errors)

Unsupported selectors, invalid parameters, invalid immobile state, and cross-physics combinations must fail loudly with typed errors (`HydraulicError` or `WaterStepError` in [error.rs](../../crates/hydrus-core/src/error.rs)), never silently falling back to `iDualPor=0`.

| Category | Trigger | Target error (`35.9.2` / `35.10.1`) | Anchor |
|---|---|---|---|
| Dual-permeability | `iModel == 8` passed to selector or product config | `HydraulicError::UnsupportedSelector { selector: 8 }` (or `HydraulicError::UnsupportedDualPermeability` mapped via `From<HydraulicError>`) | `INPUT.FOR:562-568`; D-4 |
| Durner bimodal | `iModel == 5` passed to dual-porosity or water selector | `HydraulicError::UnsupportedSelector { selector: 5 }` | `INPUT.FOR:557`; D-4 |
| Other unsupported models | `iModel` in `{1, 2, 3, 4, 9, <0, >9}` | `HydraulicError::UnsupportedSelector { selector }` | `INPUT.FOR:553-561` |
| Unsupported `iDualPor` / domain count | `i_dual_por > 2` or `domain_count != 1` (for dual-porosity water-only) | `WaterStepError::UnsupportedConfiguration { name, value }` | [water_solver.rs](../../crates/hydrus-core/src/water_solver.rs) |
| Cross-physics: hysteresis | `iDualPor > 0` combined with `iHyst > 0` | `WaterStepError::UnsupportedConfiguration { name: "hysteresis_with_dual_porosity", value }` (or dedicated variant in `35.10.1`) | `INPUT.FOR:647-667`; Plan 35 `35.10.1` |
| Cross-physics: heat / vapor / enbal | `iDualPor != 0` with `HeatConfig` / vapor / energy balance | `HeatConfigError::DualPorosityNotSupported` (already active in `heat/config.rs:23,51,176`) / `WaterStepError::UnsupportedConfiguration` | [heat/config.rs](../../crates/hydrus-core/src/heat/config.rs) |
| Cross-physics: solute / density / centrifugal / `lWTDep` / `TauW` | Coupling `iDualPor > 0` with `lChem` in public `WaterState` API, `lDensity`, `lCentrif`, `lWTDep`, or `TauW > 0` | `WaterStepError::UnsupportedConfiguration` (note: compat `solute_fortran_compat` runner remains independent) | D-4; [ADR 0021](../../docs/decisions/0021-couple-heat-transport-one-way-after-the-accepted-water-step-and-reject-unsupported-heat-configurations.md) |
| Non-finite parameters | Any mobile or immobile parameter `!is_finite()` | `HydraulicError::NonFiniteParameter { name }` | [error.rs](../../crates/hydrus-core/src/error.rs) |
| Invalid mobile / immobile bounds | `Qr >= Qs`, `QrIm >= QsIm`, `Alpha <= 0`, `n <= 1`, `Omega < 0` (`iDualPor=1`), `Alfa2 <= 0`, `n2 <= 1`, `KsIm < 0` (`iDualPor=2`) | `HydraulicError::InvalidParameter { name, reason }` | `M8_DUAL_POROSITY_AUDIT.md` §7 |
| State / config mismatch | Dual-porosity step invoked without `theta_immobile` in `WaterState`, or single-domain step invoked with `theta_immobile` present, or `WaterWorkspace` missing immobile capacity | `WaterStepError::InvalidState { reason }` / `WaterStepError::InvalidWorkspace { reason }` | [water_state.rs](../../crates/hydrus-core/src/water_state.rs) |
| Dimension / non-finite state | `theta_immobile.len() != heads.len()`, non-finite `theta_immobile`, or `InitW` mobile `Qe < 0` | `WaterStepError::DimensionMismatch` / `NonFiniteInput` / `HydraulicError::InvalidEvaluationDomain` | `INPUT.FOR:488`; [water_state.rs](../../crates/hydrus-core/src/water_state.rs) |

---

## API & State Contract (Tasks `35.9.2` and `35.10.1`)

### Kernel Module: `crates/hydrus-core/src/hydraulics/dual_porosity.rs` (`35.9.2`)

Re-exported from [hydraulics/mod.rs](../../crates/hydrus-core/src/hydraulics/mod.rs) (without editing `water_state.rs` or `water_solver.rs` in `35.9.2`):

1. **Selectors & parameters:**
   - `DualPorosityMode`: `WaterContentTransfer` (`iDualPor=1`), `HeadTransfer` (`iDualPor=2`).
   - `DualPorosityTransferParameters`:
     - `WaterContent { theta_r_immobile: f64, theta_s_immobile: f64, omega: f64 }` (`iDualPor=1`),
     - `Head { theta_r_immobile: f64, theta_s_immobile: f64, alpha_immobile: f64, n_immobile: f64, ks_immobile: f64 }` (`iDualPor=2`).
   - `DualPorosityParameters { mobile: VanGenuchtenParameters, transfer: DualPorosityTransferParameters }` with `validate()` checking mobile parameters (`VanGenuchtenParameters::validate`) and all immobile bounds above.
   - `DualPorosityMaterial` holding validated `DualPorosityParameters` (and implementing/exposing mobile `VanGenuchtenModel` for Richards assembly so mobile `evaluate()` and `DualPor` share a single source of truth for `ParD(1..6,M)`).
2. **Kernel evaluation & initializers:**
   - `DualPorosityStepOutput` (or slice-filling `evaluate_dual_porosity_into(...)` taking preallocated `&mut [f64]` slices for `sink_immobile` and `theta_immobile_new`, returning `w_transf: f64` — zero heap allocations inside solver loops).
   - `init_dual_por_equilibrium(mode, materials, material_indices, heads, theta_mobile_old, theta_immobile_out)` implementing `InitDualPor` (`INPUT.FOR:508-532`).
   - `init_total_water_split(materials, material_indices, total_water, heads_out, theta_mobile_out, theta_immobile_out)` implementing `InitW` (`INPUT.FOR:472-504`).

### Solver & State Integration (`35.10.1`)

Per Decision Q3 and [ADR 0026](../../docs/decisions/0026-water-only-dual-porosity-with-immobile-storage-rollback.md), existing `WaterState::new` and `WaterWorkspace::new` signatures stay **unchanged** so `iDualPor=0` single-domain and `iHyst>0` hysteresis callers remain bit-identical and allocation-free:

1. **`WaterState` ([water_state.rs](../../crates/hydrus-core/src/water_state.rs)):**
   - Add `pub(crate) theta_immobile: Option<Vec<f64>>` (default `None` in `WaterState::new`).
   - Add opt-in constructor `WaterState::new_dual_porosity(time: f64, heads: Vec<f64>, water_contents: Vec<f64>, theta_immobile: Vec<f64>) -> Result<Self, WaterStepError>` validating finite values and `theta_immobile.len() == heads.len()`.
   - Add accessor `pub fn immobile_water_contents(&self) -> Option<&[f64]>`.
2. **`WaterWorkspace` ([water_state.rs](../../crates/hydrus-core/src/water_state.rs)):**
   - Add opt-in constructor (e.g. `WaterWorkspace::new_dual_porosity(node_count, transition_capacity)`) or dual-porosity buffer flag that preallocates fixed-size buffers: `snapshot_immobile: Vec<f64>`, `trial_immobile_water: Vec<f64>`, `trial_immobile_sink: Vec<f64>` (empty `Vec::new()` when single-domain).
   - `WaterWorkspace::snapshot(&mut self, state: &WaterState)` and `WaterWorkspace::restore(&mut self, state: &mut WaterState)` copy `theta_immobile` between `state` and `snapshot_immobile` whenever dual-porosity state is active.
   - Zero heap allocations inside `advance_water_step` / `advance_atmospheric_step` (`allocation_contract` invariant).
3. **`WaterStepInput`, `WaterBalance`, `WaterStepReport` ([water_solver.rs](../../crates/hydrus-core/src/water_solver.rs)):**
   - Extend configuration / step input cleanly with an optional dual-porosity material view (default `None` for single-domain, or an explicit dual-porosity step input/builder) and enforce `iDualPor=1,2` compatibility checks in `validate(...)`.
   - Extend `WaterBalance` / `WaterStepReport` with immobile diagnostics (e.g., `immobile_storage_change: f64`, `immobile_transfer: f64`, and `immobile_water_contents(&self) -> Option<&[f64]>`, defaulting to `0.0` / `None` on single-domain runs).

---

## Transfer Equations, Order, Precision & Rollback

### Equations (`WATFLOW.FOR:1027-1075`)

Let $M = \mathrm{MatNum}(i)$, $\Delta\theta_{m,M} = \theta_{s,M} - \theta_{r,M}$, $\Delta\theta_{\mathrm{im},M} = \theta_{s,\mathrm{im},M} - \theta_{r,\mathrm{im},M}$, and let all `DualPor` arithmetic below execute in **`f32` (`DefaultReal`)**, except `FH` and `FK` internals which compute in `f64` and narrow back with `as f32` ([ADR 0010](../../docs/decisions/0010-preserve-source-operation-order-and-precision.md)):

1. **Immobile effective saturation (`WATFLOW.FOR:1037`):**
   $$\mathrm{Se}_{\mathrm{im}} = \min\!\left(1.0,\; \frac{\theta_{\mathrm{old},\mathrm{im},i} - \theta_{r,\mathrm{im},M}}{\theta_{s,\mathrm{im},M} - \theta_{r,\mathrm{im},M}}\right)$$
2. **Water-content transfer (`iDualPor = 1`, `WATFLOW.FOR:1038-1042`):**
   $$\mathrm{Se} = \min\!\left(1.0,\; \frac{\theta_{\mathrm{old},i} - \theta_{r,M}}{\theta_{s,M} - \theta_{r,M}}\right)$$
   $$\mathrm{SinkIm}_i = \omega_M (\mathrm{Se} - \mathrm{Se}_{\mathrm{im}}), \qquad \Delta\theta = \frac{\mathrm{Se} - \mathrm{Se}_{\mathrm{im}}}{\Delta\theta_{m,M} + \Delta\theta_{\mathrm{im},M}} \Delta\theta_{m,M}\Delta\theta_{\mathrm{im},M}$$
3. **Pressure-head transfer (`iDualPor = 2`, `WATFLOW.FOR:1043-1056`):**
   - Invert immobile head $h_{\mathrm{im}} = \mathrm{FH}(0, \mathrm{Se}_{\mathrm{im}}, \mathrm{ParD}(7..10, M))$ (`MATERIAL.FOR:350-374`, dry floor `-1.0e37`).
   - Evaluate $K_m = \mathrm{FK}(0, h_{\mathrm{im}}, \mathrm{Par})$ and $K_f = \mathrm{FK}(0, h_{\mathrm{new},i}, \mathrm{Par})$ with $\mathrm{Par} = [\theta_{r,\mathrm{im}}, \theta_{s,\mathrm{im}}, \alpha_{\mathrm{im}}, n_{\mathrm{im}}, K_{s,\mathrm{im}}, l_{\mathrm{mobile}}]$, where `FK` floors $K_s = \max(K_{s,\mathrm{im}}, 10^{-37})$ (`MATERIAL.FOR:28`).
   - $\mathrm{SinkIm}_i = 0.5\,(K_m + K_f)\,(h_{\mathrm{new},i} - h_{\mathrm{im}})$.
   - Top-node dry-atmosphere shutoff (`WATFLOW.FOR:1054-1055`): for $i = N$ (`node == N - 1`), if $|h_{\mathrm{crit},A} - h_{\mathrm{new},N}| < -0.001\,h_{\mathrm{crit},A}$ and $|h_{\mathrm{crit},A} - h_{\mathrm{im}}| < -0.01\,h_{\mathrm{crit},A}$, set $\mathrm{SinkIm}_N = 0.0$. (When upper boundary is not atmospheric, $h_{\mathrm{crit},A}$ is not active / use the step's surface `hCritA` semantics.)
4. **Rate clamping (`WATFLOW.FOR:1057-1066`):**
   - If $\mathrm{SinkIm}_i > 0$:
     $$T_{\max} = \frac{\theta_{s,\mathrm{im},M} - \theta_{\mathrm{old},\mathrm{im},i}}{\Delta t}, \quad \text{if } \mathrm{iDualPor}=1:\; T_{\max} = \min\!\left(\frac{\Delta\theta}{\Delta t}, T_{\max}\right), \quad \mathrm{SinkIm}_i \leftarrow \min(\mathrm{SinkIm}_i, T_{\max})$$
   - If $\mathrm{SinkIm}_i < 0$:
     $$T_{\min} = -\frac{\theta_{s,M} - \theta_{\mathrm{old},i}}{\Delta t}, \quad \text{if } \mathrm{iDualPor}=1:\; T_{\min} = \max\!\left(\frac{\Delta\theta}{\Delta t}, T_{\min}\right), \quad \mathrm{SinkIm}_i \leftarrow \max(\mathrm{SinkIm}_i, T_{\min})$$
5. **Immobile water update and transfer integral (`WATFLOW.FOR:1068-1071`):**
   $$\theta_{\mathrm{new},\mathrm{im},i} = \max\!\left(\min\!\left(\theta_{\mathrm{old},\mathrm{im},i} + \mathrm{SinkIm}_i\,\Delta t,\; \theta_{s,\mathrm{im},M}\right),\; \theta_{r,\mathrm{im},M}\right)$$
   $$\mathrm{WTransf} = \sum_{i=2}^{N} \frac{\mathrm{SinkIm}_{i-1} + \mathrm{SinkIm}_i}{2}\,(x_i - x_{i-1})$$

### Per-Step Order & Transactional Rollback (`solve_trial`)

1. At the start of each `dt` trial in `advance_water_step_impl`, `workspace.snapshot(state)` saves `heads`, `water_contents`, `theta_immobile`, `time`, `accounting`, and `atmospheric`.
2. Inside `solve_trial` (once per `dt` trial, **before** Picard iteration 1): evaluate `DualPor` in `f32` from the snapshotted `state.water_contents`, `state.theta_immobile`, entry `workspace.trial_heads`, and the trial's `timestep`, writing `workspace.trial_immobile_sink` (`SinkIm` widened to `f64`), `workspace.trial_immobile_water` (`ThNewIm` widened to `f64`), and `w_transf`.
3. Inside each Picard iteration (`assemble`): `workspace.trial_sink[node] = input_sink + root_sink + workspace.trial_immobile_sink[node]`. Because `ResetRow`, `LowerBoundaryMode::prepare_step`, and `AtmosphericAssembly::prepare_step` already consume `workspace.trial_sink[node]`, mobile PDE assembly (`PB`, `P(i)`, `PT`) and atmospheric `vTop` (`-SinkIm(N)*dx/2`) receive `SinkIm` automatically.
4. On convergence: `balance(...)` computes mobile storage change $\Delta V_m = \sum_i w_i(\theta_{m,i}^{\mathrm{trial}} - \theta_{m,i}^{\mathrm{old}})$, immobile storage change $\Delta V_{\mathrm{im}} = \sum_i w_i(\theta_{\mathrm{im},i}^{\mathrm{trial}} - \theta_{\mathrm{im},i}^{\mathrm{old}})$, external `root_sink` (excluding `SinkIm`), and total-system residual $|\Delta V_m + \Delta V_{\mathrm{im}} + \Delta V_{\mathrm{surf}} - \mathrm{boundary\_flux} + \mathrm{root\_sink}|$. Acceptance commits `heads`, `water_contents`, `theta_immobile`, `time`, `accounting`, and `atmospheric`.
5. On Picard failure (`dt -> dt / retry_factor`): `workspace.restore(state)` restores `theta_immobile` alongside all other fields; the next `dt` trial recomputes `DualPor` for the reduced `dt` (per [ADR 0026](../../docs/decisions/0026-water-only-dual-porosity-with-immobile-storage-rollback.md)). If `next < minimum_timestep`, `NonConverged` returns with `WaterState` bit-identical to pre-step state.

---

## Source Quirks & Mass-Balance Disposition

| Audit ID | Source site & quirk | `hydrus-core` G35 disposition | Defect-register triage (`docs/FORTRAN_SOURCE_DEFECTS.md`) |
|---|---|---|---|
| **Q-1** | `WATFLOW.FOR:43-48,136-149`: `goto 11` retry skips `DualPor`, leaving `SinkIm`/`ThNewIm` at `dt_init` | **Not reproduced in solver:** `solve_trial` evaluates `DualPor` per `dt` trial so retries conserve mass and roll back cleanly; `DP-7` measures any retry delta against Fortran at Gate DP-1. | Flagged for triage (candidate SD). |
| **Q-2** | `OUTPUT.FOR:36-38` (`TLInf` `vB`) & `WATFLOW.FOR:377-378` (`Shift` `vBot`) omit `+SinkIm(1)*dx1/2.` | **Not reproduced:** `LowerBoundaryMode::prepare_step` reads `trial_sink[0]`, keeping lower-boundary flux consistent with `Reset` (`WATFLOW.FOR:223`). | Flagged for triage (candidate SD). |
| **Q-3** | `WATFLOW.FOR:1062-1068`: negative `iDualPor=2` clamp omits `QrIm` floor while `:1068` clamps `ThNewIm >= QrIm` | **Reproduced verbatim in `DualPor` kernel** per [ADR 0010](../../docs/decisions/0010-preserve-source-operation-order-and-precision.md) (matching [dual_domain.rs](../../crates/hydrus-core/src/solute_fortran_compat/dual_domain.rs)); any boundary mismatch if `ThNewIm` hits `QrIm` is surfaced in total `WaterBalance` residual. | Flagged for triage (candidate SD). |
| **Q-4** | `WATFLOW.FOR:1054-1055`: asymmetric `0.001`/`0.01` `hCritA` shutoff using entry `hNew(N)` | **Reproduced verbatim in `DualPor` kernel** (`iDualPor=2`). | Informational / faithful port. |
| **Q-5** | `INPUT.FOR:481-485`: `InitW` does not clamp initial `ThNewIm` to `[QrIm, QsIm]` | **Reproduced verbatim in `init_total_water_split`**; step 1 `DualPor` `:1068` clamps `ThNewIm` afterward. | Informational / faithful port. |
| **Q-6** | `OUTPUT.FOR:145-150` vs `:426,436-441`: `TLInf` `Volume` sums mobile+immobile whereas `SubReg` separates `Volume` and `VolumeIm` | **Clarified in API:** `WaterBalance` reports total storage change and immobile storage change explicitly (following `SubReg` separation). | Informational only (`lDensity=f`). |

---

## Evidence & Fixture Matrix (Waves 9–12)

1. **Pinned Fortran Reference Fixtures (`35.9.1`, `tools/run_dual_porosity_reference.py`, `reference/dual_porosity_fortran/`):**
   Generated with the SHA-256 verified `hydrus-reference` binary per [ADR 0003](../../docs/decisions/0003-isolate-and-authenticate-reference-and-verification-runs.md) and [reference/fortran_reference/README.md](../../reference/fortran_reference/README.md):
   - **DP-1 (`iDualPor=1`, wetting / positive exchange):** Mobile wetting front driving `SinkIm > 0`, immobile storage gain, and mobile sink response.
   - **DP-2 (`iDualPor=1`, drainage / reverse exchange):** Wet immobile matrix draining into drying mobile domain (`SinkIm < 0`, negative `DeltaTh` clamp).
   - **DP-3 (`iDualPor=1`, zero-exchange control):** `Omega = 0.0`, verifying `SinkIm = 0`, constant `theta_immobile`, and parity with single-domain `iModel=0`.
   - **DP-4 (`iDualPor=2`, head-driven wetting & drainage):** `ParD(11,M) > 0` exercising `FH`/`FK`, bidirectional `SinkIm`, and `hCritA` top-node shutoff.
   - **DP-5 (`iDualPor=2`, `KsIm = 0.0` floor):** Verifying `MATERIAL.FOR:28` `1.e-37` `Ks` floor behavior.
   - **DP-6 (`lInitW = .true.` & `NMat > 1`):** Verifying `InitW` proportional split and multi-material `MatNum` indexing.
   - **DP-7 (`WatFlow` retry step):** Coarse initial `dt` triggering Picard `MaxIt` retry (`dt -> dt/3`), measuring Q-1 delta for Gate DP-1 bounds analysis.
2. **Kernel Unit Tests (`35.9.2`, `hydraulics::dual_porosity`):** Exact `iDualPor=1,2` transfer & clamping, `1.e-37` `Ks` floor, `hCritA` shutoff, `InitDualPor` / `InitW` initializers, and typed rejection of `iModel=5` (Durner), `iModel=8` (dual-permeability), and invalid parameters.
3. **Solver Structural, Rollback, Allocation & Mass-Balance Tests (`35.10.1` & `35.11.1`):**
   - Rollback atomicity (`NonConverged` leaves `heads`, `water_contents`, `theta_immobile`, `time`, `accounting`, `atmospheric` bit-identical).
   - Zero heap allocations inside `advance_water_step` / `advance_atmospheric_step` for `iDualPor=1,2`; `iDualPor=0` and `iHyst>0` runs remain bit-identical and allocation-free.
   - Total-system mass-balance closure across multi-step and retried runs.
   - Cross-physics rejection (`iHyst>0`, heat/vapor, unsupported `iModel`).
4. **Measurement & Criteria Freeze (`35.11.1` -> Gate DP-1 -> `35.12.1`):** Measure first in `M8_DUAL_POROSITY_MEASUREMENT.md`, obtain **Gate DP-1** user approval, then freeze `reference/dual_porosity_fortran/criteria.json`, pin its SHA-256 in `dual_porosity_parity.rs`, and record `M8_DUAL_POROSITY_ACCEPTANCE.md`.

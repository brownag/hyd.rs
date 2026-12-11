# M7 Hysteresis (`iHyst=1,2,3`, `iKappa=±1`) Parity Measurement Report

- **Governing plan:** [EXECUTION_PLAN_35.md](../EXECUTION_PLAN_35.md) (D-4, D-5, Tasks `35.7.1`, `35.7.2`)
- **Contract:** [M7_HYSTERESIS_CONTRACT.md](M7_HYSTERESIS_CONTRACT.md)
- **Decision record:** [ADR 0025](../../docs/decisions/0025-water-only-hysteresis-with-rollback-safe-reversal-state.md)
- **Pinned Fortran executable (all 7 fixtures):** `af18ed72dbb7aaed33b56afabda5e3ec7d9c74952c8cec48b355a3a1595a9343`
- **Rust implementation:** `hydraulics::hysteresis` (`35.3.3` + `35.7.2`), `water_state.rs` & `water_solver.rs` (`35.6.1`, commit `8068f54`), `atmospheric.rs` (`35.7.2`); test harness [hysteresis_parity.rs](../../crates/hydrus-core/tests/hysteresis_parity.rs)
- **Structural & rollback command:** `cargo test -p hydrus-core --release --test hysteresis_parity` (`9 passed, 0 failed, 1 ignored`)
- **Measurement command:** `cargo test -p hydrus-core --release --test hysteresis_parity -- --ignored --nocapture measure_hysteresis_parity` (writes `.development/35.7.2/measurement.json` and `.development/35.7.2/measurement.txt`; untracked)
- **Gate:** input to **Gate H-1**. Nothing here asserts or freezes bounds (`criteria.json` is deferred to `35.8.1`).

---

## Run Cost

In `--release`, each case finishes in `1.6–5.4 ms` (`0.0016–0.0054 s`). The always-on test suite (`9 passed, 0 failed, 1 ignored`) finishes in `0.02 s`, and `measure_hysteresis_parity` (running replay, adaptive, and the 3 `picard-atm` diagnostics across all 7 cases) finishes in `0.06 s`.

---

## Structural Checks & Remediation Summary

### Passing Structural & Rollback Coverage (`9 passed, 0 failed, 1 ignored`)
- **Provenance pins (`fixtures_and_cases_match_pinned_hashes`):** All 7 fixture SHA-256 pins match `reference/hysteresis_fortran/fixtures/*.json`, all 7 manifests share `executable_sha256 = af18ed72dbb7aaed33b56afabda5e3ec7d9c74952c8cec48b355a3a1595a9343`, and all committed input decks (`SELECTOR.IN`, `PROFILE.DAT`, `ATMOSPH.IN`, `LEVEL_01.DIR`) match `manifest.input_sha256`.
- **All 7 cases complete (`iHyst = 1, 2, 3`):** All 5 Kool–Parker cases (`hyst_drain_i1`, `hyst_imbib_i1`, `hyst_imbib_i2`, `hyst_cycle_i1`, `hyst_cycle_i2`) and both Lenhard cases (`hyst_cycle_i3_air`, `hyst_cycle_i3_noair`) now complete cleanly in both Fortran `RUN_INF.OUT` step-schedule replay and adaptive `VaporTimestepController` mode, hitting every `time_points` target with `iterations >= 3` and finite outputs.
- **Qualitative hysteretic behavior:** `hyst_drain_i1` stays on `kappa = -1`; `hyst_imbib_i1` and `hyst_imbib_i2` stay on `kappa = +1` and diverge in hydraulic conductivity (`AKW = KsW/KsD = 0.6` vs `1.0`); `hyst_cycle_i1` and `hyst_cycle_i2` traverse both `-1` and `+1` branches; `hyst_cycle_i3_air` and `hyst_cycle_i3_noair` exercise Lenhard reversals (`kappa = ±1`), bounded entrapped air (`0 <= sarw`, `rswaw <= 1`), and valid 7-path stack indices (`ipsw in 1..=7`).
- **Atomic rollback & typed rejections:** Forced `NonConverged` after `max_iterations = 2` (exit gate `Iter >= 3`) and after `Iter == 2` reversal + `dt` retries preserves `WaterState` (including `HysteresisState` for both `KoolParker` and `Lenhard`) bit-identically (`state == original`); `WaterProductConfig::new_with_hysteresis` & `with_cross_physics` reject all unsupported selectors and cross-physics flags cleanly without mutating state.

### Resolved `iHyst = 3` Blockers (`35.7.2`) & Remaining Finding

1. **Blocker 1 — Resolved (`crates/hydrus-core/src/atmospheric.rs`):**
   - `top_flux_for_heads` now evaluates `top` and `previous` nodes through the active hysteretic evaluator (`evaluate_kool_parker_node` against `workspace.trial_hysteresis` or `evaluate_lenhard_node` against `state.hysteresis`) when hysteresis is active, keeping `iHyst = 0` on `input.materials[...].evaluate` unchanged.
   - `select_mode` now releases `PondedHead` back to `AtmosphericFlux` when `soil_flux` and `demand` have opposite signs (`WATFLOW.FOR:408` `vTop * rTop <= 0`) and `candidate_ponded_depth == 0.0`.
   - `advance_atmospheric_step_with_runoff` models `WLayer = false` decks (`ponded_depth` reset to `0.0` upon acceptance, plus `SetBC` `-0.01 * x_conv` unsaturated reset from `TIME.FOR:134-142` when switching from positive-head infiltration ponding to evaporation above a `FreeDrainage` column), and `hysteresis_parity.rs` adaptive mode retries `WaterStepError::Linear(_)` by cutting `dt / retry_factor` (`8` retries on `hyst_cycle_i3_air` at `t = 3.0` / `13.0` post-ponding transitions).
2. **Blocker 2 — Resolved (`crates/hydrus-core/src/hydraulics/hysteresis.rs`):**
   - `hawpath_select` clamps reversal-threshold comparisons (`phsw_eff`) to the recorded scanning frontier `node.rhsw[ipsw]` within `1e-10 * (1 + |frontier|)` when `commit_lenhard_node` left `rhsw[ipsw]` unchanged under ~1-ULP rounding (`asw == rasw[ipsw]`), keeping quiescent wetting-branch nodes (`hyst_cycle_i3_noair` step 2) on their active branch without relaxing genuine `SD-cand-6` inner-reversal guards.
3. **Finding 3 (Retained from `35.7.1`) — `UpperBoundary::Flux` frozen `BoundaryRow` (`crates/hydrus-core/src/water_solver.rs:1342`):**
   - Outside scope for `35.7.2`. On `hyst_drain_i1`, `hyst_imbib_i1`, and `hyst_imbib_i2` (`KodTop = -1`), `UpperBoundary::Flux` uses a caller-supplied `BoundaryRow` evaluated once per step at `h_old`, producing `norm_bal = 0.0404..0.1118` and `head max_abs = 9.23..31.66 cm`.
   - Running the same 3 cases via `UpperBoundary::Atmospheric` with non-triggering `critical_head` (`picard-atm` diagnostic) cuts `norm_bal` to **`1.66e-14..2.73e-14`** and reduces `head max_abs` by **21×–200×** to **`0.162..0.547 cm`**.

---

## Measured Parity: `NOD_INF.OUT` Fields (`iHyst = 1, 2, 3`)

All differences are `|Rust - Fortran|` across all printed `NOD_INF.OUT` time blocks (`105` rows for 5-block cases, `147` rows for 7-block cases, `189` rows for 9-block cases, `231` rows for 11-block cases). `Ratio` is `max_abs / peak_ref`.

### 1. Fortran Step-Schedule Replay (`replay`)

| Case | Steps (Retries) | Wall | `norm_bal` max | `head` max_abs (rel / ratio) | `moisture` max_abs (rel) | `k` max_abs (rel) | `c` max_abs (rel) | `flux` max_abs | `kappa` bad / total |
|---|--:|--:|--:|---|---|---|---|---|--:|
| `hyst_drain_i1` | 58 (0) | 0.0054 s | `4.04e-02` | `3.166e+01` (`0.179` / `0.179`) | `1.613e-02` (`0.0880`) | `2.476e-03` (`1.098`) | `1.617e-04` (`0.370`) | `8.530e-03` | `0 / 105` |
| `hyst_imbib_i1` | 107 (0) | 0.0030 s | `1.05e-01` | `9.232e+00` (`0.0901` / `0.0615`) | `5.752e-03` (`0.0361`) | `1.278e-03` (`0.434`) | `1.315e-04` (`0.168`) | `5.461e-03` | `0 / 105` |
| `hyst_imbib_i2` | 107 (0) | 0.0030 s | `1.12e-01` | `1.174e+01` (`0.103` / `0.0783`) | `7.137e-03` (`0.0429`) | `1.315e-03` (`0.520`) | `1.664e-04` (`0.200`) | `5.912e-03` | `0 / 105` |
| `hyst_cycle_i1` | 104 (0) | 0.0047 s | `3.79e-14` | `1.669e+00` (`0.0719` / `0.0167`) | `3.869e-03` (`0.0123`) | `1.734e-01` (`0.804`) | `1.167e-04` (`0.0483`) | `1.743e-02` | `1 / 189` |
| `hyst_cycle_i2` | 96 (0) | 0.0044 s | `1.40e-14` | `3.392e+01` (`0.109` / `0.109`) | `4.904e-03` (`0.0319`) | `7.052e-02` (`0.351`) | `7.272e-05` (`0.162`) | `2.630e-02` | `0 / 189` |
| `hyst_cycle_i3_air` | 162 (0) | 0.0044 s | `3.64e-02` | `1.245e+01` (`0.00840` / `0.00389`) | `2.193e-04` (`0.000616`) | `1.616e-03` (`0.0157`) | `7.977e-06` (`0.00692`) | `2.779e-02` | `0 / 231` |
| `hyst_cycle_i3_noair` | 85 (0) | 0.0032 s | `1.04e-05` | `7.857e-01` (`0.00254` / `0.000995`) | `2.052e-04` (`0.000915`) | `1.946e-04` (`0.0228`) | `4.433e-05` (`0.195`) | `9.000e-04` | `0 / 147` |

Notes:
- **`hyst_cycle_i1` `kappa` & `k`:** Single `kappa` mismatch (`t = 5.0 h, z = -16.0 cm`, Rust `+1` vs Fortran `-1`) on the `TolTh` deadband during evaporation explains `k max_abs = 0.1734`.
- **`hyst_cycle_i2` `head`:** `head max_abs = 33.92 cm` occurs at the dry surface (`t = 8.0 h, z = 0.0 cm`, Rust `-345.32 cm` vs Fortran `-311.41 cm`), where `dθ/dh ≈ 1e-4` amplifies `f32`-vs-`f64` scanning differences (`moisture max_abs = 4.90e-3`).
- **`hyst_cycle_i3_air` `head`, `kappa`, & `norm_bal`:** `head max_abs = 12.45 cm` occurs at `t = 24.0 h, z = 0.0 cm` where `ref = -3196.19 cm` (`0.39%` of peak head), with `0 / 231` `kappa` mismatches and `moisture max_abs = 2.19e-4`. `norm_bal = 3.64e-02` occurs on the post-ponding `SetBC` reset transition where `iHyst = 3` commits nonlinear `SW * QsD` without linearizing `trial_water`.

### 2. Adaptive Timestepping (`adaptive`)

| Case | Steps (Retries) | Wall | `norm_bal` max | `head` max_abs (rel) | `moisture` max_abs (rel) | `k` max_abs (rel) | `c` max_abs (rel) | `flux` max_abs | `kappa` bad / total |
|---|--:|--:|--:|---|---|---|---|---|--:|
| `hyst_drain_i1` | 57 (0) | 0.0018 s | `4.04e-02` | `3.179e+01` (`0.179`) | `1.621e-02` (`0.0884`) | `3.353e-03` (`1.104`) | `1.625e-04` (`0.372`) | `9.677e-03` | `0 / 105` |
| `hyst_imbib_i1` | 106 (0) | 0.0030 s | `1.05e-01` | `9.352e+00` (`0.0912`) | `5.868e-03` (`0.0366`) | `1.289e-03` (`0.441`) | `1.342e-04` (`0.171`) | `5.558e-03` | `0 / 105` |
| `hyst_imbib_i2` | 106 (0) | 0.0030 s | `1.12e-01` | `1.191e+01` (`0.104`) | `7.227e-03` (`0.0435`) | `1.326e-03` (`0.526`) | `1.699e-04` (`0.202`) | `6.014e-03` | `0 / 105` |
| `hyst_cycle_i1` | 115 (0) | 0.0049 s | `3.29e-14` | `5.135e+00` (`0.0678`) | `3.307e-03` (`0.0105`) | `1.735e-01` (`12.01`) | `7.104e-04` (`1.804`) | `1.743e-02` | `2 / 189` |
| `hyst_cycle_i2` | 108 (0) | 0.0047 s | `1.33e-14` | `3.727e+01` (`0.120`) | `4.998e-03` (`0.0347`) | `6.882e-02` (`0.374`) | `6.708e-04` (`1.746`) | `2.630e-02` | `1 / 189` |
| `hyst_cycle_i3_air` | 139 (8) | 0.0043 s | `1.69e-02` | `2.369e+02` (`0.0741`) | `1.065e-03` (`0.00758`) | `2.792e-03` (`0.361`) | `5.869e-04` (`0.528`) | `2.769e-02` | `0 / 231` |
| `hyst_cycle_i3_noair` | 84 (0) | 0.0031 s | `1.04e-05` | `7.723e+00` (`0.0251`) | `1.414e-03` (`0.0104`) | `4.882e-04` (`0.206`) | `1.892e-05` (`0.0420`) | `3.620e-03` | `0 / 147` |

### 3. `picard-atm` Diagnostic on `KodTop = -1` Cases (Replay, Picard-Updated Upper Flux Row)

| Case | Steps | Wall | `norm_bal` max | `head` max_abs (rel / ratio) | `moisture` max_abs (rel) | `k` max_abs (rel) | `c` max_abs (rel) | `flux` max_abs | `kappa` bad / total |
|---|--:|--:|--:|---|---|---|---|---|--:|
| `hyst_drain_i1` | 58 | 0.0016 s | `1.66e-14` | `1.620e-01` (`0.00146` / `0.000915`) | `1.934e-04` (`0.000782`) | `2.608e-04` (`0.00505`) | `2.768e-06` (`0.00200`) | `7.544e-03` | `0 / 105` |
| `hyst_imbib_i1` | 107 | 0.0027 s | `2.62e-14` | `4.359e-01` (`0.00396` / `0.00291`) | `2.489e-04` (`0.00165`) | `8.938e-05` (`0.0152`) | `6.422e-06` (`0.00656`) | `4.655e-04` | `0 / 105` |
| `hyst_imbib_i2` | 107 | 0.0028 s | `2.73e-14` | `5.466e-01` (`0.00492` / `0.00364`) | `2.856e-04` (`0.00167`) | `8.254e-05` (`0.0184`) | `7.118e-06` (`0.00804`) | `4.513e-04` | `0 / 105` |

---

## Measured Parity: `T_LEVEL.OUT` & `BALANCE.OUT` (Replay)

| Case | `t_level.h_top` max_abs (rel) | `t_level.v_top` max_abs | `t_level.v_bot` max_abs | `t_level.volume` max_abs (rel) | `kod_t` bad | `balance.w_volume` max_abs (rel) |
|---|---|---|---|---|--:|---|
| `hyst_drain_i1` (flux) | `3.166e+01` (`0.179`) | `0.0` | `2.078e-03` | `7.805e-02` (`0.0156`) | 0 | `7.798e-02` (`0.0156`) |
| `hyst_drain_i1` (`picard-atm`) | `1.585e-01` (`0.00133`) | `0.0` | `1.082e-03` | `2.618e-03` (`0.000498`) | 0 | `2.773e-03` (`0.000553`) |
| `hyst_imbib_i1` (flux) | `4.702e+00` (`0.0776`) | `0.0` | `1.285e-07` | `4.563e-02` (`0.0120`) | 0 | `4.575e-02` (`0.0118`) |
| `hyst_imbib_i1` (`picard-atm`) | `1.302e-01` (`0.00292`) | `0.0` | `1.285e-07` | `4.020e-05` (`0.0000147`) | 0 | `1.175e-04` (`0.0000419`) |
| `hyst_imbib_i2` (flux) | `4.745e+00` (`0.0865`) | `0.0` | `1.097e-07` | `4.793e-02` (`0.0126`) | 0 | `4.805e-02` (`0.0124`) |
| `hyst_imbib_i2` (`picard-atm`) | `1.335e-01` (`0.00285`) | `0.0` | `1.097e-07` | `4.020e-05` (`0.0000147`) | 0 | `1.183e-04` (`0.0000422`) |
| `hyst_cycle_i1` (`atm`) | `8.306e-01` (`0.0177`) | `0.0` | `2.787e-07` | `6.073e-05` (`0.0000102`) | 0 | `3.720e-04` (`0.0000652`) |
| `hyst_cycle_i2` (`atm`) | `3.392e+01` (`0.109`) | `0.0` | `1.394e-07` | `5.723e-05` (`0.00000953`) | 0 | `3.704e-04` (`0.0000550`) |
| `hyst_cycle_i3_air` (`atm` runoff) | `1.246e+01` (`1.476`) | `2.187e-02` | `1.439e-02` | `2.300e-03` (`0.000310`) | 1 | `1.159e-03` (`0.000165`) |
| `hyst_cycle_i3_noair` (`atm` runoff) | `7.847e-01` (`0.000994`) | `1.060e-03` | `5.098e-08` | `5.123e-05` (`0.0000196`) | 0 | `4.845e-05` (`0.0000199`) |

---

## Gate H-1 Bounds Table (All 7 Cases: `iHyst = 1, 2, 3`)

All 7 cases now run end-to-end in both `replay` and `adaptive` modes. Observed maxima across all 7 cases (`replay` / `adaptive`) and candidate Gate H-1 bounds (`~1.25×` headroom, deferred to `35.8.1` `criteria.json` freeze upon approval):

| Scope / Option | `head` (`NOD_INF` / `h_top`) | `moisture` | `k` | `c` | `flux` (`NOD_INF` / `v_bot` / `v_top`) | `volume` (`t_level` / `w_volume`) | `kappa` mismatches | `norm_bal` |
|---|---|---|---|---|---|---|---|---|
| **Observed `replay` max (all 7 as-is)** | `33.92` (`0.179 * \|ref\|` on flux; `0.109 * \|ref\|` on atm) | `0.0161` | `0.1734` | `1.66e-4` | `0.0278` | `0.0781` | `1 / 189` (`0` on `iHyst=2,3`) | `0.112` (flux) / `0.0364` (`i3_air`) / `3.79e-14` (`i1,2` atm) |
| **Observed `adaptive` max (all 7 as-is)** | `236.9` (`0.0741 * \|ref\|` at `-3196 cm`; `0.179 * \|ref\|` on flux) | `0.0162` | `0.1735` | `7.10e-4` | `0.0277` | `0.0112` (`w_volume`) | `2 / 189` (`0` on `iHyst=3`) | `0.112` (flux) / `0.0169` (`i3_air`) / `3.29e-14` (`i1,2` atm) |
| **Gate H-1 Option A1 (Recommended: Freeze all 7 as-is)** | `replay`: `max(2.0, 0.23 * \|ref\|)`; `adaptive`: `max(5.5, 0.23 * \|ref\|)` | `0.022` | `0.22` | `2.5e-4` (`replay`) / `9.0e-4` (`adaptive`) | `0.035` | `0.10` (flux) / `0.015` (atm) | `<= 2` per case (`0` on `i3`) | `<= 0.15` (flux) / `<= 0.05` (`i3_air`) / `<= 1e-10` (`i1,2` atm, `i3_noair` `<= 1e-4`) |
| **Gate H-1 Option A2 (If `UpperBoundary::Flux` Picard fix lands before `35.8.1`)** | `replay`: `max(1.0, 0.14 * \|ref\|)`; `adaptive`: `max(6.5, 0.15 * \|ref\|)` | `0.0065` | `0.22` | `2.0e-4` (`replay`) / `9.0e-4` (`adaptive`) | `0.035` | `0.004` (`replay`) / `0.015` (`adaptive`) | `<= 2` per case (`0` on `i3`) | `<= 0.05` (`i3_air`) / `<= 1e-4` (`i3_noair`) / `<= 1e-10` (`iHyst=1,2`) |

**Recommendation for Gate H-1:** Approve **Option A1** (freezing all 7 cases `iHyst = 1, 2, 3` with explicit `replay`, `adaptive`, and `picard-atm` checks in `reference/hysteresis_fortran/criteria.json` at Task `35.8.1`), or schedule a separate `water_solver.rs` task for `UpperBoundary::Flux` Picard assembly if tighter `Option A2` bounds on `KodTop = -1` are desired before `35.8.1`.

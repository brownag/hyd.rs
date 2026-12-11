# M8 Dual-Porosity (`iDualPor=1,2`) Parity Measurement Report

- **Governing plan:** [EXECUTION_PLAN_35.md](../EXECUTION_PLAN_35.md) (D-4, D-5, Task `35.11.1`)
- **Contract:** [M8_DUAL_POROSITY_CONTRACT.md](M8_DUAL_POROSITY_CONTRACT.md)
- **Decision record:** [ADR 0026](../../docs/decisions/0026-water-only-dual-porosity-with-immobile-storage-rollback.md)
- **Pinned Fortran executable (all 7 fixtures):** `6d5c4137ce5281854a8a2f1f3eae7a401686404f4caf06b925f573fe2aca5f50`
- **Rust implementation:** `hydraulics::dual_porosity` (`35.9.2`), `water_state.rs` & `water_solver.rs` (`35.10.1`, commit `93a5094`); test harness [dual_porosity_parity.rs](../../crates/hydrus-core/tests/dual_porosity_parity.rs)
- **Structural & rollback command:** `cargo test -p hydrus-core --release --test dual_porosity_parity` (`12 passed, 0 failed, 1 ignored`)
- **Measurement command:** `cargo test -p hydrus-core --release --test dual_porosity_parity -- --ignored --nocapture measure_dual_porosity_parity` (writes `.development/35.11.1/measurement.json` and `.development/35.11.1/measurement.txt`; untracked)
- **Gate:** input to **Gate DP-1**. Nothing here asserts or freezes parity bounds (`criteria.json` is deferred to `35.12.1`).

---

## Run Cost

In `--release`, each `iDualPor = 1, 2` case finishes in `0.6–3.9 ms` (`0.0006–0.0039 s`). The entire always-on structural/rollback/mass-balance suite (`12 passed, 1 ignored`) finishes in `0.01 s`, and `measure_dual_porosity_parity` (running all 7 cases in `replay` and `adaptive` plus the 5 `picard-atm` diagnostics) finishes in `0.03 s`.

---

## Passing Structural, Rollback, Mass-Balance & Rejection Coverage (`12 passed`)

- **Provenance pins (`fixtures_and_cases_match_pinned_hashes`):** All 7 fixture SHA-256 pins match `reference/dual_porosity_fortran/fixtures/*.json`, all 7 manifests share `executable_sha256 = 6d5c4137ce5281854a8a2f1f3eae7a401686404f4caf06b925f573fe2aca5f50`, `i_model` (`6`/`7`), `i_dual_por` (`1`/`2`), `l_init_w`, and all committed input decks (`SELECTOR.IN`, `PROFILE.DAT`, `ATMOSPH.IN`, `LEVEL_01.DIR`) match `manifest.input_sha256`.
- **All 7 cases complete cleanly (`all_seven_dual_porosity_cases_complete_cleanly_in_adaptive_and_replay_modes`):** All 7 fixtures (`dp_1..dp_7`) complete cleanly with finite outputs and exact `time_points` alignment in both `replay` and `adaptive` modes.
- **Qualitative dual-porosity physics:**
  - `dp_1` (`iDualPor=1`, wetting): `immobile_storage_change > 0.1`, `immobile_transfer > 0.1`, mobile-to-immobile transfer matches immobile storage gain (`< 1e-5`).
  - `dp_2` (`iDualPor=1`, drainage): `immobile_storage_change < -0.1`, `immobile_transfer < -0.1`.
  - `dp_3` (`iDualPor=1`, `Omega = 0.0` control): `w_trans == 0.0`, constant `theta_immobile`, zero `immobile_storage_change` / `immobile_transfer`, and final `heads`/`water_contents` match single-domain `iModel = 0` bit-for-bit.
  - `dp_4` (`iDualPor=2`, head exchange + `ATMOSPH.IN` + `FreeDrainage`): `h_top = -1000 cm` (`hCritA`) shuts off surface `w_trans = 0.0` during initial evaporation (`t = 0.25, 0.5`), then exhibits positive surface transfer during infiltration (`t = 1.5`).
  - `dp_5` (`iDualPor=2`, `KsIm = 0.0`): uses `1e-37` `Ks` floor cleanly without NaN (`sum(|immobile_transfer|) < 1e-20`).
  - `dp_6` (`iDualPor=1`, `lInitW = true`, `NMat = 2`): `init_total_water_split` splits total water `0.25` (layer 1) and `0.35` (layer 2) across mobile+immobile domains.
  - `dp_7` (`iDualPor=1`, retry step): adaptive mode (`dt = 0.5, MaxIt = 8`) triggers Picard retries on step 1 (`retries > 0`, `dt < 0.5`) and completes cleanly.
- **Mass balance (`mass_balance_closes_across_multistep_and_retried_runs`):** Under `TolTh = 0.001`, `dp_4` has `max_absolute_balance_residual = 8.32e-6` (151-step cumulative residual `7.04e-5`) and `dp_6` `picard-atm` has `max_absolute_balance_residual = 2.17e-6`. Tightening `TolTh = 1e-8` on `dp_4` reduces per-step `absolute_residual < 1e-8` and cumulative residual `< 1e-7`; a multi-step retried `iDualPor=1` run closes with `absolute_residual < 1e-6` (`normalized_residual < 1e-4`, limited by `f32` `ThNewIm` ULP floor on short retried `dt`).
- **Atomic rollback & typed rejections:** Forced `NonConverged` (both `max_iterations = 1` and multi-retry `NonConverged`) on `iDualPor = 1` (`dp_1`) and `iDualPor = 2` (`dp_4`) leaves `WaterState` (including `theta_immobile`) bit-identical; `DualPorosityMode::from_legacy_model`, `WaterProductConfig::new_with_dual_porosity`, `new_with_physics`, `with_cross_physics`, `with_dual_porosity_physics_flags`, and mismatched `WaterWorkspace` reject `iModel = 5` (Durner), `iModel = 8` (dual-permeability), `iHyst > 0`, and all cross-physics flags cleanly without mutating state.

---

## Diagnostic Findings (Explaining Measured Deltas)

1. **`UpperBoundary::Flux` frozen `BoundaryRow` (`dp_1, dp_2, dp_3, dp_5, dp_6`):** As also observed in `M7_HYSTERESIS_MEASUREMENT.md`, `UpperBoundary::Flux` evaluates a caller-supplied `BoundaryRow` once at `h_old` (without `SinkIm` or Picard updates), whereas `picard-atm` (`UpperBoundary::Atmospheric` with non-triggering `critical_head`) re-assembles the Neumann top row and `trial_sink[top]` inside every Picard iteration. Running `picard-atm` cuts `head` `max_abs` by `4.7×–9.2×` on `dp_1, dp_3, dp_5, dp_6` (`1.00–2.00 cm -> 0.215–0.247 cm`) and `mobile_moisture` by `4.1×–5.0×`.
2. **Dirichlet placeholder `flux: 0.0` (`LowerBoundaryMode::FixedHead` on `dp_1, dp_2, dp_3, dp_5`; `UpperBoundary::Head` on `dp_7`):** `hydrus-core` leaves caller-supplied `flux` (`0.0`) in `report.face_fluxes` and `report.balance` for static Dirichlet boundaries (`norm_bal = 1.0`). Computing post-solve `WATFLOW.FOR` `Shift` / `OUTPUT.FOR:35-38` reaction fluxes (`flux_sh`, `v_bot_shift`, `v_top_shift`) from converged heads/water contents/conductivities/sink reduces `NOD_INF.OUT` `flux` errors from `0.816–1.240` down to `4.68e-4–6.83e-2`.
3. **`dp_2` step-1 Picard retry (`retries = 8` in `replay` vs `0` in Fortran):** `solve_trial` (`water_solver.rs:1146`) checks `head_residual <= TolH` even on unsaturated nodes, whereas `WATFLOW.FOR:111-118` sets `EpsH = 0` when `h < hSat`. Thus Rust retries at step 1 (`t = 0.05`) on `dp_2` (`122` substeps for `120` `RUN_INF.OUT` intervals, `max_replay_time_err = 0.0` at each interval target), producing a step-1 `v_bot_shift` delta (`0.734`) and a near-zero `t = 0.05` `cum_wtrans` relative ratio (`ref = -3.73e-10`).
4. **`dp_7` Q-1 retry delta (`replay` vs `adaptive`):** In `replay` (which starts at Fortran's retried `dt = 0.00617284`, 0 retries), Rust matches Fortran closely (`head = 0.2237 cm`, `mob = 2.95e-4`, `im = 7.81e-5`, `w_trans = 8.80e-5`, `cum_wtrans = 2.23e-4`). In `adaptive` (starting at `dt = 0.5`, triggering `retries = 5` on step 1 and re-evaluating `DualPor` at the retried `dt`, unlike Fortran **Q-1**), transient deltas are larger (`head = 1.627 cm`, `mob = 2.69e-3`, `im = 1.37e-3`, `w_trans = 6.08e-3`).
5. **`dp_4` `kod_t` transition (`kod_bad = 1 / 151`):** `dp_4` has `1` step (`t ~ 0.06` right at `hCritA = -1000 cm`) where `AtmosphericFlux` (`-4`) vs `PondedHead` (`4`) differs by one step from Fortran.

---

## Measured Parity: `NOD_INF.OUT` Fields (`dp_1..dp_7`)

All differences are `|Rust - Fortran|` across all printed `NOD_INF.OUT` blocks (`105` rows for 5-block cases, `147` rows for `dp_4`, `63` rows for `dp_7`). `ratio` is `max_abs / peak_ref`; `flux_sh` uses post-solve `Shift` Dirichlet boundary fluxes where static Dirichlet BCs apply.

### 1. Fortran Step-Schedule Replay (`replay`)

| Case | Steps (Retries) | Wall | `head` max_abs (rel / ratio) | `mob_theta` max_abs (rel) | `im_theta` max_abs (rel) | `w_trans` max_abs (ratio) | `flux` raw / `flux_sh` | `norm_bal` max |
|---|--:|--:|---|---|---|---|---|--:|
| `dp_1_model6_wetting` | 80 (0) | 0.0036 s | `1.003e+00` (`1.31e-02` / `1.00e-02`) | `1.585e-03` (`5.00e-03`) | `2.190e-04` (`1.23e-03`) | `3.244e-04` (`9.61e-03`) | `1.193e+00` / `9.692e-03` | `1.00e+00` |
| `dp_2_model6_drainage` | 122 (8) | 0.0027 s | `5.395e-01` (`8.22e-03` / `2.70e-03`) | `9.535e-04` (`3.11e-03`) | `1.814e-03` (`9.32e-03`) | `4.244e-03` (`5.06e-02`) | `8.156e-01` / `1.596e-02` | `1.00e+00` |
| `dp_3_model6_zero_exchange` | 80 (0) | 0.0010 s | `1.391e+00` (`4.04e-02` / `1.39e-02`) | `2.337e-03` (`7.23e-03`) | `2.468e-05` (`1.47e-04`) | `0.000e+00` (`0.00e+00`) | `1.047e+00` / `2.038e-02` | `1.00e+00` |
| `dp_4_model7_head_exchange` | 151 (0) | 0.0039 s | `2.214e+00` (`4.56e-03` / `2.21e-03`) | `2.246e-04` (`1.52e-03`) | `4.975e-04` (`8.55e-03`) | `5.767e-04` (`2.89e-02`) | `5.000e-03` / `5.000e-03` | `4.23e-03` |
| `dp_5_model7_kssim_zero` | 80 (0) | 0.0019 s | `1.391e+00` (`4.04e-02` / `1.39e-02`) | `2.337e-03` (`7.23e-03`) | `1.131e-06` (`1.44e-05`) | `8.789e-37` (`8.83e-02`) | `1.047e+00` / `2.038e-02` | `1.00e+00` |
| `dp_6_initw_layered` | 80 (0) | 0.0012 s | `2.002e+00` (`5.44e-03` / `5.40e-03`) | `3.833e-04` (`2.44e-03`) | `1.387e-04` (`1.48e-03`) | `7.348e-05` (`8.31e-03`) | `4.685e-04` / `4.685e-04` | `2.28e-01` |
| `dp_7_retry_step` | 47 (0) | 0.0008 s | `2.237e-01` (`1.17e-02` / `1.49e-03`) | `2.949e-04` (`7.05e-04`) | `7.812e-05` (`4.35e-04`) | `8.799e-05` (`1.16e-03`) | `1.240e+00` / `6.831e-02` | `1.00e+00` |

### 2. Adaptive Timestepping (`adaptive`)

| Case | Steps (Retries) | Wall | `head` max_abs (rel / ratio) | `mob_theta` max_abs (rel) | `im_theta` max_abs (rel) | `w_trans` max_abs (ratio) | `flux` raw / `flux_sh` | `norm_bal` max |
|---|--:|--:|---|---|---|---|---|--:|
| `dp_1_model6_wetting` | 40 (0) | 0.0006 s | `1.003e+00` (`1.30e-02` / `1.00e-02`) | `1.585e-03` (`5.00e-03`) | `1.057e-03` (`4.56e-03`) | `8.385e-04` (`2.48e-02`) | `1.193e+00` / `9.692e-03` | `1.00e+00` |
| `dp_2_model6_drainage` | 173 (6) | 0.0033 s | `1.192e+00` (`2.72e-02` / `5.96e-03`) | `1.794e-03` (`5.66e-03`) | `2.343e-03` (`1.20e-02`) | `6.647e-03` (`7.93e-02`) | `8.156e-01` / `3.758e-02` | `1.00e+00` |
| `dp_3_model6_zero_exchange` | 36 (0) | 0.0006 s | `1.391e+00` (`4.04e-02` / `1.39e-02`) | `2.337e-03` (`7.23e-03`) | `2.468e-05` (`1.47e-04`) | `0.000e+00` (`0.00e+00`) | `1.047e+00` / `2.038e-02` | `1.00e+00` |
| `dp_4_model7_head_exchange` | 37 (0) | 0.0013 s | `4.423e+01` (`5.13e-02` / `4.42e-02`) | `1.749e-03` (`1.49e-02`) | `1.394e-03` (`2.40e-02`) | `3.039e-03` (`1.53e-01`) | `3.091e-02` / `3.091e-02` | `3.57e-03` |
| `dp_5_model7_kssim_zero` | 36 (0) | 0.0010 s | `1.391e+00` (`4.04e-02` / `1.39e-02`) | `2.337e-03` (`7.23e-03`) | `1.131e-06` (`1.44e-05`) | `8.789e-37` (`8.83e-02`) | `1.047e+00` / `2.038e-02` | `1.00e+00` |
| `dp_6_initw_layered` | 64 (0) | 0.0010 s | `2.002e+00` (`5.44e-03` / `5.40e-03`) | `3.833e-04` (`2.44e-03`) | `1.419e-04` (`1.52e-03`) | `7.348e-05` (`8.31e-03`) | `4.708e-04` / `4.708e-04` | `2.28e-01` |
| `dp_7_retry_step` | 30 (5) | 0.0008 s | `1.627e+00` (`3.27e-01` / `1.08e-02`) | `2.686e-03` (`6.47e-03`) | `1.366e-03` (`8.03e-03`) | `6.077e-03` (`8.00e-02`) | `1.240e+00` / `6.831e-02` | `1.00e+00` |

### 3. `picard-atm` Diagnostic on `KodTop = -1, TopInf = f` Cases (`replay`)

| Case | Steps (Retries) | Wall | `head` max_abs (rel / ratio) | `mob_theta` max_abs (rel) | `im_theta` max_abs (rel) | `w_trans` max_abs (ratio) | `flux_sh` max_abs | `abs_res` max |
|---|--:|--:|---|---|---|---|--:|--:|
| `dp_1_model6_wetting` | 80 (0) | 0.0009 s | `2.150e-01` (`2.81e-03` / `2.15e-03`) | `3.881e-04` (`1.22e-03`) | `6.982e-05` (`3.41e-04`) | `1.213e-04` (`3.59e-03`) | `7.303e-03` | `3.08e-01` |
| `dp_2_model6_drainage` | 122 (8) | 0.0027 s | `4.028e-01` (`3.86e-03` / `2.01e-03`) | `4.863e-04` (`1.58e-03`) | `1.789e-03` (`9.20e-03`) | `4.304e-03` (`5.13e-02`) | `1.376e-02` | `1.01e-01` |
| `dp_3_model6_zero_exchange` | 80 (0) | 0.0011 s | `2.470e-01` (`3.39e-03` / `2.47e-03`) | `5.405e-04` (`1.67e-03`) | `2.468e-05` (`1.47e-04`) | `0.000e+00` (`0.00e+00`) | `4.853e-03` | `3.08e-01` |
| `dp_5_model7_kssim_zero` | 80 (0) | 0.0022 s | `2.470e-01` (`3.39e-03` / `2.47e-03`) | `5.405e-04` (`1.67e-03`) | `1.131e-06` (`1.44e-05`) | `8.382e-37` (`8.42e-02`) | `4.853e-03` | `3.08e-01` |
| `dp_6_initw_layered` | 80 (0) | 0.0011 s | `2.178e-01` (`7.60e-04` / `5.88e-04`) | `7.707e-05` (`4.27e-04`) | `4.881e-05` (`3.99e-04`) | `1.003e-05` (`1.13e-03`) | `4.685e-04` | `2.17e-06` |

---

## Measured Parity: `T_LEVEL.OUT` & `BALANCE.OUT` (`replay`)

| Case | `t_level.h_top` max_abs (rel) | `t_level.v_top` raw / `Shift` | `t_level.v_bot` raw / `Shift` | `t_level.volume` max_abs (rel) | `t_level.cum_wtrans` max_abs (ratio) | `kod_t` bad | `bal.w_volume` max_abs (rel) | `bal.w_volume_im` max_abs (rel) |
|---|---|---|---|---|---|--:|---|---|
| `dp_1_model6_wetting` | `1.159e+00` (`2.05e-02`) | `4.11e-07` / `4.11e-07` | `6.163e+00` / `1.133e-02` | `3.914e-03` (`6.64e-04`) | `4.118e-04` (`6.19e-04`) | 0 | `1.522e-03` (`3.61e-04`) | `3.943e-04` (`2.06e-04`) |
| `dp_2_model6_drainage` | `5.954e-01` (`1.45e-02`) | `3.95e-07` / `3.95e-07` | `3.484e+00` / `7.342e-01` | `1.881e-02` (`2.89e-03`) | `5.452e-03` (`7.15e-03`) | 0 | `6.451e-03` (`2.25e-03`) | `3.616e-03` (`2.13e-03`) |
| `dp_3_model6_zero_exchange` | `1.630e+00` (`4.30e-02`) | `3.37e-07` / `3.37e-07` | `6.163e+00` / `2.138e-02` | `6.202e-03` (`1.06e-03`) | `0.000e+00` (`0.00e+00`) | 0 | `2.966e-03` (`6.96e-04`) | `3.441e-05` (`2.03e-05`) |
| `dp_4_model7_head_exchange` | `5.191e+00` (`7.37e-03`) | `3.736e-03` / `3.736e-03` | `3.73e-11` / `3.73e-11` | `1.382e-04` (`7.99e-05`) | `3.746e-04` (`2.39e-02`) | 1 | `4.033e-04` (`3.18e-04`) | `3.682e-04` (`6.94e-04`) |
| `dp_5_model7_kssim_zero` | `1.630e+00` (`4.30e-02`) | `3.37e-07` / `3.37e-07` | `6.163e+00` / `2.138e-02` | `6.200e-03` (`1.26e-03`) | `4.860e-36` (`1.42e-02`) | 0 | `2.966e-03` (`6.96e-04`) | `3.973e-06` (`4.98e-06`) |
| `dp_6_initw_layered` | `2.007e+00` (`5.45e-03`) | `4.89e-08` / `4.89e-08` | `4.881e-04` / `4.881e-04` | `5.579e-04` (`1.85e-04`) | `1.569e-04` (`4.70e-03`) | 0 | `3.354e-04` (`1.75e-04`) | `1.594e-04` (`1.44e-04`) |
| `dp_7_retry_step` | `0.000e+00` (`0.00e+00`) | `1.860e+01` / `3.369e-02` | `1.985e-02` / `1.985e-02` | `1.007e-03` (`1.64e-04`) | `2.228e-04` (`2.51e-04`) | 0 | `7.968e-04` (`1.88e-04`) | `2.103e-04` (`1.10e-04`) |

---

## Bound Options for Gate DP-1

Unlike M7 hysteresis (where `iHyst=3` had active `src/` blockers), **all 7 dual-porosity cases (`dp_1..dp_7`, `iDualPor=1,2`) execute end-to-end cleanly** in both `replay` and `adaptive` modes. Below are the decision options for **Gate DP-1**:

| Option | Scope & Precondition | `head` (`NOD_INF` / `h_top`) | `mob_theta` | `im_theta` | `w_trans` | `flux_sh` (`NOD_INF` / `T_LEVEL`) | `w_volume` / `w_volume_im` / `volume` | `cum_wtrans` |
|---|---|---|---|---|---|---|---|---|
| **A (Recommended: Freeze all 7 cases as-is in `replay` + `adaptive` envelope)** | No `src/` changes needed. Uses `Shift`-reconstructed Dirichlet boundary fluxes (`flux_sh`, `v_bot_shift`, `v_top_shift`) and `replay` schedule for `T_LEVEL.OUT` (`~1.5×` current maxima across `dp_1..dp_7`). | `replay`: `max(0.5, 0.06*\|ref\|)` (`<= 5.5 cm` / `dp_4` `h_top=5.19`); `adaptive`: `max(2.5, 0.07*\|ref\|)` (`dp_4` `44.2 cm`) | `replay`: `0.0035`; `adaptive`: `0.004` | `replay`: `0.0025`; `adaptive`: `0.0035` | `replay`: `0.006`; `adaptive`: `0.009` | `NOD_INF`: `0.09`; `T_LEVEL`: `0.05` (non-retried) / `1.0` (`dp_2` retried step 1) | `replay`: `0.01 / 0.006 / 0.025`; `adaptive`: `0.015 / 0.015` | `max(1e-4, 0.03*peak_ref)` (`<= 0.008`) |
| **B (Remediate `UpperBoundary::Flux` Picard row + `EpsH` unsaturated gate first, then tighten)** | Same `src/` `UpperBoundary::Flux` Picard update as M7 Option A plus unsaturated `EpsH` alignment (`WATFLOW.FOR:111-118`) to eliminate `dp_2` step-1 retry; re-measure before `35.12.1`. | `~0.6 cm` (`dp_1,2,3,5,6,7`), `~5.5 cm` (`dp_4` `h_top`) | `~0.0008` | `~0.001` | `~0.001` | `~0.04` | `~0.003 / ~0.001` | `~0.001` |
| **C (`picard-atm` tight baseline on `KodTop=-1` + `replay` as-is on `dp_4, dp_7`)** | Freeze `picard-atm` for `dp_1,2,3,5,6` alongside standard `replay` for `dp_4,7` without `src/` edits (matches `M7` diagnostic split). | `0.6 cm` (`dp_1,2,3,5,6,7`), `5.5 cm` (`dp_4`) | `0.0008` | `0.0025` | `0.006` | `0.09` | `0.002 / 0.004 / 0.025` | `max(1e-4, 0.03*peak_ref)` |

**Recommendation for Gate DP-1:** Select **Option A** (freeze `reference/dual_porosity_fortran/criteria.json` across all 7 cases `dp_1..dp_7` in `35.12.1` using `replay` + `adaptive` bounds and `Shift`-reconstructed Dirichlet flux checks, plus `picard-atm` informative/asserted check if desired). Unlike M7 `iHyst=3`, there are zero `src/` blockers in G35, and if M7 Option A's `UpperBoundary::Flux` Picard fix lands later, `criteria.json` bounds can only tighten cleanly.

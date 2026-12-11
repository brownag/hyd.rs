# M7 Hysteresis (`iHyst=1,2,3`, `iKappa=±1`) Parity Measurement Report

- **Governing plan:** [EXECUTION_PLAN_35.md](../EXECUTION_PLAN_35.md) (D-4, D-5, Task `35.7.1`)
- **Contract:** [M7_HYSTERESIS_CONTRACT.md](M7_HYSTERESIS_CONTRACT.md)
- **Decision record:** [ADR 0025](../../docs/decisions/0025-water-only-hysteresis-with-rollback-safe-reversal-state.md)
- **Pinned Fortran executable (all 7 fixtures):** `af18ed72dbb7aaed33b56afabda5e3ec7d9c74952c8cec48b355a3a1595a9343`
- **Rust implementation:** `hydraulics::hysteresis` (`35.3.3`), `water_state.rs` & `water_solver.rs` (`35.6.1`, commit `8068f54`); test harness [hysteresis_parity.rs](../../crates/hydrus-core/tests/hysteresis_parity.rs)
- **Structural & rollback command:** `cargo test -p hydrus-core --release --test hysteresis_parity` (`7 passed, 0 failed, 3 ignored`)
- **Measurement command:** `cargo test -p hydrus-core --release --test hysteresis_parity -- --ignored --nocapture measure_hysteresis_parity` (writes `.development/35.7.1/measurement.json` and `.development/35.7.1/measurement.txt`; untracked)
- **Gate:** input to **Gate H-1**. Nothing here asserts or freezes bounds (`criteria.json` is deferred to `35.8.1`).

---

## Run Cost

In `--release`, each `iHyst = 1, 2` case finishes in `1.2–4.0 ms` (`0.0012–0.0040 s`). The entire always-on test suite (`7 passed, 3 ignored`) finishes in `0.02 s`, and `measure_hysteresis_parity` (running replay, adaptive, and the 3 `picard-atm` diagnostics) finishes in `0.04 s`.

---

## Structural Checks & Blockers Found

### Passing Structural & Rollback Coverage (`7 passed`)
- **Provenance pins (`fixtures_and_cases_match_pinned_hashes`):** All 7 fixture SHA-256 pins match `reference/hysteresis_fortran/fixtures/*.json`, all 7 manifests share `executable_sha256 = af18ed72dbb7aaed33b56afabda5e3ec7d9c74952c8cec48b355a3a1595a9343`, and all committed input decks (`SELECTOR.IN`, `PROFILE.DAT`, `ATMOSPH.IN`, `LEVEL_01.DIR`) match `manifest.input_sha256`.
- **Kool–Parker completion (`all_five_kool_parker_cases_complete_cleanly_in_adaptive_and_replay_modes`):** All 5 `iHyst = 1, 2` cases (`hyst_drain_i1`, `hyst_imbib_i1`, `hyst_imbib_i2`, `hyst_cycle_i1`, `hyst_cycle_i2`) complete in both Fortran `RUN_INF.OUT` step-schedule replay and adaptive `VaporTimestepController` mode, hitting every `time_points` target with `iterations >= 3` and finite outputs.
- **Qualitative hysteretic behavior:** `hyst_drain_i1` stays on `kappa = -1`; `hyst_imbib_i1` and `hyst_imbib_i2` stay on `kappa = +1` and diverge in hydraulic conductivity (`AKW = KsW/KsD = 0.6` vs `1.0`); `hyst_cycle_i1` and `hyst_cycle_i2` traverse both `-1` and `+1` branches.
- **Atomic rollback & typed rejections:** Forced `NonConverged` after `max_iterations = 2` (exit gate `Iter >= 3`) and after `Iter == 2` reversal + `dt` retries preserves `WaterState` (including `HysteresisState` for both `KoolParker` and `Lenhard`) bit-identically (`state == original`); `WaterProductConfig::new_with_hysteresis` & `with_cross_physics` reject all unsupported selectors and cross-physics flags cleanly without mutating state.

### Active `crates/hydrus-core/src/` Blockers & Findings (Out of Scope for `35.7.1`)

1. **Blocker 1 — `hyst_cycle_i3_air` (`PondedHead` in `crates/hydrus-core/src/atmospheric.rs:263`):**
   - **Failure:** Replay fails at step 9 (`t = 0.24824 h`, `dt = 0.062208 h`, `upper = AtmosphericFlux`) and adaptive fails at step 8 (`t = 0.25406 h`) with `WaterStepError::NonConverged`.
   - **Root cause:** When infiltration demand (`1.8 cm/h > KsD = 1.5 cm/h`) triggers `UpperBoundaryMode::PondedHead` (`h_top = 0.0` at step 7), `top_flux_for_heads` (`atmospheric.rs:263-279`) calls `input.materials[...].evaluate(...)` (which on `HystereticVanGenuchtenModel` delegates to the **main drying curve `ParD`**) instead of using the active hysteretic `evaluated_theta` / `evaluated_conductivity`. Overpredicting `theta_top` (`0.43` vs `0.36`) and `K_top` causes `select_mode` to ping-pong between `PondedHead` and `AtmosphericFlux` every Picard iteration until `dt` cuts hit `minimum_timestep`. (Already noted as a gotcha in `planning/tasks/35.6.1.report.md`.)

2. **Blocker 2 — `hyst_cycle_i3_noair` (1-ULP `hawpath_select` fallthrough in `crates/hydrus-core/src/hydraulics/hysteresis.rs:1458`):**
   - **Failure:** Replay and adaptive both fail at step 2 (`t = 0.05 h`) with `WaterStepError::Hydraulic(InvalidEvaluationDomain { name: "h_aw_drying_path", value: 199.99999999999991 })`.
   - **Root cause:** Quiescent bottom nodes initialized on the wetting branch (`iKappa = +1`, `h_old = -200.0`, `ipsw = 2`, `rhsw[2] = 200.0`) experience ~1-ULP tridiagonal solver rounding (`-199.99999999999989 -> -199.99999999999991`) in `f64`, triggering `haw > phsw` (`drying_entry`, advancing `ipsw1: 2 -> 3`) while `haw <= node.rhsw[2]` (`200.0`), hitting the strict `<`/`>` guard (`SD-cand-6`) in `hawpath_select`.

3. **Finding 3 — `UpperBoundary::Flux` frozen `BoundaryRow` (`crates/hydrus-core/src/water_solver.rs:1342`):**
   - On `hyst_drain_i1`, `hyst_imbib_i1`, and `hyst_imbib_i2` (`KodTop = -1`), `UpperBoundary::Flux` uses a caller-supplied `BoundaryRow` evaluated once per step at `h_old` (and without `-(theta_new - theta_old)*dx/dt`), rather than re-assembling the top flux row inside each Picard iteration like Fortran `SetBC` or `atmospheric.rs::top_row`.
   - This produces `max_normalized_balance_residual = 0.0404..0.1118` and `head max_abs = 9.23..31.66 cm`.
   - Running the exact same 3 cases via `UpperBoundary::Atmospheric` with non-triggering `critical_head` (`picard-atm` diagnostic, updating the Neumann top row inside every Picard iteration) cuts `norm_bal` to **`1.66e-14..2.73e-14`** and reduces `head max_abs` by **21×–200×** to **`0.162..0.547 cm`**.

---

## Measured Parity: `NOD_INF.OUT` Fields (`iHyst = 1, 2`)

All differences are `|Rust - Fortran|` across all printed `NOD_INF.OUT` time blocks (`105` rows for 5-block cases, `189` rows for 9-block cases). `Ratio` is `max_abs / peak_ref`.

### 1. Fortran Step-Schedule Replay (`replay`)

| Case | Steps (Retries) | Wall | `norm_bal` max | `head` max_abs (rel / ratio) | `moisture` max_abs (rel) | `k` max_abs (rel) | `c` max_abs (rel) | `flux` max_abs | `kappa` bad / total |
|---|--:|--:|--:|---|---|---|---|---|--:|
| `hyst_drain_i1` | 58 (0) | 0.0039 s | `4.04e-02` | `3.166e+01` (`0.179` / `0.179`) | `1.613e-02` (`0.0880`) | `2.476e-03` (`1.098`) | `1.617e-04` (`0.370`) | `8.530e-03` | `0 / 105` |
| `hyst_imbib_i1` | 107 (0) | 0.0023 s | `1.05e-01` | `9.232e+00` (`0.0901` / `0.0615`) | `5.752e-03` (`0.0361`) | `1.278e-03` (`0.434`) | `1.315e-04` (`0.168`) | `5.461e-03` | `0 / 105` |
| `hyst_imbib_i2` | 107 (0) | 0.0023 s | `1.12e-01` | `1.174e+01` (`0.103` / `0.0783`) | `7.137e-03` (`0.0429`) | `1.315e-03` (`0.520`) | `1.664e-04` (`0.200`) | `5.912e-03` | `0 / 105` |
| `hyst_cycle_i1` | 104 (0) | 0.0035 s | `3.79e-14` | `1.669e+00` (`0.0719` / `0.0167`) | `3.869e-03` (`0.0123`) | `1.734e-01` (`0.804`) | `1.167e-04` (`0.0483`) | `1.743e-02` | `1 / 189` |
| `hyst_cycle_i2` | 96 (0) | 0.0033 s | `1.40e-14` | `3.392e+01` (`0.109` / `0.109`) | `4.904e-03` (`0.0319`) | `7.052e-02` (`0.351`) | `7.272e-05` (`0.162`) | `2.630e-02` | `0 / 189` |

Notes on `hyst_cycle_i1` and `hyst_cycle_i2` (both use `UpperBoundary::Atmospheric` with Picard-updated `top_row`):
- **`hyst_cycle_i1` `kappa` & `k`:** The single `kappa` mismatch (`t = 5.0 h, z = -16.0 cm`, Rust `+1` vs Fortran `-1`) occurs right on the `TolTh` deadband during evaporation, explaining `k max_abs = 0.1734` (`0.0422` vs `0.2156`, due to `iHyst=1`'s `1/AhW` shift when `kappa = +1`).
- **`hyst_cycle_i2` `head`:** `head max_abs = 33.92 cm` occurs at the dry surface (`t = 8.0 h, z = 0.0 cm`, Rust `-345.32 cm` vs Fortran `-311.41 cm`), where `dθ/dh ≈ 1e-4` amplifies small `f32`-vs-`f64` moisture/scanning-curve differences (`moisture max_abs = 4.90e-3`).

### 2. Adaptive Timestepping (`adaptive`)

| Case | Steps (Retries) | Wall | `norm_bal` max | `head` max_abs (rel) | `moisture` max_abs (rel) | `k` max_abs (rel) | `c` max_abs (rel) | `flux` max_abs | `kappa` bad / total |
|---|--:|--:|--:|---|---|---|---|---|--:|
| `hyst_drain_i1` | 57 (0) | 0.0014 s | `4.04e-02` | `3.179e+01` (`0.179`) | `1.621e-02` (`0.0884`) | `3.353e-03` (`1.104`) | `1.625e-04` (`0.372`) | `9.677e-03` | `0 / 105` |
| `hyst_imbib_i1` | 106 (0) | 0.0023 s | `1.05e-01` | `9.352e+00` (`0.0912`) | `5.868e-03` (`0.0366`) | `1.289e-03` (`0.441`) | `1.342e-04` (`0.171`) | `5.558e-03` | `0 / 105` |
| `hyst_imbib_i2` | 106 (0) | 0.0023 s | `1.12e-01` | `1.191e+01` (`0.104`) | `7.227e-03` (`0.0435`) | `1.326e-03` (`0.526`) | `1.699e-04` (`0.202`) | `6.014e-03` | `0 / 105` |
| `hyst_cycle_i1` | 115 (0) | 0.0037 s | `3.29e-14` | `5.135e+00` (`0.0678`) | `3.307e-03` (`0.0105`) | `1.735e-01` (`12.01`) | `7.104e-04` (`1.804`) | `1.743e-02` | `2 / 189` |
| `hyst_cycle_i2` | 108 (0) | 0.0035 s | `1.33e-14` | `3.727e+01` (`0.120`) | `4.998e-03` (`0.0347`) | `6.882e-02` (`0.374`) | `6.708e-04` (`1.746`) | `2.630e-02` | `1 / 189` |

### 3. `picard-atm` Diagnostic on `KodTop = -1` Cases (Replay, Picard-Updated Upper Flux Row)

| Case | Steps | Wall | `norm_bal` max | `head` max_abs (rel / ratio) | `moisture` max_abs (rel) | `k` max_abs (rel) | `c` max_abs (rel) | `flux` max_abs | `kappa` bad / total |
|---|--:|--:|--:|---|---|---|---|---|--:|
| `hyst_drain_i1` | 58 | 0.0012 s | `1.66e-14` | `1.620e-01` (`0.00146` / `0.000915`) | `1.934e-04` (`0.000782`) | `2.608e-04` (`0.00505`) | `2.768e-06` (`0.00200`) | `7.544e-03` | `0 / 105` |
| `hyst_imbib_i1` | 107 | 0.0021 s | `2.62e-14` | `4.359e-01` (`0.00396` / `0.00291`) | `2.489e-04` (`0.00165`) | `8.938e-05` (`0.0152`) | `6.422e-06` (`0.00656`) | `4.655e-04` | `0 / 105` |
| `hyst_imbib_i2` | 107 | 0.0021 s | `2.73e-14` | `5.466e-01` (`0.00492` / `0.00364`) | `2.856e-04` (`0.00167`) | `8.254e-05` (`0.0184`) | `7.118e-06` (`0.00804`) | `4.513e-04` | `0 / 105` |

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

---

## Bound Options for Gate H-1

Because the two `iHyst = 3` cases (`hyst_cycle_i3_air`, `hyst_cycle_i3_noair`) are blocked in `src/` and `UpperBoundary::Flux` lacks Picard row updates, **no bounds should be frozen for `iHyst = 3` yet**. Below are the decision options for **Gate H-1**:

| Option | Scope & Precondition | `head` (`NOD_INF` / `h_top`) | `moisture` | `k` | `c` | `flux` (`NOD_INF` / `v_bot`) | `volume` | `norm_bal` |
|---|---|---|---|---|---|---|---|---|
| **A (Recommended: Remediate before `35.8.1`)** | Patch `atmospheric.rs:263` (`top_flux_for_heads`), `hysteresis.rs:1458` (`hawpath_select` ULP tolerance), and Picard-updated `UpperBoundary::Flux` first, then re-measure all 7 cases (`iHyst = 1,2,3`). | TBD after `iHyst=3` measurement (`iHyst=1,2` `picard-atm` + `cycle` max is `0.55 cm` / `33.9 cm` at dry surface) | `~0.006` (current `iHyst=1,2` max `4.9e-3`) | `~0.20` (1-step reversal edge) | `~2e-4` | `~0.03` | `~0.004` | `<= 1e-10` |
| **B (`iHyst = 1, 2` tight post-`Flux`-fix only)** | Freeze `iHyst = 1, 2` only after fixing `UpperBoundary::Flux` (without `iHyst = 3`). | `max(0.75, 0.15*|ref|)` | `0.006` | `0.20` | `1.5e-4` | `0.03` | `0.004` | `<= 1e-10` |
| **C (`iHyst = 1, 2` as-is baseline)** | Freeze `iHyst = 1, 2` against current `src/` without patching `UpperBoundary::Flux` (`~1.25×` current maxima). | `max(2.0, 0.23*|ref|)` | `0.022` | `0.22` | `2.5e-4` | `0.035` | `0.10` | `0.15` (flux) / `1e-10` (atm) |

**Recommendation for Gate H-1:** Select **Option A** — schedule a focused remediation task for the two `iHyst = 3` `src/` blockers (`atmospheric.rs:263` and `hysteresis.rs:1458`) and the `UpperBoundary::Flux` Picard update (`water_solver.rs:1342`), re-run `measure_hysteresis_parity` on all 7 cases (`iHyst = 1, 2, 3`), and then freeze `reference/hysteresis_fortran/criteria.json` in Task `35.8.1`.

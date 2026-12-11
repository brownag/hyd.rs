# M7 Hysteresis (`iHyst = 1, 2, 3`, `iKappa = ±1`) Acceptance Record

Status: **accepted with documented exceptions, 2026-12-11, on `criteria.json` v1 (`Gate H-1`, Option A1; orchestration 35, task `35.8.1`). Goal G29 is Completed.**

Basis: [M7_HYSTERESIS_CONTRACT.md](M7_HYSTERESIS_CONTRACT.md) (SHA-256 `ebba9d2663f55df4c5721662811a3ea55cece8b2b31f4fd9332034ce39344286`), [M7_HYSTERESIS_AUDIT.md](M7_HYSTERESIS_AUDIT.md), [M7_HYSTERESIS_MEASUREMENT.md](M7_HYSTERESIS_MEASUREMENT.md) (task `35.7.2`), [ADR 0025](../../docs/decisions/0025-water-only-hysteresis-with-rollback-safe-reversal-state.md), [EXECUTION_PLAN_35.md](../EXECUTION_PLAN_35.md) (D-4, D-5), [STATE_35.md](../STATE_35.md), and frozen [criteria.json](../../reference/hysteresis_fortran/criteria.json) (SHA-256 `0c3566455acf247d53dd5fcef6ec76b704b5ca9f6416221e8c533b648d54610e`).

## Accepted Selection

| Item | Accepted value |
|---|---|
| Hydraulic model | Single-domain van Genuchten–Mualem (`iModel = 0`, analytical `f64`, no `lTable`) with hysteresis (`iHyst = 1, 2, 3`, `iKappa ∈ {-1, +1}`) |
| Formulations | `iHyst = 1` (Kool–Parker retention-only, `AKW = 1`), `iHyst = 2` (Kool–Parker retention + conductivity, `AKW = KsW / KsD`), and `iHyst = 3` (Lenhard 7-path K–S–P scanning with entrapped air `SARW` / `RSWAW`) |
| Boundaries exercised | `UpperBoundary::Flux` (`KodTop = -1`), `UpperBoundary::Atmospheric` (`WLayer = true` ponding and `WLayer = false` runoff/`SetBC` reset via [atmospheric.rs](../../crates/hydrus-core/src/atmospheric.rs)), `UpperBoundary::Head`; `LowerBoundaryMode::FreeDrainage`, `PrescribedFlux`, `FixedHead` |
| State & rollback | Dynamic `node_count >= 3` via opt-in `WaterState::with_hysteresis` ([water_state.rs](../../crates/hydrus-core/src/water_state.rs)) and `WaterWorkspace::with_hysteresis` ([water_solver.rs](../../crates/hydrus-core/src/water_solver.rs)) with atomic snapshot/restore across `dt` retries and `NonConverged`, zero inner-loop allocations, and `iHyst = 0` bit-identical invariance |
| Picard sequencing | `Iter >= 3` exit gate (`max_iterations >= 3`), `Iter == 2` Kool–Parker reversal update (`iHyst = 1, 2`), read-only `iKod = 2` trial evaluation + post-convergence `iKod = 3` `UpdateHyst` (`iHyst = 3`) in [hysteresis.rs](../../crates/hydrus-core/src/hydraulics/hysteresis.rs) |

## Rejected & Out-of-Scope Combinations

Per Plan 35 D-4, [ADR 0025](../../docs/decisions/0025-water-only-hysteresis-with-rollback-safe-reversal-state.md), and [ADR 0021](../../docs/decisions/0021-couple-heat-transport-one-way-after-the-accepted-water-step-and-reject-unsupported-heat-configurations.md), all unsupported selectors and cross-physics combinations fail with typed errors (`HydraulicError` / `WaterStepError`) without mutating state:

- `HysteresisMode::from_i32`, `InitialBranch::from_i32`, and `WaterProductConfig::new_with_hysteresis`: reject non-van-Genuchten `iModel != 0` (including dual-porosity/dual-permeability `iModel = 6, 8`), `domain_count != 1`, `iHyst` outside `0..=3`, and `iKappa` outside `{-1, +1}`.
- `WaterProductConfig::with_cross_physics`: rejects `lChem`, `lTemp`, `lVapor`, `lMeteo`, and `iDualPor > 0` when `iHyst > 0`.
- `HystereticVanGenuchtenParameters::validate` & Lenhard domain guards: reject non-finite or invalid wetting parameters (`qr >= qs_w`, `qs_w > qs_d`, `alpha_w <= 0`, `ks_w < 0`, `ks_d == 0 && ks_w > 0`) and invalid Lenhard states (`PERMW ∉ [0, 1]`, `RSW >= 1.0`, unmatched exact inner-reversal point `InvalidHysteresisDomain`).
- `advance_water_step`: rejects mismatched `WaterWorkspace` mode (`WaterStepError::InvalidWorkspace`) or mismatched `WaterState` / material hysteresis presence (`WaterStepError::InvalidState`) before mutating state.

## Evidence & Frozen Criteria (`Gate H-1`, Option A1)

All 7 pinned Fortran fixtures (`hyst_drain_i1`, `hyst_imbib_i1`, `hyst_imbib_i2`, `hyst_cycle_i1`, `hyst_cycle_i2`, `hyst_cycle_i3_air`, `hyst_cycle_i3_noair`) share pinned `executable_sha256 = af18ed72dbb7aaed33b56afabda5e3ec7d9c74952c8cec48b355a3a1595a9343` and committed input decks verified by SHA-256.

| Mode & File | Field / Check | Frozen Bound (`criteria.json` v1) | Measured Max Across All 7 Cases |
|---|---|---|---|
| `replay` `NOD_INF.OUT` | `head` | `max(2.0, 0.23 * \|ref\|)` | `33.92 cm` (`hyst_cycle_i2`, `rel = 0.1089`; max `rel = 0.1788` on `hyst_drain_i1`) |
| `replay` `NOD_INF.OUT` | `moisture` | `0.022` | `1.613e-2` (`hyst_drain_i1`) |
| `replay` `NOD_INF.OUT` | `k` | `0.22` | `1.734e-1` (`hyst_cycle_i1`) |
| `replay` `NOD_INF.OUT` | `c` | `2.5e-4` | `1.664e-4` (`hyst_imbib_i2`) |
| `replay` `NOD_INF.OUT` | `flux` | `0.035` | `2.779e-2` (`hyst_cycle_i3_air`) |
| `replay` `NOD_INF.OUT` | `kappa_mismatches` | `<= 2` (`0` on `iHyst = 3`) | `1 / 189` (`hyst_cycle_i1`), `0` on `iHyst = 2, 3` |
| `replay` `BALANCE.OUT` | `w_volume` | `0.10` (`flux`) / `0.015` (`atm`) | `7.798e-2` (`flux`) / `1.159e-3` (`atm`) |
| `replay` `BALANCE.OUT` | `top_flux` / `bot_flux` | `0.035` / `0.035` | `2.361e-2` / `2.779e-2` |
| `replay` `T_LEVEL.OUT` | `h_top` | `max(2.0, 0.23 * \|ref\|)` | `33.92 cm` (`hyst_cycle_i2`, `rel = 0.1089`; `hyst_cycle_i3_air` small-head diff `0.248 <= 2.0`) |
| `replay` `T_LEVEL.OUT` | `v_top` / `v_bot` | `0.035` / `0.035` | `2.187e-2` / `1.439e-2` |
| `replay` `T_LEVEL.OUT` | `volume` | `0.10` (`flux`) / `0.015` (`atm`) | `7.805e-2` (`flux`) / `2.300e-3` (`atm`) |
| `replay` / `adaptive` | `norm_bal` | `0.15` (`flux`) / `0.05` (`i3_air`) / `1e-4` (`i3_noair`) / `1e-10` (`i1,2` atm) | `0.1118` (`flux`) / `0.03638` (`i3_air`) / `1.043e-5` (`i3_noair`) / `3.790e-14` (`i1,2` atm) |
| `adaptive` `NOD_INF.OUT` | `head` | `max(5.5, 0.23 * \|ref\|)` | `236.9 cm` (`hyst_cycle_i3_air`, `rel = 0.0741`); `hyst_cycle_i1` `5.135 cm <= 5.5` |
| `adaptive` `NOD_INF.OUT` | `moisture` | `0.022` | `1.621e-2` (`hyst_drain_i1`) |
| `adaptive` `NOD_INF.OUT` | `k` | `0.22` | `1.735e-1` (`hyst_cycle_i1`) |
| `adaptive` `NOD_INF.OUT` | `c` | `9.0e-4` | `7.104e-4` (`hyst_cycle_i1`) |
| `adaptive` `NOD_INF.OUT` | `flux` | `0.035` | `2.769e-2` (`hyst_cycle_i3_air`) |
| `adaptive` `NOD_INF.OUT` | `kappa_mismatches` | `<= 2` (`0` on `iHyst = 3`) | `2 / 189` (`hyst_cycle_i1`), `1 / 189` (`hyst_cycle_i2`), `0` on `iHyst = 3` |
| `adaptive` `BALANCE.OUT` | `w_volume` | `0.10` (`flux`) / `0.015` (`atm`) | `7.869e-2` (`flux`) / `1.124e-2` (`atm`) |
| `adaptive` `BALANCE.OUT` | `top_flux` / `bot_flux` | `0.035` / `0.035` | `2.361e-2` / `2.769e-2` |
| `picard_atm` (3 `KodTop=-1` cases) | `NOD_INF` / `T_LEVEL` / `BALANCE` / `norm_bal` | Verbatim Option A1 `replay` + `atm` bounds (`norm_bal <= 1e-10`, `volume <= 0.015`) | `head <= 0.547 cm`, `moisture <= 2.86e-4`, `k <= 2.61e-4`, `c <= 7.12e-6`, `w_volume <= 2.77e-3`, `kappa = 0`, `norm_bal <= 2.73e-14` |

### Tests & Commits

- Verification command: `cargo test -p hydrus-core --release --test hysteresis_parity` (**16 passed, 0 failed, 1 ignored** `measure_hysteresis_parity` measurement harness).
- Asserting parity tests in [hysteresis_parity.rs](../../crates/hydrus-core/tests/hysteresis_parity.rs): `criteria_pin_and_metadata_match_contract`, `replay_nod_inf_parity_passes_criteria`, `adaptive_nod_inf_parity_passes_criteria`, `replay_and_adaptive_balance_parity_passes_criteria`, `replay_t_level_parity_passes_criteria`, `replay_and_adaptive_norm_bal_passes_criteria`, and `picard_atm_diagnostic_parity_passes_criteria` alongside the 9 structural, qualitative physics, atomic rollback, and typed-rejection tests.
- Governing Plan 35 commits: `35.1.3` (`1775f3d`, `03388ae`), `35.2.2` (`66f41b1`, `66a6f1b`, `69187ee`), `35.3.2` (`58e731d`, `b68d3fe`), `35.3.3` (`2a6b687`, `98c4cd8`), `35.6.1` (`0b98de2`, `b977f11`), `35.7.1` (`afa3856`, `fe50e2f`), `35.7.2` (`fd0f1e1`, `f4e2670`), and `35.8.1` (criteria freeze, asserting tests, and acceptance record).

## Exceptions & Documented Differences

1. **`UpperBoundary::Flux` frozen `BoundaryRow` (`hyst_drain_i1`, `hyst_imbib_i1`, `hyst_imbib_i2`).** On `KodTop = -1` flux cases, `UpperBoundary::Flux` evaluates the caller-supplied `BoundaryRow` once per step at `h_old`, causing `norm_bal = 0.0404..0.1118` and `head max_abs = 9.23..31.66 cm` (`31.79 cm` adaptive). Running the same 3 cases via `UpperBoundary::Atmospheric` (`picard_atm` check) cuts `norm_bal` to `<= 2.73e-14` and `head max_abs` to `0.162..0.547 cm`.
2. **Analytical `f64` vs Fortran `f32` (`sngl`) & `TolTh` deadband `kappa` flips.** `hydrus-core` evaluates `iHyst = 1, 2, 3` analytically in `f64` without `GenMat` `f32` lookup tables (`ADR 0010`, `ADR 0025`), producing isolated `TolTh` deadband branch differences on `hyst_cycle_i1` (`1 / 189` `replay`, `2 / 189` `adaptive`) and `hyst_cycle_i2` (`1 / 189` `adaptive`).
3. **Atomic rollback on step retries (`SD-cand-2`).** Unlike `WATFLOW.FOR:137`, which leaves `AThS`, `ThRR`, `AKS`, and `ConR` mutated on `dt/3` retries, `WaterWorkspace::restore` atomically restores all `HysteresisState` fields on retry and `NonConverged` (`ADR 0025`).
4. **`hyst_cycle_i3_air` post-ponding `SetBC` reset & 1-step `kod_t` switch edge.** Under `WLayer = false`, `advance_atmospheric_step_with_runoff` resets `ponded_depth = 0.0` and applies `TIME.FOR:134-142` `-0.01 * x_conv` post-ponding evaporation initialization; `iHyst = 3` commits nonlinear `SW * QsD`, leaving `norm_bal = 0.0364` (`replay`) / `0.0169` with `8` linear retries (`adaptive`) and `1` switch-edge `kod_t` mismatch (`replay`).
5. **Lenhard `hawpath_select` 1-ULP frontier clamp.** `hawpath_select` clamps reversal-threshold comparisons to `node.rhsw[ipsw]` within `1e-10 * (1 + |frontier|)` when `commit_lenhard_node` leaves `rhsw[ipsw]` unchanged under ~1-ULP rounding (`hyst_cycle_i3_noair` step 2).

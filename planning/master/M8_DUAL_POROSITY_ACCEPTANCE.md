# M8 Dual-Porosity (`iDualPor = 1, 2`) Acceptance Record

Status: **accepted with documented exceptions, 2026-12-11, on `criteria.json` v1 (`Gate DP-1`, Option A; orchestration 35, task `35.12.1`). Goal G35 is Completed.**

Basis: [M8_DUAL_POROSITY_CONTRACT.md](M8_DUAL_POROSITY_CONTRACT.md) (SHA-256 `c23a78100de2b0e7bc9c5565b1f8770c70575e67bfa576b67f231f70ec34d17c`), [M8_DUAL_POROSITY_AUDIT.md](M8_DUAL_POROSITY_AUDIT.md), [M8_DUAL_POROSITY_MEASUREMENT.md](M8_DUAL_POROSITY_MEASUREMENT.md) (task `35.11.1`), [ADR 0026](../../docs/decisions/0026-water-only-dual-porosity-with-immobile-storage-rollback.md), [EXECUTION_PLAN_35.md](../EXECUTION_PLAN_35.md) (D-4, D-5, D-6), [STATE_35.md](../STATE_35.md), and frozen [criteria.json](../../reference/dual_porosity_fortran/criteria.json) (SHA-256 `aba491cd7daf231cb43fe512a7913eafda99dc23f0c6e56da50f72a2515eac5c`).

## Accepted Selection

| Item | Accepted value |
|---|---|
| Hydraulic model | Single-domain van Genuchten–Mualem (`iModel = 0`) mobile domain coupled to immobile storage (`iDualPor = 1, 2`; legacy `iModel = 6, 7`) |
| Transfer formulations | `iDualPor = 1` (water-content transfer `Omega * (Se - SeIm)`) and `iDualPor = 2` (head-based transfer using immobile `FH`/`FK`, `1e-37` `KsIm` floor) |
| Initialization | Equilibrium initialization (`lInitW = false`, `init_dual_por_equilibrium`) and proportional total-water split (`lInitW = true`, `init_total_water_split`) |
| Boundaries exercised | `UpperBoundary::Head`, `Flux`, `Atmospheric` (`hCritA` shutoff); `LowerBoundaryMode::FixedHead`, `FreeDrainage` |
| State & rollback | Opt-in `WaterState::new_dual_porosity` and `WaterWorkspace::new_dual_porosity` with atomic snapshot/restore across `dt` retries and `NonConverged`, zero inner-loop allocations |
| Mass accounting | Total-system mobile + immobile storage change minus external boundary flux and root sink |

## Rejected & Out-of-Scope Combinations

Per Plan 35 D-4, [ADR 0026](../../docs/decisions/0026-water-only-dual-porosity-with-immobile-storage-rollback.md), and [ADR 0021](../../docs/decisions/0021-couple-heat-transport-one-way-after-the-accepted-water-step-and-reject-unsupported-heat-configurations.md), all unsupported selectors and cross-physics combinations fail with typed errors (`HydraulicError` / `WaterStepError`) without mutating state:

- `DualPorosityMode::from_legacy_model` and `WaterProductConfig::new_with_dual_porosity`: reject Durner bimodal (`iModel = 5`), dual-permeability (`iModel = 8`), unsupported retention models (`-1, 1..4, 9`), and `domain_count != 1`.
- `WaterProductConfig::new_with_physics`, `with_cross_physics`, and `with_dual_porosity_physics_flags`: reject `iHyst > 0`, `lChem`, `lTemp`, `lVapor`, `lMeteo`, `lDensity`, `lCentrif`, `lWDep`, and `TauW > 0`.
- `advance_water_step`: rejects mismatched single-domain `WaterWorkspace` (`WaterStepError::InvalidWorkspace`) before mutating `WaterState`.
- [dual_domain.rs](../../crates/hydrus-core/src/solute_fortran_compat/dual_domain.rs) remains separate for M5 solute compatibility.

## Evidence & Frozen Criteria (`Gate DP-1`, Option A)

All 7 pinned Fortran fixtures (`dp_1_model6_wetting`, `dp_2_model6_drainage`, `dp_3_model6_zero_exchange`, `dp_4_model7_head_exchange`, `dp_5_model7_kssim_zero`, `dp_6_initw_layered`, `dp_7_retry_step`) share pinned `executable_sha256 = 6d5c4137ce5281854a8a2f1f3eae7a401686404f4caf06b925f573fe2aca5f50` and committed input decks verified by SHA-256.

| Mode & File | Field / Check | Frozen Bound (`criteria.json` v1) | Measured Max Across `dp_1..dp_7` |
|---|---|---|---|
| `replay` `NOD_INF.OUT` | `head` | `max(0.5, 0.06 * \|ref\|)` | `2.214 cm` (`rel = 0.0404`) |
| `replay` `NOD_INF.OUT` | `mobile_moisture` | `0.0035` | `2.337e-3` |
| `replay` `NOD_INF.OUT` | `immobile_moisture` | `0.0025` | `1.814e-3` |
| `replay` `NOD_INF.OUT` | `w_trans` | `0.006` | `4.244e-3` |
| `replay` `NOD_INF.OUT` | `flux_shift` | `0.09` | `6.831e-2` |
| `replay` `BALANCE.OUT` | `w_volume` / `w_volume_im` | `0.01` / `0.006` | `6.451e-3` / `3.616e-3` |
| `replay` `BALANCE.OUT` | `top_flux_shift` / `bot_flux_shift` | `0.09` / `0.09` | `6.866e-2` / `6.832e-2` |
| `replay` `T_LEVEL.OUT` | `h_top` | `max(0.5, 0.06 * \|ref\|)` | `5.191 cm` (`rel = 0.0430`) |
| `replay` `T_LEVEL.OUT` | `v_top_shift` | `0.05` | `3.369e-2` |
| `replay` `T_LEVEL.OUT` | `v_bot_shift` | `0.05` (non-retried) / `1.0` (`dp_2` retried) | `2.138e-2` / `7.342e-1` |
| `replay` `T_LEVEL.OUT` | `volume` | `0.025` | `1.881e-2` |
| `replay` `T_LEVEL.OUT` | `cum_wtrans` | `max(1e-4, 0.03 * peak_ref)` | `5.452e-3` (`ratio <= 0.0239`) |
| `adaptive` `NOD_INF.OUT` | `head` | `max(2.5, 0.07 * \|ref\|)` | `44.23 cm` (`dp_4`, `rel = 0.0513`); `dp_7` `1.627 cm <= 2.5` |
| `adaptive` `NOD_INF.OUT` | `mobile_moisture` | `0.004` | `2.686e-3` |
| `adaptive` `NOD_INF.OUT` | `immobile_moisture` | `0.0035` | `2.343e-3` |
| `adaptive` `NOD_INF.OUT` | `w_trans` | `0.009` | `6.647e-3` |
| `adaptive` `NOD_INF.OUT` | `flux_shift` | `0.09` | `6.831e-2` |
| `adaptive` `BALANCE.OUT` | `w_volume` / `w_volume_im` | `0.015` / `0.015` | `1.441e-2` / `1.036e-2` |
| `adaptive` `BALANCE.OUT` | `top_flux_shift` / `bot_flux_shift` | `0.09` / `0.09` | `6.866e-2` / `6.832e-2` |

### Tests & Commits

- Verification command: `cargo test -p hydrus-core --release --test dual_porosity_parity` (**17 passed, 0 failed, 1 ignored** `measure_dual_porosity_parity` measurement test).
- Asserting parity tests added in [dual_porosity_parity.rs](../../crates/hydrus-core/tests/dual_porosity_parity.rs): `criteria_pin_and_metadata_match_contract`, `replay_nod_inf_parity_passes_criteria`, `adaptive_nod_inf_parity_passes_criteria`, `replay_and_adaptive_balance_parity_passes_criteria`, and `replay_t_level_parity_passes_criteria` alongside the 12 structural, qualitative physics, mass-balance, atomic rollback, and typed-rejection tests.
- Governing Plan 35 commits: `35.1.4` (`f3bf0e2`, `a74a29d`), `35.2.3` (`a2f7aa4`, `fd21b5b`, `87c1ccb`), `35.9.1` (`5087b7a`, `9f078a1`), `35.9.2` (`ba225ab`, `755c3c8`), `35.10.1` (`4937e73`, `1547a29`), `35.11.1` (`063ae92`, `c0c5af5`), and `35.12.1` (criteria freeze, asserting tests, and acceptance closeout).

## Exceptions & Documented Differences

1. **Post-solve `Shift` Dirichlet boundary fluxes (`flux_shift`, `v_top_shift`, `v_bot_shift`).** Static Dirichlet boundaries (`LowerBoundaryMode::FixedHead` on `dp_1..3, 5`; `UpperBoundary::Head` on `dp_7`) retain caller-supplied `flux: 0.0` in `hydrus-core`; parity checks reconstruct `WATFLOW.FOR` `Shift` / `OUTPUT.FOR:35-38` reaction fluxes from converged states.
2. **`UpperBoundary::Flux` frozen `BoundaryRow` (`dp_1, dp_2, dp_3, dp_5, dp_6`).** Evaluating `BoundaryRow` once at `h_old` causes the `1.0–2.0 cm` `head` delta (`picard-atm` diagnostic drops this to `0.215–0.247 cm`).
3. **`dp_2` step-1 Picard retry (`retries = 8` in `replay` vs `0` in Fortran).** `solve_trial` checks `head_residual <= TolH` on unsaturated nodes unlike `WATFLOW.FOR:111-118`, creating a step-1 `v_bot_shift` delta (`0.734 cm/h`, bounded at `1.0 cm/h`).
4. **Per-trial `DualPor` recomputation on `dp_7` (`Q-1`).** Rust recomputes `DualPor` on retried `dt` for mobile+immobile mass conservation rather than freezing `dt_init` across `goto 11` retries (`WATFLOW.FOR:43-48`).
5. **`dp_4` switch edge (`kod_t` mismatch `1 / 151`) and quirks `Q-2`/`Q-3`.** Documented in [M8_DUAL_POROSITY_CONTRACT.md](M8_DUAL_POROSITY_CONTRACT.md) and [M8_DUAL_POROSITY_MEASUREMENT.md](M8_DUAL_POROSITY_MEASUREMENT.md).

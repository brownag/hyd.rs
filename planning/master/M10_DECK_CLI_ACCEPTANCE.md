# M10 legacy deck parser (`hydrus-core::deck`) and CLI (`hydrus-cli`) acceptance

Status: **accepted with documented exceptions, 2026-12-11 (orchestration 35, task 35.5.1). Goal G30 deliverables are verified.** Note: `planning/GOALS.md` is updated at Wave 12 (`35.12.1`) per [EXECUTION_PLAN_35.md](../EXECUTION_PLAN_35.md).

Basis: [M10_DECK_CLI_CONTRACT.md](M10_DECK_CLI_CONTRACT.md), [EXECUTION_PLAN_35.md](../EXECUTION_PLAN_35.md) (D-2, D-3; tasks `35.1.2`, `35.3.1`, `35.4.1`, `35.5.1`), [STATE_35.md](../STATE_35.md), [ADR 0010](../../docs/decisions/0010-preserve-source-operation-order-and-precision.md), [ADR 0011](../../docs/decisions/0011-add-dependencies-only-by-approved-plan-amendment.md), and [ADR 0021](../../docs/decisions/0021-couple-heat-transport-one-way-after-the-accepted-water-step-and-reject-unsupported-heat-configurations.md).

## Accepted scope

| Component | Accepted capability | Location |
|---|---|---|
| Filesystem-free `&str` deck parser | Parses `SELECTOR.IN`, `PROFILE.DAT`, `ATMOSPH.IN`, and delegates `Meteo.in` to `hydrus_core::meteo::parse_meteo_deck`; zero `std::fs`/`std::path` surface in `hydrus-core` | [`crates/hydrus-core/src/deck/`](../../crates/hydrus-core/src/deck/mod.rs) |
| Zero-dependency CLI binary | Parses `std::env::args`, reads legacy case directories, dispatches supported M4 and M6 runs, emits deterministic `hydrus-cli-summary-v1` JSON plus optional `--profile-table` and `--tlevel-table` (`stdout` or `--out-dir`) | [`crates/hydrus-cli/`](../../crates/hydrus-cli/src/main.rs) |
| Supported simulation modes | `water_only` (fixed/flux, `AtmBC` + `FreeD`, `WLayer=false` runoff, `NMat >= 1`), `water_hysteresis` (`iHyst=1,2,3`, `iKappa=±1`, `NMat >= 1`), `water_dual_porosity` (`iModel=6,7` / `iDualPor=1,2`, `lInitW`, `NMat >= 1`), `heat_only` (`HeatWaterDriver`), `vapor_coupled` (`VaporWaterHeatDriver::step`), `vapor_met` (`step_atmospheric`), and `vapor_met_enbal` (`step_atmospheric_energy_balance`) | [`crates/hydrus-cli/src/runner.rs`](../../crates/hydrus-cli/src/runner.rs) |
| Timestep & output controls | `--json`, `--no-json`, `--profile-table`, `--tlevel-table`, `--out-dir <DIR>`, `--timestep-mode <adaptive\|fixed>`, `--max-steps <N>`, `--help`/`-h`, `--version`/`-V` | [`crates/hydrus-cli/src/output.rs`](../../crates/hydrus-cli/src/output.rs) |
| Documented exit codes | `0` (success), `2` (CLI usage), `3` (filesystem I/O), `4` (deck/forcing parse or missing required auxiliary file), `5` (unsupported flag/physics/boundary/node-count), `6` (solver/non-finite failure) | [`crates/hydrus-cli/src/runner.rs`](../../crates/hydrus-cli/src/runner.rs) |

## End-to-end verification evidence

Verified via `cargo test -p hydrus-cli --test cli_e2e` (**15 passed, 0 failed**) against the compiled `hydrus-cli` binary in [`crates/hydrus-cli/tests/cli_e2e.rs`](../../crates/hydrus-cli/tests/cli_e2e.rs), alongside [`crates/hydrus-core/tests/deck_parser.rs`](../../crates/hydrus-core/tests/deck_parser.rs) (parses all 34 committed non-solute decks + all 14 M7/M8 decks under `reference/` and preserves `public_contract_has_no_filesystem_surface`):

| Test group | Cases / scenarios exercised | Observed result |
|---|---|---|
| CLI usage & metadata | `--help`, `-h`, `--version`, `-V` | Exit `0`, usage/version printed cleanly |
| M4 water-only (`water_only`) | 5-node fixed-head/flux (`adaptive`, `fixed`, `--max-steps 4`), 5-node atmospheric + free drainage (`AtmBC=t`, `FreeD=t`), `--no-json`, `--out-dir` (`summary.json`, `profile.txt`, `t_level.txt`) | Exit `0`, bit-identical `hydrus-cli-summary-v1` JSON across repeated runs, `temp_min_c: null`, `energy_balance: null` |
| Committed M6 heat-only (`heat_only`) | `reference/heat_fortran/cases/heat_dir_top_dir_bot_default`, `heat_flux_top_dir_bot_campbell` | Exit `0`, `final_time: 24.0`, 3 `print_times`, non-null temperatures, `energy_balance: null` |
| Committed M6 vapor coupled (`vapor_coupled`) | `reference/vapor_fortran/cases/vapor_free_drainage_on`, `vapor_heatbc_df_on` | Exit `0`, `final_time: 240.0`, 4 `print_times`, non-null temperatures, `energy_balance: null` |
| Committed M6 met (`vapor_met`) | `reference/vapor_fortran/cases/vapor_met_bare_soil_on` | Exit `0`, `41` nodes, `2400` accepted steps (`240.0` h), `10` `print_times`, `energy_balance: null`, deterministic JSON and tables |
| Committed M6 energy balance (`vapor_met_enbal`) | `reference/vapor_fortran/cases/vapor_met_enbal_bare_soil_on` | Exit `0`, `41` nodes, `2426` accepted steps (`240.0` h), `10` `print_times`, populated `energy_balance` (`last_balance: -9.5367431640625e-7`), deterministic JSON and tables |
| Committed M7 hysteresis (`water_hysteresis`) | All 7 `reference/hysteresis_fortran/cases/*` (`hyst_drain_i1`, `hyst_imbib_i1`, `hyst_imbib_i2`, `hyst_cycle_i1`, `hyst_cycle_i2`, `hyst_cycle_i3_air`, `hyst_cycle_i3_noair`) | Exit `0`, `21` nodes, deterministic `hydrus-cli-summary-v1` JSON + profile/t-level tables (`G40`, Plan 36) |
| Committed M8 dual-porosity (`water_dual_porosity`) | All 7 `reference/dual_porosity_fortran/cases/*` (`dp_1..dp_7`, including `dp_6_initw_layered` with `NMat = 2`, `lInitW = t`) | Exit `0`, `21` nodes, deterministic `hydrus-cli-summary-v1` JSON + profile/t-level tables (`G40`, Plan 36) |
| Negative CLI / I/O / parse paths | Invalid args (`2`), missing dir / `PROFILE.DAT` (`3`), malformed `SELECTOR.IN` and missing `ATMOSPH.IN` / `Meteo.in` (`4`) | Exact exit codes `2`, `3`, and `4` with typed stderr diagnostics |
| Negative unsupported-feature paths (`5`) | Committed 2-node [`reference/fortran_reference/smoke/`](../../reference/fortran_reference/smoke/PROFILE.DAT) (`< 3` nodes), committed `lChem=t` [`example3`](../../reference/fortran_reference/solute/example3/SELECTOR.IN), and synthetic decks for `lWat=f`, `lSnow=t`, `lWDep=t`, `lRoot=t`, `SinkF=t`, `WLayer=t`, `KodTop=0`, `DrainF=t`, `iModel=8`, `SeepF=t`, `qGWLF=t`, `lDayVar=t`, `iRadiation=2`, and `lMeteo=t && lVapor=f` | Exit code `5` on every unsupported flag/feature with typed error message |

## Exceptions and not claimed

1. **2-node `smoke` deck rejected with exit code `5`.** [`reference/fortran_reference/smoke/PROFILE.DAT`](../../reference/fortran_reference/smoke/PROFILE.DAT) has `NumNP = 2`, whereas `hydrus_core::WaterState::new` and `WaterWorkspace::new` require at least 3 nodes. `hydrus-core::deck` parses `smoke/` cleanly (`deck_parser` passes), and `hydrus-cli` rejects `< 3` nodes with exit code `5` rather than panicking; positive M4 water-only CLI coverage therefore runs on 5-node water-only decks.
2. **M5 solute decks (`lChem=t`) deferred.** `hydrus-core::deck` and `hydrus-cli` reject `lChem=t` with exit code `5` (`DeckError::UnsupportedFeature`), keeping `solute_fortran_compat::deck_reader` separate per D-3.
3. **Unsupported physics and boundary flags stay rejected (exit code `5`).** `lWat=f`, `lSnow=t` (with `lTemp=t`), `lWDep=t`, `lRoot=t`, `SinkF=t`, `NMat > 1` on `heat_only`/`vapor_*`, `lCentrif=t`, `WLayer=t`, `KodTop=0`, `DrainF=t`, `SeepF=t`, `qGWLF=t`, `iModel` outside `{0, 6, 7}` (including permanently rejected dual-permeability `iModel=8`), cross-physics combinations (hysteresis + dual-porosity, hysteresis/dual-porosity + heat/vapor/solute), `ATMOSPH.IN` `lDayVar`/`lSinPrec`/`lLAI`/`lBCCycles`/`lInterc`, and unsupported `Meteo.in` options all fail explicitly with exit code `5`.
4. **No new external dependencies.** `crates/hydrus-cli` depends solely on `hydrus-core` (ADR 0011).

# hyd.rs

**One-dimensional variably saturated water flow, solute transport, and heat and
vapor transport in Rust.**

hyd.rs ports selected numerical models from HYDRUS-1D to Rust. It works from a
pinned snapshot of the Fortran source. The core library,
[`hydrus-core`](crates/hydrus-core), does no file I/O and keeps all state in
owned values. A rejected time step rolls back without side effects.

**Status:** active development. The library has no stable API yet. `hydrus-core::deck` parses legacy HYDRUS-1D input strings without file I/O, and [`hydrus-cli`](crates/hydrus-cli) runs supported water, heat, vapor, and meteorological case directories from the command line.

## Capabilities

| Area | What is supported | Evidence |
|---|---|---|
| Hydraulics | van Genuchten–Mualem retention and conductivity, analytic or tabulated; layered 1-D meshes | [Water acceptance](planning/master/PHASE_4_WATER_ACCEPTANCE_EVIDENCE.md) |
| Water flow | Richards equation with Picard iteration, adaptive time steps and water balance. Atmospheric upper boundary with ponding and head/flux switching. Fixed-head, prescribed-flux and free-drainage lower boundaries. Feddes root uptake | [Water acceptance](planning/master/PHASE_4_WATER_ACCEPTANCE_EVIDENCE.md) |
| Hysteresis | Water-only Kool–Parker (`iHyst = 1, 2`) and Lenhard (`iHyst = 3`) retention and conductivity hysteresis with atomic reversal-state rollback | [Hysteresis contract](planning/master/M7_HYSTERESIS_CONTRACT.md), [ADR 0025](docs/decisions/0025-water-only-hysteresis-with-rollback-safe-reversal-state.md) |
| Dual porosity | Water-only mobile/immobile storage and transfer (`iDualPor = 1, 2`) with atomic immobile rollback and total-system balance | [Dual-porosity acceptance](planning/master/M8_DUAL_POROSITY_ACCEPTANCE.md), [ADR 0026](docs/decisions/0026-water-only-dual-porosity-with-immobile-storage-rollback.md) |
| Solute transport | Advection–dispersion, sequential reaction chains, equilibrium and kinetic sorption, per-species mass accounting; driven by accepted water states | [Solute evidence](planning/master/PHASE_5_SOLUTE_EVIDENCE.md) |
| Heat transport | Conduction and convection coupled one way to the accepted water step; default and Campbell conductivity | [Heat acceptance](planning/master/M6_HEAT_ACCEPTANCE.md) |
| Vapor flow | Isothermal and thermal vapor flux coupled to water and heat, with supported boundary pairs | [Vapor coverage](planning/master/M6_VAPOR_COVERAGE.md) |
| Meteorological forcing | Daily `Meteo.in` series, net radiation, potential evaporation, and atmospheric switching with vapor (`MetForcing`, `VaporWaterHeatDriver::step_atmospheric`), and the surface energy balance for bare soil (`lEnBal`, `lMetDaily=f`) | [Met acceptance](planning/master/M6_VAPOR_G22_3_ACCEPTANCE.md), [energy balance acceptance](planning/master/M6_ENERGY_BALANCE_ACCEPTANCE.md) |
| Legacy decks & CLI | Filesystem-free `&str` parsers (`hydrus_core::deck`) and zero-dependency [`hydrus-cli`](crates/hydrus-cli) runner for supported M4 water and M6 heat/vapor/met/energy-balance case directories, emitting deterministic JSON summaries and optional text tables | [M10 deck & CLI acceptance](planning/master/M10_DECK_CLI_ACCEPTANCE.md) |

Unsupported options are rejected with an error, never silently ignored. Not yet
implemented: hydraulic models other than van Genuchten (including Durner bimodal
and dual-permeability), cross-physics hysteresis or dual porosity, and CLI
execution of solute (`lChem=t`) decks or full legacy HYDRUS output file
generation.
See [goals](planning/GOALS.md) and the [roadmap](planning/master/ROADMAP_AND_RISKS.md).

## Getting started

Install Rust and Cargo. From the repository root:

```sh
cargo build --workspace --locked
cargo test --workspace --no-fail-fast
cargo doc -p hydrus-core --no-deps --open
```

Start with the [public exports](crates/hydrus-core/src/lib.rs). The main entry
points are `advance_water_step`, `advance_solute_step`, the heat drivers in
`hydrus_core::heat`, `VaporWaterHeatDriver` in `hydrus_core::heat::vapor`, and
the `&str` deck parsers in `hydrus_core::deck`. The [integration tests](crates/hydrus-core/tests)
show complete runs, for example `water_acceptance.rs`, `water_solute_coupling.rs`,
`vapor_met_parity.rs`, and `deck_parser.rs`.

To run a supported legacy case directory with `hydrus-cli`:

```sh
cargo run -p hydrus-cli -- run reference/vapor_fortran/cases/vapor_met_enbal_bare_soil_on --profile-table --tlevel-table --out-dir /tmp/hydrus-out
```

Python 3 runs the verification tools in [`tools/`](tools). GNU Fortran builds
the reference executable for Fortran comparisons; you do not need it to build
or test the library.

## How it is checked

Each capability is checked two ways:

- **Agreement with the Fortran source.** Pinned fixtures from the reference
  build are compared field by field against fixed tolerances.
- **Accuracy on its own terms.** Analytical solutions, mass and energy
  balances, and mesh and time refinement studies.

Both matter because matching the Fortran also reproduces its defects. Known
defects, and the behavior kept for compatibility, are listed in the
[source-defect register](docs/FORTRAN_SOURCE_DEFECTS.md).

Solute transport has two backends. `SoluteBackend::FortranCompatible`, the
default, reproduces the source's operation order and mixed precision.
`SoluteBackend::FiniteVolumeBackwardEuler` is a selectable alternative. See
[ADR 0018](docs/decisions/0018-default-to-the-fortran-compatible-solute-backend.md).

Each capability's acceptance record states what was checked and what
exceptions it carries. For example, the solute accuracy study was
[accepted with limitations](planning/master/M5V_M6_HANDOFF_DECISION.md), and
some vapor results differ from the source because the source uses single
precision.

## Documentation

- [Contributing](CONTRIBUTING.md): checks, code map, and the workflow for
  numerical changes. [AGENTS.md](AGENTS.md) is the workspace map for agents.
- [Architecture decisions](docs/decisions/README.md).
- [Validation strategy](planning/master/VALIDATION_STRATEGY.md) and
  [solute verification specification](planning/master/SOLUTE_VERIFICATION_SPEC.md).
- [Goals](planning/GOALS.md) and [roadmap](planning/master/ROADMAP_AND_RISKS.md).

Planning documents keep historical results. When reading older claims, check
their dated updates and supersession notes.

## License and provenance

hyd.rs is licensed under the
[GNU General Public License, version 3](LICENSE.md). Licensing and
redistribution of the pinned Fortran snapshot are separate questions. See the
[source audit](planning/master/SOURCE_AUDIT.md) and the
[reference harness notes](reference/fortran_reference/README.md).

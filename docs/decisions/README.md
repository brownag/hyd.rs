# Architecture Decision Records

| ID | Title | Status | Date | Supersedes | Superseded By | Context |
|---|---|---|---|---|---|---|
| [0001](0001-treat-pinned-fortran-snapshot-as-solute-reference.md) | Treat the pinned Fortran snapshot as the solute reference | Accepted | 2026-10-08 | - | - | D01; Orch 17–18 |
| [0002](0002-keep-fvbe-and-source-compatible-backends-separate.md) | Keep the FV/BE and source-compatible backends separate | Accepted | 2026-10-08 | - | - | Orch 18 |
| [0003](0003-isolate-and-authenticate-reference-and-verification-runs.md) | Isolate and authenticate reference and verification runs | Accepted | 2026-10-08 | - | - | D01; Orch 18 |
| [0004](0004-use-normalized-request-and-observation-contracts.md) | Use normalized request and observation contracts | Accepted | 2026-10-08 | - | - | Orch 18 |
| [0005](0005-report-each-evidence-class-separately.md) | Report each evidence class separately | Accepted | 2026-09-26 | - | - | Orch 13 |
| [0006](0006-set-parity-tolerances-per-field-from-source-precision.md) | Set parity tolerances per field from source precision | Accepted | 2026-10-08 | - | - | Orch 18 |
| [0007](0007-audit-fortran-reachability-by-fixed-form-columns-and-callers.md) | Audit Fortran reachability by fixed-form columns and callers | Accepted | 2026-10-10 | - | - | Orch 18 amendment |
| [0008](0008-gate-solute-parity-on-audited-active-modes.md) | Gate solute parity on audited active modes | Accepted | 2026-10-08 | - | - | Orch 18 |
| [0009](0009-verify-solver-mathematics-against-independent-references.md) | Verify solver mathematics against independent references | Accepted | 2026-09-26 | - | - | Orch 13 |
| [0010](0010-preserve-source-operation-order-and-precision.md) | Preserve source operation order and precision | Accepted | 2026-10-08 | - | - | Orch 18 |
| [0011](0011-add-dependencies-only-by-approved-plan-amendment.md) | Add dependencies only by approved plan amendment | Accepted | 2026-10-09 | - | - | Orch 13; Orch 18 amendment |
| [0012](0012-keep-reference-build-array-capacity-and-output-formats.md) | Keep the reference build's array capacity and output formats | Accepted | 2026-09-26 | - | - | Orch 13 |
| [0013](0013-select-solute-backend-with-a-closed-enum.md) | Select the solute backend with a closed enum | Accepted | 2026-10-14 | - | - | Orch 19 |
| [0014](0014-validate-kernel-primitive-state-in-the-kernel.md) | Validate kernel primitive state in the kernel | Accepted | 2026-10-14 | - | - | Orch 19 |
| [0015](0015-keep-precision-faithful-hydraulic-ports-in-compat-kernels.md) | Keep precision-faithful hydraulic ports in compat kernels | Accepted | 2026-10-14 | - | - | Orch 19 |
| [0016](0016-add-serde-derive-for-request-decoding.md) | Add serde derive for request decoding | Accepted | 2026-10-14 | - | - | Orch 19 |
| [0017](0017-propagate-nonfinite-endpoint-primitives-as-fortran-does.md) | Propagate non-finite endpoint primitives as the pinned Fortran does | Accepted | 2026-10-19 | - | - | Orch 20 (20.6.1) |
| [0018](0018-default-to-the-fortran-compatible-solute-backend.md) | Default to the Fortran-compatible solute backend | Accepted | 2026-10-22 | 0013 (default clause) | - | Orch 22 (22.1.3) |
| [0019](0019-validate-scientific-accuracy-on-the-default-backend.md) | Validate scientific accuracy on the default backend | Accepted; M5-V accepted with limitations | 2026-10-24 | - | - | Orch 22; 2026-11-11 handoff decision |
| [0020](0020-keep-architecture-decisions-distinct-from-project-policy.md) | Keep architecture decisions distinct from project policy | Accepted | 2026-11-11 | - | - | 2026-11-11 policy review |
| [0021](0021-couple-heat-transport-one-way-after-the-accepted-water-step-and-reject-unsupported-heat-configurations.md) | Couple heat transport one-way after the accepted water step and reject unsupported heat configurations | Proposed | 2026-11-11 | - | - | 24.6.2; D7, D9, D13 |
| [0022](0022-re-solve-the-step-on-atmospheric-switches-with-vapor.md) | Re-solve the step on atmospheric switches with vapor | Accepted | 2026-11-24 | - | - | Orch 32 (32.1.1); plan 32 D-13, D-15 |
| [0023](0023-report-end-boundary-fluxes-in-the-tlinf-output-form.md) | Report end boundary fluxes in the TLInf output form | Accepted | 2026-11-24 | - | - | Orch 33 (33.1.1); plan 33 D-1, D-2, D-4 |
| [0024](0024-read-the-watflow-vtop-in-updateenergy.md) | Read the WatFlow vTop in UpdateEnergy | Accepted | 2026-12-08 | - | - | Orch 34 (34.2.1); plan 34 D-1, D-15 |
| [0025](0025-water-only-hysteresis-with-rollback-safe-reversal-state.md) | Water-only hysteresis with rollback-safe reversal state | Accepted | 2026-12-10 | - | - | Orch 35 (35.2.2); plan 35 D-4 |
| [0026](0026-water-only-dual-porosity-with-immobile-storage-rollback.md) | Water-Only Dual Porosity with Immobile Storage Rollback | Accepted | 2026-12-10 | - | - | Orch 35 (35.2.3); plan 35 D-4, D-5 |

## Scope and Status Notes

These records distill decisions the user made or approved in the planning documents. An accepted ADR doesn't mean its implementation or acceptance gate is complete. Regarding ADR 0002 and ADR 0013, `FortranCompatible` is the default solute backend following the `21.4.1` gate, where genuine Rust-vs-Fortran parity passed across all 44 fixtures (`17d9d9c`, `planning/master/SOLUTE_FORTRAN_PARITY_18.md`). `FiniteVolumeBackwardEuler` remains selectable through `SoluteConfig::with_backend`. ADR 0018 records this switch and supersedes only the default-backend clause of ADR 0013. ADR 0019 records the M5 scientific-validation decision. By the [M5-V acceptance decision](../../planning/master/M5V_M6_HANDOFF_DECISION.md), M5-V is accepted with limitations and M6 is unblocked; the 23.x findings remain unchanged (12 achieved, 40 failed, 12,888 inconclusive; no holdout ran). M6 acceptance remains separate.

Non-solute architecture proposals stay as recommendations or user gates in the planning documents, not ADRs. They cover API hosts and formats, memory and solver policy, optional feature scope, and licensing review.

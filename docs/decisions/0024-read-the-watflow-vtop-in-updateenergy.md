---
id: "0024"
title: "Read the WatFlow vTop in UpdateEnergy"
status: "Accepted"
date: 2026-12-08
authors:
  - "Andrew G. Brown"
supersedes: null
superseded_by: null
source_context: "planning/EXECUTION_PLAN_34.md D-1 and D-15 (task 34.2.1); planning/master/M6_ENERGY_BALANCE_AUDIT.md section 4"
---

# 24. Read the WatFlow vTop in UpdateEnergy

## Context and Problem Statement

ADR 0023 left one question to G20: which `vTop` the surface energy balance reads. In the pinned Fortran, `call UpdateEnergy` (`src_reference/HYDRUS.FOR:462-465`) runs after `WatFlow` and before `Temper` and `TLInf` (`:530`). It receives the variable `vTop` that `WatFlow` last assigned, not the `TLInf` output value.

`WatFlow` assigns `vTop` in two places, both positive outward (audit section 4):

1. **Assembly form (`Reset`).** `WATFLOW.FOR:293`, `vTop=-ST*hNew(N-1)-RT*hNew(N)+PT`, assembled before `PT=PT-rTop`. It includes the vapor storage term `(ThVNew-ThVOld)*dx/dt` (`:291`). It is the value in flux mode (`KodTop<0` at `Shift` entry).
2. **Switching form (`Shift`).** `WATFLOW.FOR:400-407`, with no vapor storage term. It overwrites the `Reset` value in the same iteration when the top is a head type (`KodTop>0`).

The audit's four-row mode table says which of the two `UpdateEnergy` reads. Both forms see the heads, `ThNew` and conductivities of the start of the last Picard iteration (`hTemp`), not the accepted heads. Rust's `trial_v_top` (`crates/hydrus-core/src/atmospheric.rs:501-510`) equals neither: it uses the converged heads and the corrected contents, and omits the vapor storage term.

## Decision Drivers

- Source order and precision (ADR 0010): the energy balance must see the value the source sees.
- ADR 0023 keeps `trial_v_top`, `water_solver.rs` and the `TLInf` output port unchanged.
- The start-of-last-iteration state is already stored per trial (`VaporWaterTrial.pre_solve_heads`, `pre_solve_liquid_water_contents`, `properties`), so no solver change is needed.

## Considered Options

1. **Rebuild the `WatFlow` `vTop` from the start-of-last-iteration state (chosen).** Flux mode uses the `Reset` form; head mode uses the `Shift` form; mode selection follows the audit's four-row table.
2. **Use the reported `TLInf` `vTop` (ADR 0023).** Rejected: it is a different quantity from what `UpdateEnergy` reads (accepted state, output form).
3. **Use `trial_v_top`.** Rejected: it differs from both source forms in evaluation point, and from the `Reset` form in the vapor storage term.

## Decision Outcome

Chosen option: 1.

- **D-1 (plan 34).** `UpdateEnergy` reads the `vTop` `WatFlow` last set: the `Reset` expression (`WATFLOW.FOR:293`) in flux mode and the `Shift` expression (`:400-407`) in head mode.
- **D-15 (plan 34).** Both forms are evaluated from the start-of-last-iteration state, not the converged heads. `trial_v_top` is not used. `water_solver.rs` is not edited.

## Consequences

- **Differs from the reported value.** The energy-balance `vTop` differs from the reported `TLInf` `vTop` by the vapor storage term in flux mode, and by the evaluation point in both modes (start of the last Picard iteration rather than converged heads).
- **Rust solves to tolerance; the source stops after at most two iterations here.** The "last iteration" state can differ between the two. Task 34.5.1 measures the effect.
- **Amends ADR 0023 only in its G20 consequence.** The `TLInf` output port, `trial_v_top` and ADR 0023's other consequences are unchanged. ADR 0023 stays Accepted.
- **Contract.** `planning/master/M6_ENERGY_BALANCE_CONTRACT.md` (section `vTop`) carries the mode table.

## Validation & Compliance

- Plan record: `planning/EXECUTION_PLAN_34.md` D-1, D-15.
- Audit: `planning/master/M6_ENERGY_BALANCE_AUDIT.md` section 4; anchors `src_reference/WATFLOW.FOR:291,:293,:400-407`, `src_reference/HYDRUS.FOR:462-465` were read on 2026-12-08.
- Evidence: the parity measurement of task 34.5.1 and the criteria gate G-1.
- No supersession.

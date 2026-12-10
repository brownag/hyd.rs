# M6 Vapor G27 Met Discrimination Criteria Proposal

**Status:** PROPOSAL pending explicit user approval (**Gate D-9**).  
**Goal:** [G27](../GOALS.md) — met vapor-fields-nonzero discrimination entry for `vapor_met_bare_soil_on`.  
**Governing plan:** [EXECUTION_PLAN_35.md](../EXECUTION_PLAN_35.md) (Tasks `35.1.1` → Gate D-9 → `35.2.1`).  
**Constraint:** Non-modifying proposal. `reference/vapor_fortran/criteria.json` (v10, SHA-256 `48b2b5fa802d3c507df7a044110fe88571682f8ddbe9c2139925f25bb462b7a9`) and all 7 `CRITERIA_SHA256` pin files are untouched.

---

## 1. Executive Summary

[M6_VAPOR_G22_3_ACCEPTANCE.md](M6_VAPOR_G22_3_ACCEPTANCE.md) accepted the meteorological vapor path (`vapor_met_bare_soil_on`) with Exception 3: `criteria.json` has no vapor-fields-nonzero discrimination entry for `vapor_met_bare_soil_on` (tracked as G27, gated on D-9).

Inspection of [`reference/vapor_fortran/fixtures/vapor_met_bare_soil_on.json`](../../reference/vapor_fortran/fixtures/vapor_met_bare_soil_on.json), [`reference/vapor_fortran/criteria.json`](../../reference/vapor_fortran/criteria.json) (v10), and [`tools/compare_vapor_reference.py`](../../tools/compare_vapor_reference.py) establishes four facts:

1. **All 9 `vapor_fields` are strongly nonzero post-initial in `vapor_met_bare_soil_on`:** Every post-initial time step (`t > 0`, 10 daily print times `24.0..240.0 h`, 410 total points) has active vapor transport. All 5 pure vapor fields (`con_vh`, `con_vt`, `v_vapor`, `v_vap_iso`, `v_vap_term`) pass the existing `max_abs_exceeds_zero_floor_each_case` rule at `factor_of_tolerance = 1.0` (`zero_rule.fraction = 0.001`), with `410/410` points above the per-time floor for `con_vh`, `con_vt`, `v_vapor`, `v_vap_term` and `229/410` points above floor for `v_vap_iso`.
2. **Schema placement (`discrimination.*` vs `checks.*`):** All 5 existing nonzero-vapor-field entries (`closed_vapor_fields_nonzero`, `dry_iso_vapor_fields_nonzero`, `free_drain_vapor_fields_nonzero`, `heatbc_vapor_fields_nonzero`, `vapor_fields_nonzero`) live under `discrimination.*`, NOT `checks.*`. In `tools/compare_vapor_reference.py`, `checks.*` requires exact keys `{"absolute", "assumptions", "relative", "scale", "unit"}` and is ignored by `compare_vapor_reference.py discrimination`, whereas `discrimination.*` directly supports `rule: "max_abs_exceeds_zero_floor_each_case"`.
3. **Field set (`vapor_content` vs `v_vap_iso`):** Fortran `NOD_INF_V.OUT` (`OUTPUT.FOR:760-816,891-926`; see [M6_VAPOR_CONTRACT.md](M6_VAPOR_CONTRACT.md)) prints 9 exponential fields (`con`, `con_lt`, `con_vh`, `con_vt`, `v_liquid`, `v_total`, `v_vap_iso`, `v_vap_term`, `v_vapor`) and omits `vapor_content` (`ThetaV`). Consequently, `vapor_content` is absent from `vapor_met_bare_soil_on.json` (and all trajectory fixtures); `vapor_content` exists only in the pinned kernel fixture (`kernel_fixtures/vapor_content.json` -> `kernel_vapor_content`) and Rust's solver state (`StepTrace::vapor_contents_old` / `vapor_contents_new` in [`crates/hydrus-core/tests/support/vapor_met.rs`](../../crates/hydrus-core/tests/support/vapor_met.rs)). The standard 5-field discrimination set across all existing `*_vapor_fields_nonzero` entries is `["con_vh", "con_vt", "v_vapor", "v_vap_iso", "v_vap_term"]`.
4. **Wave 2 (`35.2.1`) test-helper dependency:** `tools/test_compare_vapor_reference.py` (`DiscriminationTests.fixtures()`, lines 345–369) constructs synthetic fixtures for every case referenced in `criteria["discrimination"]`. Adding `"vapor_met_bare_soil_on"` under `discrimination.*` requires adding a synthetic `"vapor_met_bare_soil_on"` entry to `DiscriminationTests.fixtures()` in `tools/test_compare_vapor_reference.py` during `35.2.1` (following the `30.6.1` precedent).

**Recommendation for Gate D-9:** Approve **Option D1** — add `discrimination.met_vapor_fields_nonzero` for `vapor_met_bare_soil_on` with the standard 5-field list `["con_vh", "con_vt", "v_vapor", "v_vap_iso", "v_vap_term"]` at `factor_of_tolerance: 1.0` (`criteria.json` v11).

---

## 2. Measured Vapor Fields in `vapor_met_bare_soil_on.json`

Measurements extracted by `.development/35.1.1/measure_met_vapor.py` (saved to `.development/35.1.1/metrics.json`) from [`reference/vapor_fortran/fixtures/vapor_met_bare_soil_on.json`](../../reference/vapor_fortran/fixtures/vapor_met_bare_soil_on.json) (SHA-256 `75b4207387dff4838fba38c88eaed2527f7e450683e0f12ed418061abdd9a877`; 11 print times `0.0..240.0 h` at 24 h cadence, 41 nodes `z = 0..-100 cm`, 410 post-initial `(t > 0, node)` points).

### 2.1 All 9 `vapor_fields` (Fortran `NOD_INF_V.OUT` trajectory)

All 9 fields have `zero_rule.fraction = 0.001` in `criteria.json` v10 (`case_time_field_max_fraction` or `case_time_field_max_fraction_with_temperature_precision`). Every field achieves its overall `max |x|` at `t > 0`, at surface node `1` (`z = 0.0 cm`), and has `410/410` nonzero post-initial values.

| Field | Unit | Overall & Post-Initial `max \|x\|` | Signed Value at Peak | Peak `(t, node, z)` | `t = 0` `max \|x\|` | Min Post-Initial Row `max \|x\|` (`t_min`) | Peak Floor (`0.001 * max`) | Post-Initial Points > Per-Time Floor |
|---|---|---:|---:|---|---:|---:|---:|---:|
| **`con_vh`** | `cm/h` | `2.23660e-09` | `+2.23660e-09` | `(72.0 h, n=1, 0 cm)` | `1.29090e-10` | `1.16670e-10` (`144.0 h`) | `2.23660e-12` | `410 / 410` (`10/10` times) |
| **`con_vt`** | `cm2/K/h` | `1.82950e-03` | `+1.82950e-03` | `(72.0 h, n=1, 0 cm)` | `1.20190e-04` | `1.11460e-04` (`144.0 h`) | `1.82950e-06` | `410 / 410` (`10/10` times) |
| **`v_vapor`** | `cm/h` | `6.05320e-04` | `-6.05320e-04` | `(216.0 h, n=1, 0 cm)` | `2.98400e-05` | `1.83670e-05` (`144.0 h`) | `6.05320e-07` | `410 / 410` (`10/10` times) |
| **`v_vap_term`** | `cm/h` | `6.06400e-04` | `-6.06400e-04` | `(216.0 h, n=1, 0 cm)` | `2.98400e-05` | `1.83670e-05` (`144.0 h`) | `6.06400e-07` | `410 / 410` (`10/10` times) |
| **`v_vap_iso`** | `cm/h` | `1.08110e-06` | `+1.08110e-06` | `(216.0 h, n=1, 0 cm)` | `0.00000e+00` | `2.74010e-10` (`144.0 h`) | `1.08110e-09` | `229 / 410` (`10/10` times) |
| `con` | `cm/h` | `3.91670e-02` | `+3.91670e-02` | `(144.0 h, n=1, 0 cm)` | `8.84570e-03` | `8.84570e-03` (`24.0 h`) | `3.91670e-05` | `404 / 410` (`10/10` times) |
| `con_lt` | `cm2/K/h` | `3.37440e-02` | `+3.37440e-02` | `(144.0 h, n=1, 0 cm)` | `1.33050e-02` | `1.28930e-02` (`24.0 h`) | `3.37440e-05` | `410 / 410` (`10/10` times) |
| `v_liquid` | `cm/h` | `9.13390e-02` | `-9.13390e-02` | `(144.0 h, n=1, 0 cm)` | `8.84570e-03` | `7.71090e-03` (`120.0 h`) | `9.13390e-05` | `409 / 410` (`10/10` times) |
| `v_total` | `cm/h` | `9.13410e-02` | `-9.13410e-02` | `(144.0 h, n=1, 0 cm)` | `8.87550e-03` | `7.24480e-03` (`120.0 h`) | `9.13410e-05` | `410 / 410` (`10/10` times) |

**Physical note:** The rain event on day 6 wets the surface (`120–144 h`), producing the `con` / `v_liquid` / `v_total` peaks at `144.0 h` and the minimum post-initial vapor conductivities/fluxes at `144.0 h`, followed by post-rain evaporation and thermal drying that produce the `v_vapor`, `v_vap_term`, and `v_vap_iso` peaks at `216.0 h`.

### 2.2 Comparison to Existing `*_vapor_fields_nonzero` Cases in `criteria.json` v10

| Entry / Case | `con_vh` Peak (`cm/h`) | `con_vt` Peak (`cm2/K/h`) | `v_vapor` Peak (`cm/h`) | `v_vap_iso` Peak (`cm/h`) | `v_vap_term` Peak (`cm/h`) |
|---|---:|---:|---:|---:|---:|
| **`vapor_met_bare_soil_on` (proposed)** | `2.2366e-09` | `1.8295e-03` | `6.0532e-04` | `1.0811e-06` | `6.0640e-04` |
| `vapor_closed_flux_on` | `6.5482e-10` | `5.4775e-04` | `5.2870e-04` | `7.0199e-10` | `5.2870e-04` |
| `vapor_free_drainage_on` | `1.0451e-09` | `8.6053e-04` | `8.0315e-04` | `1.3575e-09` | `8.0315e-04` |
| `vapor_dry_isothermal_on` | `2.3315e-09` | `1.9060e-03` | `7.2775e-09` | `1.8215e-11` | `7.2707e-09` |
| `vapor_isothermal_head_gradient` | `2.9265e-13` | `2.9257e-07` | `6.7160e-11` | `3.7526e-13` | `6.6785e-11` |

`vapor_met_bare_soil_on` exhibits stronger vapor signal than `vapor_closed_flux_on` and `vapor_free_drainage_on` on `con_vh`, `con_vt`, and `v_vap_iso` (over `1000x` stronger on `v_vap_iso`) and comparable thermal vapor flux (`~6.06e-4 cm/h`).

### 2.3 Why `vapor_content` Is Absent from the Trajectory Fixture

`vapor_content` (`ThetaV`, `cm3/cm3`) is evaluated inside `VaporContent` (`WATFLOW.FOR:930-962`; Rust `heat::vapor::kernels::evaluate`) for hydraulic capacity adjustment (`Cap`) and vapor storage accounting (`(ThVNew - ThVOld)*dx/dt`), but Fortran's `NodOut` routine (`OUTPUT.FOR:760-816,891-926`) writes only the 9 fields above to `NOD_INF_V.OUT` (excluding `ThetaV`). Accordingly:
- `tools/compare_vapor_reference.py` (`VAPOR_FIELDS`, `validate_criteria` lines 197–201) restricts `max_abs_exceeds_zero_floor_each_case` entries to `VAPOR_FIELDS`, and `kernel_vapor_content` has `zero_rule.name = "none"`.
- Adding `vapor_content` to a `criteria.json` discrimination entry would fail `compare_vapor_reference.py` validation (`unknown field` / `has no zero floor`) and has no Fortran trajectory array to read in `vapor_met_bare_soil_on.json`.
- If Rust-side `vapor_contents_new` (`StepTrace::vapor_contents_new` in [`vapor_met.rs`](../../crates/hydrus-core/tests/support/vapor_met.rs)) is also sanity-checked in `vapor_met_parity.rs`, it can be asserted separately as a Rust solver diagnostic (`max_abs > 0.0`) without altering `criteria.json` schema.

### 2.4 Informational Context: `vapor_met_enbal_bare_soil_on.json`

Measured under `.development/35.1.1/metrics.json` (SHA-256 `eef76873f9f24d619c0802e90b5c1332c58d2d8187da0107d73dfc9e8c5ae69e`) for completeness only (out of primary G27 scope per [GOALS.md](../GOALS.md)):
- `con_vh`: peak `1.36000e-09 cm/h` (`96.0 h`, `410/410` above floor)
- `con_vt`: peak `1.15670e-03 cm2/K/h` (`96.0 h`, `410/410` above floor)
- `v_vapor`: peak `1.66340e-03 cm/h` (`96.0 h`, `410/410` above floor)
- `v_vap_iso`: peak `6.81180e-07 cm/h` (`72.0 h`, `269/410` above floor)
- `v_vap_term`: peak `1.66270e-03 cm/h` (`96.0 h`, `410/410` above floor)

---

## 3. Proposed Gate D-9 Entry and Comparator Verification

### 3.1 Proposed `discrimination.met_vapor_fields_nonzero` Entry (Option D1 — Recommended)

Conforms directly to `tools/compare_vapor_reference.py` (`DISC_RULES`, lines 193–201) and matches all 5 existing `*_vapor_fields_nonzero` entries in `criteria.json`:

```json
"met_vapor_fields_nonzero": {
 "cases": [
  "vapor_met_bare_soil_on"
 ],
 "factor_of_tolerance": 1.0,
 "fields": [
  "con_vh",
  "con_vt",
  "v_vapor",
  "v_vap_iso",
  "v_vap_term"
 ],
 "rule": "max_abs_exceeds_zero_floor_each_case",
 "unit": "field"
}
```

**Threshold semantics (`compare_vapor_reference.py:485-502` and `vapor_fortran_parity.rs:1919-1949`):**  
For each field $f$ in `fields` with `zero_rule.fraction` $= 0.001$ and `factor_of_tolerance` $= 1.0$ ($\text{frac} = 0.001 \times 1.0 = 0.001$):
- Global peak across all times: $\max_{t,n} |x_{t,n}| > 0$.
- Post-initial floor exceedances (`t > 0`): at least one point $(t > 0, n)$ satisfies $|x_{t,n}| > 0.001 \cdot \max_m |x_{t,m}|$.

**Simulated comparator verdict on `vapor_met_bare_soil_on.json` (`cmp._nonzero_checks`):**

| Field | `fraction` | `max_abs` | `points_above_floor` (`t > 0`) | Verdict |
|---|---:|---:|---:|---|
| `con_vh` | `0.001` | `2.2366e-09` | `410` | **PASS** |
| `con_vt` | `0.001` | `1.8295e-03` | `410` | **PASS** |
| `v_vapor` | `0.001` | `6.0532e-04` | `410` | **PASS** |
| `v_vap_iso` | `0.001` | `1.0811e-06` | `229` | **PASS** |
| `v_vap_term` | `0.001` | `6.0640e-04` | `410` | **PASS** |

### 3.2 Alternative `checks.*` Representation (Option D2 — For Comparison Only)

If Gate D-9 instead placed scalar minimum-peak floors under `checks.*` (to satisfy `CHECK_KEYS = {"absolute", "assumptions", "relative", "scale", "unit"}` in `compare_vapor_reference.py:60,173` without touching `tools/test_compare_vapor_reference.py`), four separate entries (or five including `v_vap_iso`) would be required, e.g. at `0.5x` the measured global post-initial peak (`absolute` floor, `relative: 0`, `scale: "none"`):
- `met_vapor_nonzero_con_vh`: `absolute = 1.0e-09 cm/h` (`2.24x` margin below `2.2366e-09`)
- `met_vapor_nonzero_con_vt`: `absolute = 9.0e-04 cm2/K/h` (`2.03x` margin below `1.8295e-03`)
- `met_vapor_nonzero_v_vapor`: `absolute = 3.0e-04 cm/h` (`2.02x` margin below `6.0532e-04`)
- `met_vapor_nonzero_v_vap_term`: `absolute = 3.0e-04 cm/h` (`2.02x` margin below `6.0640e-04`)
- (optional) `met_vapor_nonzero_v_vap_iso`: `absolute = 5.0e-07 cm/h` (`2.16x` margin below `1.0811e-06`)

**Drawbacks of Option D2:**
- `compare_vapor_reference.py discrimination` does not evaluate `checks.*` entries at all.
- Breaks convention with all 5 existing `*_vapor_fields_nonzero` entries in `criteria.json` (which all live under `discrimination.*`).
- Uses `checks.*` (`absolute`/`relative`/`scale`) inversely as a minimum floor rather than an upper error bound, requiring bespoke interpretation in `vapor_met_parity.rs`.

---

## 4. Gate D-9 Decision Table

| Option | Target Location & Entry Name | Cases Covered | Fields & Threshold / Rule | Schema & Tooling Impact in Wave 2 (`35.2.1`) | Recommendation |
|---|---|---|---|---|---|
| **D1 (Recommended)** | `discrimination.met_vapor_fields_nonzero` | `["vapor_met_bare_soil_on"]` | `["con_vh", "con_vt", "v_vapor", "v_vap_iso", "v_vap_term"]`, `rule: "max_abs_exceeds_zero_floor_each_case"`, `factor_of_tolerance: 1.0`, `unit: "field"` | Zero changes to `compare_vapor_reference.py` schema; matches all 5 existing nonzero entries; **requires adding synthetic `"vapor_met_bare_soil_on"` to `DiscriminationTests.fixtures()` in `tools/test_compare_vapor_reference.py`** (1-line addition, `30.6.1` precedent); rebinds 7 `CRITERIA_SHA256` pins; adds asserting test in `vapor_met_parity.rs`. | **Approve Option D1** |
| **D2** | `checks.met_vapor_nonzero_*` (4–5 scalar entries) | `vapor_met_bare_soil_on` | Scalar `absolute` peak floors (`~0.5x` measured `max \|x\|`), `relative: 0`, `scale: "none"` | Avoids editing `tools/test_compare_vapor_reference.py`, **but** is ignored by `compare_vapor_reference.py discrimination`, breaks `*_vapor_fields_nonzero` convention, and inverts `checks.*` upper-bound semantics into lower floors. | Not recommended |
| **D3 (Optional scope extension)** | `discrimination.met_vapor_fields_nonzero` with 2 cases | `["vapor_met_bare_soil_on", "vapor_met_enbal_bare_soil_on"]` | Same as D1 | Same as D1, plus adds `"vapor_met_enbal_bare_soil_on"` to `DiscriminationTests.fixtures()` and verifies `vapor_met_enbal_bare_soil_on` nonzero fields in `vapor_met_enbal_parity.rs`. Goes beyond [GOALS.md](../GOALS.md) G27 scope (`vapor_met_bare_soil_on` only). | Informational only; keep out of G27 unless user requests |
| **D4** | Status quo (no criteria entry) | — | — | Leaves [G27](../GOALS.md) open and [M6_VAPOR_G22_3_ACCEPTANCE.md](M6_VAPOR_G22_3_ACCEPTANCE.md) Exception 3 unresolved. | Reject |

---

## 5. Wave 2 (`35.2.1`) Execution Checklist (Post Gate D-9 Approval)

Assuming **Option D1** is approved at Gate D-9, Task `35.2.1` executes the following exact steps:

1. **Update `reference/vapor_fortran/criteria.json` (v10 -> v11):**
   - Insert `discrimination.met_vapor_fields_nonzero` (sorted alphabetically within `discrimination`, 1-space JSON indent, `sort_keys=True`).
   - Update `approved_at` (date of Gate D-9 approval) and append a `v11` sentence to `revision_note` documenting only the new `discrimination.met_vapor_fields_nonzero` entry. Leave `contract_revision`, `contract_sha256`, and all existing `fields`, `checks`, and `discrimination` entries unchanged.
2. **Update `tools/test_compare_vapor_reference.py` (`35.2.1` scope extension note):**
   - Add `"vapor_met_bare_soil_on": fixture("vapor_met_bare_soil_on", vapor=vapor)` in `DiscriminationTests.fixtures()` (`tools/test_compare_vapor_reference.py:345-369`), matching the `30.6.1` precedent, so `python3 -m unittest discover -s tools -p 'test_*.py'` passes without `Reject: discrimination: fixture for vapor_met_bare_soil_on not found`.
   - Run `python3 -m tools.compare_vapor_reference discrimination --output .development/35.2.1/discrimination.json` and confirm all checks (including the 5 new `met_vapor_fields_nonzero` checks) report `PASS`.
3. **Rebind `CRITERIA_SHA256` across all 7 Rust test pin files:**
   - `crates/hydrus-core/tests/vapor_met_parity.rs`
   - `crates/hydrus-core/tests/vapor_fortran_parity.rs`
   - `crates/hydrus-core/tests/vapor_heat_boundary_parity.rs`
   - `crates/hydrus-core/tests/vapor_met_enbal_parity.rs`
   - `crates/hydrus-core/tests/vapor_met_tlevel_parity.rs`
   - `crates/hydrus-core/tests/vapor_nonuniform_parity.rs`
   - `crates/hydrus-core/tests/vapor_nonuniform_timestep_controller.rs`
   (One-line `CRITERIA_SHA256` constant update in the 6 non-`vapor_met_parity` files.)
4. **Add asserting test in [`crates/hydrus-core/tests/vapor_met_parity.rs`](../../crates/hydrus-core/tests/vapor_met_parity.rs):**
   - Read `o.criteria["discrimination"]["met_vapor_fields_nonzero"]`, validate `cases == ["vapor_met_bare_soil_on"]`, `rule == "max_abs_exceeds_zero_floor_each_case"`, `factor_of_tolerance`, and `fields`, and assert both the pinned Fortran fixture (`o.fixture["vapor_fields"][field]`) and the Rust candidate (`o.run.vapor[field]`) satisfy `max_abs > 0.0` and have at least one post-initial (`t > 0`) point strictly above `fraction * factor_of_tolerance * max_n |row[n]|` (matching `vapor_fortran_parity.rs:1919-1949`).
   - Optionally assert Rust `o.run.steps` has nonzero `vapor_contents_new` as a standalone solver diagnostic.
5. **Verify:** Run the 7 release parity binaries (`cargo test -p hydrus-core --release --test ...`) and `python3 -m unittest discover -s tools -p 'test_*.py'`.

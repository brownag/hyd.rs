//! Structural checks and measurement harness for the energy-balance met case
//! `vapor_met_enbal_bare_soil_on` (`lEnBal=t`), replayed on Fortran's printed step schedule (D-17).
//!
//! The always-on tests pin the fixture and sidecar and check the replay structure; they assert no
//! parity bounds. The `#[ignore]`d `measure_enbal` test writes the numbers behind
//! `planning/master/M6_ENERGY_BALANCE_MEASUREMENT.md` to `.development/34.5.1/`:
//!
//! `cargo test -p hydrus-core --release --test vapor_met_enbal_parity -- --ignored --nocapture measure_enbal`

#[path = "support/vapor_met.rs"]
mod vapor_met;

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Instant,
};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use vapor_met::{MetRun, RunOptions, ENBAL_CASE, VAPOR_FIELDS};

const FIXTURE_SHA256: &str = "eef76873f9f24d619c0802e90b5c1332c58d2d8187da0107d73dfc9e8c5ae69e";
const SIDECAR_SHA256: &str = "3ecbfcb3780fe51cf3da6e97d5ead4b128183211f610f25f91d6e47adf2798d7";
const EXECUTABLE_SHA256: &str = "87969711f9241b836ad04e24c1987c46e58de2c035d09270ef5c0a33b0519638";
const CRITERIA_SHA256: &str = "48b2b5fa802d3c507df7a044110fe88571682f8ddbe9c2139925f25bb462b7a9";
const STEP_COUNT: usize = 4322;
const TERMS: [&str; 7] = [
    "rns",
    "rnl",
    "rn",
    "sens_flux",
    "lat_evap",
    "heat_fl",
    "balance",
];

fn ref_dir() -> PathBuf {
    vapor_met::repo_root().join("reference/vapor_fortran")
}

fn sha256_hex(path: &Path) -> String {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn fixture_path() -> PathBuf {
    ref_dir().join(format!("fixtures/{ENBAL_CASE}.json"))
}

fn load_fixture() -> &'static Value {
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        assert_eq!(sha256_hex(&fixture_path()), FIXTURE_SHA256, "fixture pin");
        let v: Value = serde_json::from_slice(&fs::read(fixture_path()).unwrap()).unwrap();
        assert_eq!(v["case_id"], ENBAL_CASE);
        v
    })
}

fn load_sidecar() -> &'static Value {
    static SIDECAR: OnceLock<Value> = OnceLock::new();
    SIDECAR.get_or_init(|| {
        assert_eq!(
            sha256_hex(&vapor_met::enbal_sidecar_path()),
            SIDECAR_SHA256,
            "sidecar pin"
        );
        let v = vapor_met::read_gz_json(&vapor_met::enbal_sidecar_path());
        assert_eq!(v["case_id"], ENBAL_CASE);
        v
    })
}

/// The enbal run and its wall-clock seconds.
fn met_run() -> &'static (MetRun, f64) {
    static RUN: OnceLock<(MetRun, f64)> = OnceLock::new();
    RUN.get_or_init(|| {
        let start = Instant::now();
        let run = vapor_met::run_met_case(RunOptions {
            case: Some(ENBAL_CASE),
            ..RunOptions::default()
        })
        .unwrap_or_else(|e| panic!("enbal run failed: {e}"));
        (run, start.elapsed().as_secs_f64())
    })
}

fn vec_f64(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|v| v.as_f64().expect("number"))
        .collect()
}

fn matrix(value: &Value) -> Vec<Vec<f64>> {
    value
        .as_array()
        .expect("matrix")
        .iter()
        .map(vec_f64)
        .collect()
}

// ----------------------------------------------------------------------------------------------
// Structural tests (no parity bounds)
// ----------------------------------------------------------------------------------------------

#[test]
fn fixture_and_sidecar_are_pinned_to_one_executable() {
    let fixture = load_fixture();
    let sidecar = load_sidecar();
    assert_eq!(fixture["manifest"]["executable_sha256"], EXECUTABLE_SHA256);
    assert_eq!(sidecar["manifest"]["executable_sha256"], EXECUTABLE_SHA256);
    for (label, v) in [("fixture", fixture), ("sidecar", sidecar)] {
        let hashes = v["manifest"]["input_sha256"].as_object().expect("hashes");
        for name in ["SELECTOR.IN", "PROFILE.DAT", "ATMOSPH.IN", "Meteo.in"] {
            assert_eq!(
                sha256_hex(&vapor_met::case_dir_for(ENBAL_CASE).join(name)),
                hashes[name].as_str().expect("input hash"),
                "{name} differs from the {label} manifest"
            );
        }
    }
}

#[test]
fn sidecar_rows_match_steps() {
    let sidecar = load_sidecar();
    let rows = sidecar["rows"].as_array().unwrap().len();
    let steps = sidecar["steps"].as_array().unwrap().len();
    assert_eq!(rows, steps);
    assert_eq!(steps, STEP_COUNT);
}

#[test]
fn rust_runs_every_step_and_lands_on_the_print_times() {
    let (run, _) = met_run();
    assert_eq!(run.steps.len(), STEP_COUNT);
    assert!(run
        .steps
        .iter()
        .all(|s| s.energy.is_some() && s.dt_max_t.is_some()));
    let prints = &run.time_points[1..];
    assert_eq!(prints.len(), 10);
    for &tp in prints {
        assert!(
            run.steps.iter().any(|s| s.time.to_bits() == tp.to_bits()),
            "no step ends bitwise on print time {tp}"
        );
    }
    // Every step that does not end on a print time takes the printed RUN_INF `dt` (D-17), so
    // compensating duration errors cannot hide behind exact print-time endpoints. The accepted
    // `timestep` is a difference of accumulated times, so it carries a few ulp of `t` (1e-12 h).
    let steps = load_sidecar()["steps"].as_array().unwrap().clone();
    assert_eq!(steps.len(), STEP_COUNT);
    for (i, s) in run.steps.iter().enumerate() {
        if prints.iter().any(|tp| tp.to_bits() == s.time.to_bits()) {
            continue;
        }
        let printed = steps[i]["dt"].as_f64().unwrap();
        assert!(
            (s.timestep - printed).abs() <= 1e-12,
            "step {}: replayed dt {} != printed dt {printed}",
            i + 1,
            s.timestep
        );
    }
    let fixture = load_fixture();
    assert_eq!(vec_f64(&fixture["time_points"]), run.time_points);
    assert_eq!(run.head.len(), run.time_points.len());
}

#[test]
fn step_one_dt_max_t_against_fortran_step_two_dt() {
    let (run, _) = met_run();
    let steps = load_sidecar()["steps"].as_array().unwrap();
    let dt_opt = steps[1]["dt"].as_f64().unwrap();
    let [p1, p2] = run.steps[0].dt_max_t.unwrap();
    eprintln!(
        "step-1 dtMaxT pass1 {p1:e} pass2 {p2:e} vs Fortran step-2 dt (dtOpt) {dt_opt:e}; replayed step-1 dt {}",
        run.steps[0].timestep
    );
}

// ----------------------------------------------------------------------------------------------
// Measurement (reported, never asserted)
// ----------------------------------------------------------------------------------------------

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let rank = ((p * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
    sorted[rank - 1]
}

fn sorted(v: &[f64]) -> Vec<f64> {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s
}

fn dist(values: &[f64]) -> Value {
    let s = sorted(values);
    json!({"n": s.len(), "min": s.first(), "p50": percentile(&s,0.5), "p90": percentile(&s,0.9),
           "p99": percentile(&s,0.99), "max": s.last(), "mean": values.iter().sum::<f64>()/values.len().max(1) as f64})
}

/// Half a unit in the 5th significant digit (`e13.5` print floor).
fn e135_floor(x: f64) -> f64 {
    if x == 0.0 {
        0.0
    } else {
        0.5 * 10f64.powi(x.abs().log10().floor() as i32 - 4)
    }
}

fn term_of(row: &hydrus_core::MeteoOutRow, name: &str) -> f64 {
    f64::from(match name {
        "rns" => row.rns,
        "rnl" => row.rnl,
        "rn" => row.rn,
        "sens_flux" => row.sens_flux,
        "lat_evap" => row.lat_evap,
        "heat_fl" => row.heat_fl,
        _ => row.balance,
    })
}

fn min_adjacent_dx(depths: &[f64]) -> Vec<f64> {
    let n = depths.len();
    (0..n)
        .map(|i| {
            let mut best = f64::INFINITY;
            if i > 0 {
                best = best.min((depths[i] - depths[i - 1]).abs());
            }
            if i + 1 < n {
                best = best.min((depths[i + 1] - depths[i]).abs());
            }
            best
        })
        .collect()
}

fn ulp32(x: f64) -> f64 {
    let a = x.abs() as f32;
    f64::from(a.next_up()) - f64::from(a)
}

/// One evaluated field row: Rust and Fortran values with the error and its bound.
struct FieldRow {
    name: &'static str,
    time: f64,
    node: usize,
    rust: f64,
    reference: f64,
    err: f64,
    bound: f64,
}

/// The 12 met fields at the fixture print times under the `fields` rules of `criteria.json`,
/// applied as `vapor_met_parity.rs` does: `bound = max(absolute + relative*|ref|,
/// fraction*max|ref| per field/time)`, raised by `ulp_multiple * ulp32(T) * max(con_vt, 3 nodes)
/// / dx_min` when present. Shared by the measurement and the asserting test.
fn evaluate_fields(run: &MetRun, fixture: &Value, crit: &Value) -> Vec<FieldRow> {
    let temperature = matrix(&fixture["temperature_c"]);
    let con_vt = matrix(&fixture["vapor_fields"]["con_vt"]);
    let dx_min = min_adjacent_dx(&run.node_depths);
    type FieldRows<'a> = (&'static str, &'a Vec<Vec<f64>>, Vec<Vec<f64>>);
    let mut fields: Vec<FieldRows> = vec![
        ("head", &run.head, matrix(&fixture["head"])),
        (
            "liquid_moisture",
            &run.liquid_moisture,
            matrix(&fixture["liquid_moisture"]),
        ),
        (
            "temperature_c",
            &run.temperature_c,
            matrix(&fixture["temperature_c"]),
        ),
    ];
    for name in VAPOR_FIELDS {
        fields.push((
            name,
            &run.vapor[name],
            matrix(&fixture["vapor_fields"][name]),
        ));
    }
    assert_eq!(fields.len(), 12);
    let mut out = Vec::new();
    for (name, cand, reference) in fields {
        let c = &crit["fields"][name];
        let absolute = c["absolute"].as_f64().expect("absolute");
        let relative = c["relative"].as_f64().expect("relative");
        let fraction = c["zero_rule"]["fraction"].as_f64();
        let ulp = c["zero_rule"]["ulp_multiple"].as_f64();
        assert_eq!(cand.len(), reference.len(), "{name}: time-row count");
        for (ti, &time) in run.time_points.iter().enumerate() {
            assert_eq!(cand[ti].len(), reference[ti].len(), "{name}@{time}: shape");
            let floor = fraction.map_or(0.0, |f| {
                f * reference[ti].iter().fold(0.0_f64, |m, r| m.max(r.abs()))
            });
            for i in 0..reference[ti].len() {
                let (cv, r) = (cand[ti][i], reference[ti][i]);
                let mut bound = (absolute + relative * r.abs()).max(floor);
                if let Some(m) = ulp {
                    let lo = i.saturating_sub(1);
                    let hi = (i + 1).min(con_vt[ti].len() - 1);
                    let cmax = con_vt[ti][lo..=hi]
                        .iter()
                        .fold(0.0_f64, |a, v| a.max(v.abs()));
                    bound = bound.max(m * ulp32(temperature[ti][i]) * cmax / dx_min[i]);
                }
                out.push(FieldRow {
                    name,
                    time,
                    node: i,
                    rust: cv,
                    reference: r,
                    err: (cv - r).abs(),
                    bound,
                });
            }
        }
    }
    out
}

/// Statistics of [`evaluate_fields`] per field for the measurement report.
fn measure_fields(run: &MetRun, fixture: &Value) -> Value {
    let criteria_path = ref_dir().join("criteria.json");
    assert_eq!(sha256_hex(&criteria_path), CRITERIA_SHA256, "criteria pin");
    let crit: Value = serde_json::from_slice(&fs::read(&criteria_path).unwrap()).unwrap();
    let evaluated = evaluate_fields(run, fixture, &crit);
    let mut out = serde_json::Map::new();
    let mut names: Vec<&str> = evaluated.iter().map(|r| r.name).collect();
    names.dedup();
    for name in names {
        // (error, time, depth, ref, bound)
        let mut max_abs = (-1.0_f64, 0.0, 0.0, 0.0, 0.0);
        let mut max_rel = (-1.0_f64, 0.0, 0.0, 0.0, 0.0);
        let mut worst_ratio = (-1.0_f64, 0.0, 0.0, 0.0, 0.0);
        let (mut rows, mut fails) = (0usize, 0usize);
        for row in evaluated.iter().filter(|r| r.name == name) {
            let (cv, r, err, bound, time) = (row.rust, row.reference, row.err, row.bound, row.time);
            let depth = run.node_depths[row.node];
            rows += 1;
            if !(cv.is_finite() && err <= bound) {
                fails += 1;
            }
            if err > max_abs.0 {
                max_abs = (err, time, depth, r, bound);
            }
            if r != 0.0 && err / r.abs() > max_rel.0 {
                max_rel = (err / r.abs(), time, depth, r, bound);
            }
            let ratio = if bound > 0.0 {
                err / bound
            } else if err == 0.0 {
                0.0
            } else {
                f64::INFINITY
            };
            if ratio > worst_ratio.0 {
                worst_ratio = (ratio, time, depth, r, bound);
            }
        }
        let loc = |t: (f64, f64, f64, f64, f64)| json!({"value": t.0, "time": t.1, "depth": t.2, "reference": t.3, "bound": t.4});
        out.insert(
            name.to_owned(),
            json!({"rows": rows, "fails": fails, "pass": fails == 0,
                   "max_abs": loc(max_abs), "max_rel": loc(max_rel), "max_error_over_bound": loc(worst_ratio)}),
        );
    }
    Value::Object(out)
}

#[test]
#[ignore = "measurement: writes .development/34.5.1/ (run with --ignored --nocapture)"]
fn measure_enbal() {
    let (run, run_seconds) = met_run();
    let fixture = load_fixture();
    let sidecar = load_sidecar();
    let rows = sidecar["rows"].as_array().unwrap();
    let steps = sidecar["steps"].as_array().unwrap();
    let n = run.steps.len();
    assert_eq!(n, rows.len());

    let fields = measure_fields(run, fixture);

    // Energy terms, per step.
    let mut terms = serde_json::Map::new();
    let mut signed: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let mut fort_term: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let mut rust_term: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for name in TERMS {
        let f: Vec<f64> = rows.iter().map(|r| r[name].as_f64().unwrap()).collect();
        let r: Vec<f64> = run
            .steps
            .iter()
            .map(|s| term_of(s.energy.as_ref().unwrap(), name))
            .collect();
        let d: Vec<f64> = r.iter().zip(&f).map(|(a, b)| a - b).collect();
        let abs: Vec<f64> = d.iter().map(|x| x.abs()).collect();
        let at = |v: &[f64]| {
            let i = (0..v.len()).fold(0, |b, i| if v[i] > v[b] { i } else { b });
            (i, v[i])
        };
        let (im, vm) = at(&abs);
        let rel: Vec<f64> = (0..n)
            .map(|i| {
                if f[i] != 0.0 {
                    abs[i] / f[i].abs()
                } else {
                    0.0
                }
            })
            .collect();
        let (ir, vr) = at(&rel);
        let ratio: Vec<f64> = (0..n)
            .map(|i| {
                let fl = e135_floor(f[i]);
                if fl > 0.0 {
                    abs[i] / fl
                } else {
                    0.0
                }
            })
            .collect();
        let scale = f.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        let sign_agree = (0..n)
            .filter(|&i| f[i] != 0.0 && r[i] != 0.0 && (f[i] > 0.0) == (r[i] > 0.0))
            .count();
        let sign_opp = (0..n)
            .filter(|&i| f[i] != 0.0 && r[i] != 0.0 && (f[i] > 0.0) != (r[i] > 0.0))
            .count();
        // OLS rust = a + b*fortran
        let (mf, mr) = (
            f.iter().sum::<f64>() / n as f64,
            r.iter().sum::<f64>() / n as f64,
        );
        let sxx: f64 = f.iter().map(|x| (x - mf).powi(2)).sum();
        let sxy: f64 = f.iter().zip(&r).map(|(x, y)| (x - mf) * (y - mr)).sum();
        let slope = sxy / sxx;
        terms.insert(
            name.to_owned(),
            json!({
                "abs_diff": dist(&abs),
                "max_abs": {"value": vm, "step": im + 1, "time": rows[im]["time"], "rust": r[im], "fortran": f[im]},
                "max_rel": {"value": vr, "step": ir + 1, "time": rows[ir]["time"], "rust": r[ir], "fortran": f[ir]},
                "max_abs_over_term_scale": vm / scale, "fortran_max_abs": scale,
                "max_abs_over_e135_floor": ratio.iter().cloned().fold(0.0, f64::max),
                "signed_diff": dist(&d),
                "sign_agree": sign_agree, "sign_opposite": sign_opp,
                "ols_slope": slope, "ols_intercept": mr - slope * mf,
            }),
        );
        signed.insert(name, d);
        fort_term.insert(name, f);
        rust_term.insert(name, r);
    }

    // Balance closure.
    let closure = json!({
        "rust_abs_balance": dist(&rust_term["balance"].iter().map(|x| x.abs()).collect::<Vec<_>>()),
        "fortran_abs_balance": dist(&fort_term["balance"].iter().map(|x| x.abs()).collect::<Vec<_>>()),
        "fortran_e135_floor_at_p50_of_hf": e135_floor(1.0),
    });

    // dtMaxT and replay.
    let dt_opt = steps[1]["dt"].as_f64().unwrap();
    let dtm: [Vec<f64>; 2] = [0, 1].map(|p| {
        run.steps
            .iter()
            .map(|s| f64::from(s.dt_max_t.unwrap()[p]))
            .collect()
    });
    let ratio: [Vec<f64>; 2] =
        [0, 1].map(|p| (0..n).map(|i| dtm[p][i] / run.steps[i].timestep).collect());
    let below: [usize; 2] = [0, 1].map(|p| {
        (0..n)
            .filter(|&i| dtm[p][i] < run.steps[i].timestep * (1.0 - 1e-6))
            .count()
    });
    let time_err: Vec<f64> = (0..n)
        .map(|i| (run.steps[i].time - steps[i]["time"].as_f64().unwrap()).abs())
        .collect();
    let (ite, vte) = time_err
        .iter()
        .enumerate()
        .fold((0, 0.0), |b, (i, &v)| if v > b.1 { (i, v) } else { b });
    let dt_err: Vec<f64> = (0..n)
        .map(|i| (run.steps[i].timestep - steps[i]["dt"].as_f64().unwrap()).abs())
        .collect();
    let (itd, vtd) = dt_err
        .iter()
        .enumerate()
        .fold((0, 0.0), |b, (i, &v)| if v > b.1 { (i, v) } else { b });
    let dtmax_t = json!({
        "fortran_dt_opt_step2_dt": dt_opt,
        "step1_dt_max_t": [dtm[0][0], dtm[1][0]],
        "step1_replayed_dt": run.steps[0].timestep,
        "pass1_dt_max_t": dist(&dtm[0]), "pass2_dt_max_t": dist(&dtm[1]),
        "pass2_dt_max_t_over_replayed_dt": dist(&ratio[1]),
        "pass1_dt_max_t_over_replayed_dt": dist(&ratio[0]),
        "steps_dt_max_t_below_replayed_dt": {"pass1": below[0], "pass2": below[1]},
        "pass2_dt_max_t_at_plateau_steps_over_dt_opt": dist(&(1..n).filter(|&i| (steps[i]["dt"].as_f64().unwrap() - dt_opt).abs() < 1e-9).map(|i| dtm[1][i] / dt_opt).collect::<Vec<_>>()),
        "replay_time_error": {"max_abs": vte, "step": ite + 1, "dist": dist(&time_err)},
        "replay_dt_error_vs_printed": {"max_abs": vtd, "step": itd + 1, "note": "differs only on print-alignment steps by construction"},
    });

    // Top mode (kod) and rTop/vTop.
    let sign = |k: i64| if k < 0 { -1 } else { 1 };
    let mismatches: Vec<usize> = (0..n)
        .filter(|&i| {
            sign(i64::from(run.steps[i].kod_top)) != sign(steps[i]["kod_t"].as_i64().unwrap())
        })
        .collect();
    let changes = |ks: Vec<i64>| {
        let mut out = Vec::new();
        let mut prev = -4;
        for (i, k) in ks.into_iter().enumerate() {
            if sign(k) != sign(prev) {
                out.push(json!([i + 1, k]));
            }
            prev = k;
        }
        out
    };
    let rust_changes = changes(run.steps.iter().map(|s| i64::from(s.kod_top)).collect());
    let fort_changes = changes(steps.iter().map(|s| s["kod_t"].as_i64().unwrap()).collect());
    let r_top: Vec<f64> = run.steps.iter().map(|s| s.r_top).collect();
    let flux_mode = |ks: &[i64]| ks.iter().filter(|&&k| k < 0).count();
    let rk: Vec<i64> = run.steps.iter().map(|s| i64::from(s.kod_top)).collect();
    let fk: Vec<i64> = steps.iter().map(|s| s["kod_t"].as_i64().unwrap()).collect();
    let top_mode = json!({
        "kod_sign_mismatch_steps": mismatches.len(),
        "first_mismatch_steps": mismatches.iter().take(10).map(|i| i + 1).collect::<Vec<_>>(),
        "rust_flux_mode_steps": flux_mode(&rk), "fortran_flux_mode_steps": flux_mode(&fk),
        "rust_sign_changes_at_step": rust_changes, "fortran_sign_changes_at_step": fort_changes,
        "rust_r_top": dist(&r_top),
        // Switching diagnostics: accepted-state `rTop` vs the switching `vTop` (not `UpdateEnergy`).
        "switching_steps_r_top_gt_v_top": run.steps.iter().filter(|s| s.r_top > s.v_top).count(),
        "switching_steps_r_top_gt_v_top_in_head_mode": run.steps.iter().filter(|s| s.kod_top > 0 && s.r_top > s.v_top).count(),
        // Steps where `UpdateEnergy` changed the terms, from the driver's report.
        "update_energy_corrected_steps": {
            "pass1": run.steps.iter().filter(|s| s.corrected.unwrap()[0]).count(),
            "pass2": run.steps.iter().filter(|s| s.corrected.unwrap()[1]).count(),
            "pass2_in_head_mode": run.steps.iter().filter(|s| s.kod_top > 0 && s.corrected.unwrap()[1]).count(),
            "pass2_in_flux_mode": run.steps.iter().filter(|s| s.kod_top < 0 && s.corrected.unwrap()[1]).count(),
        },
    });

    // Record-boundary check (descriptive). Steps that start exactly at a record time.
    let record_times: Vec<f64> = run.records.iter().map(|r| r.0).collect();
    let mut after_idx: Vec<usize> = Vec::new();
    for i in 0..n {
        let start = if i == 0 { 0.0 } else { run.steps[i - 1].time };
        if record_times.iter().any(|&t| t > 0.0 && start == t) {
            after_idx.push(i);
        }
    }
    let mut boundary = serde_json::Map::new();
    for name in TERMS {
        let d = &signed[name];
        let first: Vec<f64> = after_idx.iter().map(|&i| d[i]).collect();
        let next4: Vec<f64> = after_idx
            .iter()
            .flat_map(|&i| (i + 1..(i + 5).min(n)).map(|j| d[j]))
            .collect();
        // Disjoint baseline: neither a boundary step nor one of the four steps after it.
        let rest: Vec<f64> = (0..n)
            .filter(|&i| !after_idx.iter().any(|&b| (b..b + 5).contains(&i)))
            .map(|i| d[i].abs())
            .collect();
        let first_abs: Vec<f64> = first.iter().map(|x| x.abs()).collect();
        boundary.insert(
            name.to_owned(),
            json!({"first_step_after_record_signed_diff": first,
                   "first_step_abs": dist(&first_abs),
                   "next4_steps_abs": dist(&next4.iter().map(|x| x.abs()).collect::<Vec<_>>()),
                   "all_other_steps_abs": dist(&rest)}),
        );
    }
    let boundary = json!({
        "record_times": record_times,
        "steps_starting_at_record_time": after_idx.iter().map(|i| i + 1).collect::<Vec<_>>(),
        "per_term": boundary,
    });

    let summary = json!({
        "case": ENBAL_CASE, "steps": n, "enbal_run_wall_clock_seconds": run_seconds,
        "fields": fields, "terms": terms, "balance_closure": closure,
        "dt_max_t_and_replay": dtmax_t, "top_mode": top_mode, "record_boundary": boundary,
    });
    let dir = vapor_met::repo_root().join(".development/34.5.1");
    fs::create_dir_all(&dir).unwrap();
    let text = serde_json::to_string_pretty(&summary).unwrap();
    fs::write(dir.join("measurement.json"), &text).unwrap();
    // Per-step table for offline inspection.
    let mut csv = String::from("step,time_rust,time_fortran,kod_rust,kod_fortran,r_top,v_top");
    for name in TERMS {
        csv += &format!(",{name}_rust,{name}_fortran");
    }
    csv.push('\n');
    for i in 0..n {
        let s = &run.steps[i];
        csv += &format!(
            "{},{},{},{},{},{},{}",
            i + 1,
            s.time,
            steps[i]["time"],
            s.kod_top,
            steps[i]["kod_t"],
            s.r_top,
            s.v_top
        );
        for name in TERMS {
            csv += &format!(",{},{}", rust_term[name][i], fort_term[name][i]);
        }
        csv.push('\n');
    }
    fs::write(dir.join("per_step.csv"), csv).unwrap();
    // Compact text view of the headline numbers.
    let mut t = format!("enbal run wall clock: {run_seconds:.2} s\n");
    for (name, v) in fields.as_object().unwrap() {
        t += &format!(
            "field {name}: pass={} fails={}/{} max_abs={:.6e} (t={}, depth={}) max_rel={:.4e} worst_err/bound={:.3}\n",
            v["pass"], v["fails"], v["rows"], v["max_abs"]["value"].as_f64().unwrap(),
            v["max_abs"]["time"], v["max_abs"]["depth"], v["max_rel"]["value"].as_f64().unwrap(),
            v["max_error_over_bound"]["value"].as_f64().unwrap_or(f64::INFINITY)
        );
    }
    for (name, v) in summary["terms"].as_object().unwrap() {
        t += &format!(
            "term {name}: max_abs={:.5e} (step {}) p50={:.3e} p90={:.3e} p99={:.3e} max_rel={:.3e}\n",
            v["max_abs"]["value"].as_f64().unwrap(), v["max_abs"]["step"],
            v["abs_diff"]["p50"].as_f64().unwrap(), v["abs_diff"]["p90"].as_f64().unwrap(),
            v["abs_diff"]["p99"].as_f64().unwrap(), v["max_rel"]["value"].as_f64().unwrap()
        );
    }
    fs::write(dir.join("measurement.txt"), &t).unwrap();
    eprintln!("{t}");
}

// ----------------------------------------------------------------------------------------------
// Asserting parity tests (bounds read from criteria.json, never hard-coded here)
// ----------------------------------------------------------------------------------------------

fn load_criteria() -> &'static Value {
    static CRIT: OnceLock<Value> = OnceLock::new();
    CRIT.get_or_init(|| {
        let path = ref_dir().join("criteria.json");
        assert_eq!(
            sha256_hex(&path),
            CRITERIA_SHA256,
            "criteria.json SHA-256 differs from the pinned value"
        );
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap()
    })
}

/// `absolute` of `checks.<name>`, after asserting the entry is `relative 0`, `scale none`, MJ/m2/d.
fn load_energy_bound(name: &str) -> f64 {
    let entry = &load_criteria()["checks"][name];
    assert!(entry.is_object(), "criteria.json missing checks.{name}");
    assert_eq!(entry["relative"].as_f64(), Some(0.0), "{name}.relative");
    assert_eq!(entry["scale"], "none", "{name}.scale");
    assert_eq!(entry["unit"], "MJ/m2/d", "{name}.unit");
    let absolute = entry["absolute"].as_f64().expect("absolute number");
    assert!(absolute.is_finite() && absolute >= 0.0, "{name}.absolute");
    absolute
}

/// The 12 met fields at the fixture print times under the existing `fields` rules
/// ([`evaluate_fields`]).
#[test]
fn enbal_met_fields_pass_existing_criteria() {
    let (run, _) = met_run();
    let fixture = load_fixture();
    let crit = load_criteria();
    assert_eq!(vec_f64(&fixture["time_points"]), run.time_points);
    assert_eq!(vec_f64(&fixture["node_depths"]), run.node_depths);
    let failures: Vec<String> = evaluate_fields(&run, &fixture, &crit)
        .iter()
        .filter(|r| !(r.rust.is_finite() && r.err <= r.bound))
        .map(|r| {
            format!(
                "{} time {} node {} depth {}: rust {:e} fortran {:e} |diff| {:e} > bound {:e}",
                r.name,
                r.time,
                r.node + 1,
                run.node_depths[r.node],
                r.rust,
                r.reference,
                r.err,
                r.bound
            )
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} field rows fail:\n{}",
        failures.len(),
        failures
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn enbal_energy_terms_match_fortran_per_step() {
    let (run, _) = met_run();
    let sidecar = load_sidecar();
    let rows = sidecar["rows"].as_array().unwrap();
    assert_eq!(run.steps.len(), rows.len());
    for (term, check) in [
        ("rns", "meteo_energy_rns"),
        ("rnl", "meteo_energy_rnl"),
        ("rn", "meteo_energy_rn"),
        ("sens_flux", "meteo_energy_sens_flux"),
        ("lat_evap", "meteo_energy_lat_evap"),
        ("heat_fl", "meteo_energy_heat_fl"),
    ] {
        let bound = load_energy_bound(check);
        for (i, (step, row)) in run.steps.iter().zip(rows).enumerate() {
            let rust = term_of(step.energy.as_ref().expect("energy row"), term);
            let fortran = row[term].as_f64().expect("sidecar term");
            let diff = (rust - fortran).abs();
            assert!(
                rust.is_finite() && diff <= bound,
                "{check}: term {term} step {} time {} (sidecar time {}): rust {rust:e} fortran {fortran:e} |diff| {diff:e} > bound {bound:e}",
                i + 1,
                step.time,
                row["time"]
            );
        }
    }
}

#[test]
fn enbal_balance_closure_on_every_rust_step() {
    let (run, _) = met_run();
    let bound = load_energy_bound("meteo_energy_balance_closure");
    assert_eq!(run.steps.len(), STEP_COUNT);
    for (i, step) in run.steps.iter().enumerate() {
        let row = step.energy.as_ref().expect("energy row");
        let balance = term_of(row, "balance");
        assert!(
            balance.is_finite() && balance.abs() <= bound,
            "meteo_energy_balance_closure: step {} time {}: |Balance_rust| {:e} > bound {bound:e}",
            i + 1,
            step.time,
            balance.abs()
        );
        // The exported terms must close on their own as well (signs of `Balance`, `TIME.FOR:1201`).
        let residual = term_of(row, "rn") - term_of(row, "sens_flux") - term_of(row, "lat_evap")
            + term_of(row, "heat_fl");
        assert!(
            residual.is_finite() && residual.abs() <= bound,
            "meteo_energy_balance_closure: step {} time {}: |Rn-H-LE+G| of the exported terms {:e} > bound {bound:e}",
            i + 1,
            step.time,
            residual.abs()
        );
    }
}

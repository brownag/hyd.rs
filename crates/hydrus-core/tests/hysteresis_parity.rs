//! Structural checks, rollback invariants, parity assertions, and measurement
//! harness for M7 hysteresis (`iHyst = 1, 2, 3`, `iKappa = ±1`) against the
//! seven pinned Fortran fixtures under `reference/hysteresis_fortran/`.
//!
//! Always-on tests assert fixture/executable/criteria provenance pins, solver
//! execution across all seven cases, qualitative hysteretic physics
//! (`iHyst = 1, 2, 3`), atomic rollback on step retries/failures, typed
//! cross-physics rejections, and Gate H-1 Option A1 parity bounds across
//! `replay`, `adaptive`, and `picard-atm` modes
//! (`reference/hysteresis_fortran/criteria.json`).
//!
//! Run the measurement harness to `.development/35.7.2/`:
//!
//! `cargo test -p hydrus-core --release --test hysteresis_parity -- --ignored --nocapture measure_hysteresis_parity`

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Instant,
};

use hydrus_core::atmospheric::advance_atmospheric_step_with_runoff;
use hydrus_core::deck::{parse_case_decks, CaseDeckTexts, ParsedCaseDeck};
use hydrus_core::heat::vapor::driver::VaporTimestepController;
use hydrus_core::hydraulics::{
    evaluate_kool_parker_node, evaluate_lenhard_node, BoundaryRow, FaceAveraging, HydraulicModel,
    HysteresisMode, HysteresisState, HystereticVanGenuchtenModel, HystereticVanGenuchtenParameters,
    InitialBranch, Mesh1D, VanGenuchtenParameters,
};
use hydrus_core::{
    advance_atmospheric_step, advance_water_step, AtmosphericRates, ForcingEvent, ForcingSchedule,
    ForcingUnits, HydraulicError, LowerBoundaryMode, UpperBoundary, UpperBoundaryMode,
    WaterProductConfig, WaterState, WaterStepError, WaterStepInput, WaterStepPolicy,
    WaterWorkspace,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const EXECUTABLE_SHA256: &str = "af18ed72dbb7aaed33b56afabda5e3ec7d9c74952c8cec48b355a3a1595a9343";
const CRITERIA_SHA256: &str = "0c3566455acf247d53dd5fcef6ec76b704b5ca9f6416221e8c533b648d54610e";
const CONTRACT_SHA256: &str = "ebba9d2663f55df4c5721662811a3ea55cece8b2b31f4fd9332034ce39344286";
const TIME_EPS: f64 = 1.0e-11;
const MINIMUM_PIVOT: f64 = 1.0e-12;

#[derive(Clone, Copy)]
struct CaseSpec {
    id: &'static str,
    fixture_sha256: &'static str,
    i_hyst: i32,
    i_kappa: i32,
}

const CASES: [CaseSpec; 7] = [
    CaseSpec {
        id: "hyst_drain_i1",
        fixture_sha256: "14bde9e320870e8e1ff7cf47caee3525306e13004cf4ea4622a813b80d59e6c0",
        i_hyst: 1,
        i_kappa: -1,
    },
    CaseSpec {
        id: "hyst_imbib_i1",
        fixture_sha256: "cc969686afaed454e0b0677acf65048b89add728269bf3e011e3f32329d29354",
        i_hyst: 1,
        i_kappa: 1,
    },
    CaseSpec {
        id: "hyst_imbib_i2",
        fixture_sha256: "e21795a7e3bea026f7da634843ba9e27c25baa6eef3c1ff5dbc40aa95a93a646",
        i_hyst: 2,
        i_kappa: 1,
    },
    CaseSpec {
        id: "hyst_cycle_i1",
        fixture_sha256: "7f7c1c375004696577f30df62c4c785860440d3f2dccc06b020148c076d9549c",
        i_hyst: 1,
        i_kappa: -1,
    },
    CaseSpec {
        id: "hyst_cycle_i2",
        fixture_sha256: "905841e5d7cfd42deae861ec5c2f2a7a89c675bf462356eab737a85c4559c8d6",
        i_hyst: 2,
        i_kappa: -1,
    },
    CaseSpec {
        id: "hyst_cycle_i3_air",
        fixture_sha256: "18276ac10b113dff294d13c9736355f49ef890585e683532f004682065b07130",
        i_hyst: 3,
        i_kappa: -1,
    },
    CaseSpec {
        id: "hyst_cycle_i3_noair",
        fixture_sha256: "451f925b61f20a64b359434552a05fc7d4bf0ff43072128bbd3b008942ee45cb",
        i_hyst: 3,
        i_kappa: 1,
    },
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

fn ref_dir() -> PathBuf {
    repo_root().join("reference/hysteresis_fortran")
}

fn sha256_hex(path: &Path) -> String {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn load_fixture(spec: CaseSpec) -> &'static Value {
    static CACHE: OnceLock<BTreeMap<&'static str, Value>> = OnceLock::new();
    let map = CACHE.get_or_init(|| {
        let mut out = BTreeMap::new();
        for case in CASES {
            let path = ref_dir().join(format!("fixtures/{}.json", case.id));
            assert_eq!(
                sha256_hex(&path),
                case.fixture_sha256,
                "fixture pin mismatch for {}",
                case.id
            );
            let value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(value["case_id"], case.id);
            out.insert(case.id, value);
        }
        out
    });
    map.get(spec.id).expect("cached fixture")
}

fn parse_deck_from_case_dir(case_id: &str) -> ParsedCaseDeck {
    let dir = ref_dir().join("cases").join(case_id);
    let selector_in = fs::read_to_string(dir.join("SELECTOR.IN")).expect("read SELECTOR.IN");
    let profile_dat = fs::read_to_string(dir.join("PROFILE.DAT")).expect("read PROFILE.DAT");
    let atm_path = dir.join("ATMOSPH.IN");
    let atmosph_in = atm_path
        .is_file()
        .then(|| fs::read_to_string(&atm_path).expect("read ATMOSPH.IN"));
    parse_case_decks(CaseDeckTexts {
        selector_in: &selector_in,
        profile_dat: &profile_dat,
        atmosph_in: atmosph_in.as_deref(),
        meteo_in: None,
    })
    .unwrap_or_else(|e| panic!("{case_id}: deck parse failed: {e}"))
}

fn build_hysteretic_parameters(deck: &ParsedCaseDeck) -> HystereticVanGenuchtenParameters {
    let row = &deck.selector.materials.par[0];
    assert_eq!(row.len(), 10, "expected 10 hysteretic material parameters");
    let drying = VanGenuchtenParameters::new(row[0], row[1], row[2], row[3], row[4]).unwrap();
    HystereticVanGenuchtenParameters::new(drying, row[7], row[8], row[9]).unwrap()
}

fn build_forcing_schedule<'a>(
    deck: &'a ParsedCaseDeck,
) -> Option<(ForcingSchedule<'a>, Vec<(f64, f64)>)> {
    let atm = deck.atmosph.as_ref()?;
    let rows = &atm.rows;
    let to_rates = |r: &hydrus_core::deck::AtmosphRow| AtmosphericRates {
        precipitation: r.prec.abs(),
        evaporation: r.r_soil.abs(),
    };
    let initial = to_rates(&rows[0]);
    let events: Vec<ForcingEvent> = rows
        .windows(2)
        .map(|w| ForcingEvent {
            time: w[0].t_atm,
            rates: to_rates(&w[1]),
        })
        .collect();
    let schedule = ForcingSchedule::new(
        initial,
        events,
        ForcingUnits {
            time: deck.selector.time_unit.trim(),
            water_depth_rate: deck.selector.length_unit.trim(),
        },
    )
    .unwrap();
    let crit_heads = rows
        .iter()
        .map(|r| {
            let demand = r.prec.abs() - r.r_soil.abs();
            if demand >= 0.0 {
                atm.h_crit_s
            } else {
                -r.h_crit_a.abs()
            }
        })
        .collect::<Vec<_>>();
    let intervals = rows
        .iter()
        .zip(crit_heads)
        .map(|(r, h)| (r.t_atm, h))
        .collect();
    Some((schedule, intervals))
}

fn placeholder_row(rhs: f64) -> BoundaryRow {
    BoundaryRow {
        lower: 0.0,
        diagonal: 1.0,
        upper: 0.0,
        rhs,
    }
}

/// Evaluates nodal `(theta, k, cap, kappa)` in bottom-first order using the active hysteresis state.
fn evaluate_nodes_hysteretic(
    params: &HystereticVanGenuchtenParameters,
    state: &WaterState,
    heads: &[f64],
) -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<i8>) {
    let n = heads.len();
    let hyst = state.hysteresis().expect("hysteresis state");
    let mut theta = Vec::with_capacity(n);
    let mut k = Vec::with_capacity(n);
    let mut cap = Vec::with_capacity(n);
    let mut kappa = Vec::with_capacity(n);
    match hyst {
        HysteresisState::KoolParker(kp) => {
            for (i, &h) in heads.iter().enumerate() {
                let eval = evaluate_kool_parker_node(
                    params,
                    kp.mode(),
                    kp.kappa()[i],
                    kp.a_th_s()[i],
                    kp.th_rr()[i],
                    kp.a_ks()[i],
                    kp.con_r()[i],
                    h,
                    h,
                )
                .expect("kool-parker node eval");
                theta.push(eval.theta);
                k.push(eval.conductivity);
                cap.push(eval.capacity);
                kappa.push(kp.kappa()[i]);
            }
        }
        HysteresisState::Lenhard(len) => {
            for (i, &h) in heads.iter().enumerate() {
                let node = len.node(i).expect("lenhard node");
                let outcome =
                    evaluate_lenhard_node(params, &node, h, h).expect("lenhard node eval");
                theta.push(outcome.evaluation.theta);
                k.push(outcome.evaluation.conductivity);
                cap.push(outcome.evaluation.capacity);
                kappa.push(outcome.kappa);
            }
        }
    }
    (theta, k, cap, kappa)
}

fn build_upper_flux_row(
    x: &[f64],
    heads: &[f64],
    k: &[f64],
    cap: &[f64],
    dt: f64,
    cos_alpha: f64,
) -> BoundaryRow {
    let top = x.len() - 1;
    let prev = top - 1;
    let dx_a = x[top] - x[prev];
    let dx = dx_a / 2.0;
    let k_face = 0.5 * (k[top] + k[prev]);
    let storage = cap[top] * dx / dt;
    BoundaryRow {
        lower: -k_face / dx_a,
        diagonal: k_face / dx_a + storage,
        upper: 0.0,
        rhs: storage * heads[top] - k_face * cos_alpha,
    }
}

fn nodal_darcy_velocities(
    x: &[f64],
    head: &[f64],
    k: &[f64],
    cos_alpha: f64,
    v_bot: f64,
    v_top: f64,
) -> Vec<f64> {
    let n = x.len();
    let mut v = vec![0.0; n];
    v[0] = v_bot;
    for i in 1..n - 1 {
        let dxa = x[i + 1] - x[i];
        let dxb = x[i] - x[i - 1];
        let va = -(k[i] + k[i + 1]) / 2.0 * ((head[i + 1] - head[i]) / dxa + cos_alpha);
        let vb = -(k[i] + k[i - 1]) / 2.0 * ((head[i] - head[i - 1]) / dxb + cos_alpha);
        v[i] = (va * dxb + vb * dxa) / (dxa + dxb);
    }
    v[n - 1] = v_top;
    v
}

#[derive(Clone, Debug)]
struct NodeBlockSnapshot {
    time: f64,
    head: Vec<f64>,
    moisture: Vec<f64>,
    k: Vec<f64>,
    c: Vec<f64>,
    flux: Vec<f64>,
    kappa: Vec<i8>,
}

#[derive(Clone, Debug)]
struct StepSnapshot {
    time: f64,
    dt: f64,
    iterations: usize,
    retries: usize,
    kod_top: i32,
    h_top: f64,
    v_top: f64,
    v_bot: f64,
    volume: f64,
    normalized_residual: f64,
}

struct HysteresisRun {
    case_id: &'static str,
    replay_mode: bool,
    wall_seconds: f64,
    node_blocks: Vec<NodeBlockSnapshot>,
    steps: Vec<StepSnapshot>,
    final_state: WaterState,
}

fn integrate_moisture_volume(x: &[f64], theta: &[f64]) -> f64 {
    let mut vol = 0.0;
    for i in 0..x.len() - 1 {
        vol += 0.5 * (theta[i] + theta[i + 1]) * (x[i + 1] - x[i]);
    }
    vol
}

/// Runs one hysteresis case in either Fortran step-schedule replay or adaptive timestepping.
fn run_hysteresis_case(spec: CaseSpec, replay_fortran_dt: bool) -> Result<HysteresisRun, String> {
    run_hysteresis_case_with_opt(spec, replay_fortran_dt, false)
}

fn run_hysteresis_case_with_opt(
    spec: CaseSpec,
    replay_fortran_dt: bool,
    picard_flux_via_atmospheric: bool,
) -> Result<HysteresisRun, String> {
    let start = Instant::now();
    let fixture = load_fixture(spec);
    let deck = parse_deck_from_case_dir(spec.id);
    let sel = &deck.selector;
    let prof = &deck.profile;
    let n = prof.num_np;

    let params = build_hysteretic_parameters(&deck);
    let model = HystereticVanGenuchtenModel::new(params).unwrap();
    let cfg = WaterProductConfig::new_with_hysteresis(
        sel.materials.i_model,
        sel.n_mat,
        sel.materials.i_hyst,
        sel.materials.i_kappa,
    )
    .unwrap()
    .with_cross_physics(
        sel.physics.l_chem,
        sel.physics.l_temp,
        sel.physics.l_vapor,
        sel.physics.l_meteo,
        sel.materials.i_dual_por,
    )
    .unwrap();
    let mode = cfg.hysteresis_mode().unwrap();
    let branch = cfg.initial_branch().unwrap();
    assert_eq!(mode.to_i32(), spec.i_hyst);
    assert_eq!(branch.sign(), spec.i_kappa);

    let mesh = Mesh1D::new(
        prof.x.clone(),
        prof.mat_num.clone(),
        None,
        sel.n_mat,
        0,
        sel.cos_alpha,
    )
    .unwrap();
    let mats = [&params];
    let (hyst_state, initial_theta) = match mode {
        HysteresisMode::KoolParkerRetention
        | HysteresisMode::KoolParkerRetentionAndConductivity => {
            let kp =
                HysteresisState::new_kool_parker(mode, branch, &prof.h_old, &prof.mat_num, &mats)
                    .unwrap();
            let mut th = Vec::with_capacity(n);
            if let HysteresisState::KoolParker(ref inner) = kp {
                for (i, &h) in prof.h_old.iter().enumerate() {
                    let ev = evaluate_kool_parker_node(
                        &params,
                        mode,
                        inner.kappa()[i],
                        inner.a_th_s()[i],
                        inner.th_rr()[i],
                        inner.a_ks()[i],
                        inner.con_r()[i],
                        h,
                        h,
                    )
                    .unwrap();
                    th.push(ev.theta);
                }
            }
            (kp, th)
        }
        HysteresisMode::LenhardEntrappedAir => HysteresisState::new_lenhard_with_initial_theta(
            branch,
            &prof.h_old,
            &prof.mat_num,
            &mats,
        )
        .unwrap(),
    };

    let mut state = WaterState::new(sel.time.t_init, prof.h_old.clone(), initial_theta)
        .unwrap()
        .with_hysteresis(hyst_state)
        .unwrap();
    let transition_cap = if sel.physics.atm_bc || picard_flux_via_atmospheric {
        sel.flow.max_it.max(1)
    } else {
        0
    };
    let mut workspace = WaterWorkspace::with_hysteresis(n, transition_cap, mode).unwrap();

    let retry_factor = if sel.time.d_mul2 > 0.0 && sel.time.d_mul2 < 1.0 {
        1.0 / sel.time.d_mul2
    } else {
        3.0
    };
    let policy = WaterStepPolicy {
        max_iterations: sel.flow.max_it,
        head_tolerance: sel.flow.tol_h,
        water_tolerance: sel.flow.tol_th,
        minimum_timestep: sel.time.dt_min,
        retry_factor,
        minimum_pivot: MINIMUM_PIVOT,
    };

    let forcing = if let Some(sched) = build_forcing_schedule(&deck) {
        Some(sched)
    } else if picard_flux_via_atmospheric {
        let demand = -sel.flow.r_top;
        let rates = AtmosphericRates {
            precipitation: if demand >= 0.0 { demand } else { 0.0 },
            evaporation: if demand < 0.0 { -demand } else { 0.0 },
        };
        let sched = ForcingSchedule::new(
            rates,
            Vec::new(),
            ForcingUnits {
                time: deck.selector.time_unit.trim(),
                water_depth_rate: deck.selector.length_unit.trim(),
            },
        )
        .unwrap();
        let crit = if demand >= 0.0 { 1.0e30 } else { -1.0e30 };
        Some((sched, vec![(sel.time.t_max, crit)]))
    } else {
        None
    };
    let models: [&dyn HydraulicModel; 1] = [&model];
    let sink = vec![0.0; n];

    let mut print_targets = Vec::with_capacity(sel.time.t_print.len());
    let mut prev_t = sel.time.t_init;
    for &t in &sel.time.t_print {
        if t > prev_t + TIME_EPS {
            print_targets.push(t);
            prev_t = t;
        }
    }
    let fixture_t_pts: Vec<f64> = fixture["time_points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert_eq!(fixture_t_pts[0], sel.time.t_init);
    assert_eq!(fixture_t_pts[1..], print_targets[..]);

    let record_block = |time: f64, st: &WaterState, v_bot: f64, v_top: f64| {
        let (theta, k, cap, kappa) = evaluate_nodes_hysteretic(&params, st, st.heads());
        let flux = nodal_darcy_velocities(&prof.x, st.heads(), &k, sel.cos_alpha, v_bot, v_top);
        // Convert bottom-first Rust arrays to top-first NOD_INF.OUT order.
        let rev_f = |v: &[f64]| v.iter().copied().rev().collect::<Vec<_>>();
        let rev_i = |v: &[i8]| v.iter().copied().rev().collect::<Vec<_>>();
        NodeBlockSnapshot {
            time,
            head: rev_f(st.heads()),
            moisture: rev_f(&theta),
            k: rev_f(&k),
            c: rev_f(&cap),
            flux: rev_f(&flux),
            kappa: rev_i(&kappa),
        }
    };

    let mut node_blocks = Vec::with_capacity(fixture_t_pts.len());
    let (_, k0, _, _) = evaluate_nodes_hysteretic(&params, &state, state.heads());
    let dx0 = prof.x[1] - prof.x[0];
    let dxn = prof.x[n - 1] - prof.x[n - 2];
    let init_flux_bot =
        -0.5 * (k0[0] + k0[1]) * ((state.heads()[1] - state.heads()[0]) / dx0 + sel.cos_alpha);
    let init_flux_top = -0.5
        * (k0[n - 1] + k0[n - 2])
        * ((state.heads()[n - 1] - state.heads()[n - 2]) / dxn + sel.cos_alpha);
    node_blocks.push(record_block(
        sel.time.t_init,
        &state,
        init_flux_bot,
        init_flux_top,
    ));

    let mut steps = Vec::new();
    let mut next_print_idx = 0usize;

    let lower = if sel.flow.free_d || sel.flow.kod_bot == -5 {
        LowerBoundaryMode::FreeDrainage
    } else if sel.flow.kod_bot < 0 {
        LowerBoundaryMode::PrescribedFlux {
            flux: sel.flow.r_bot,
        }
    } else {
        LowerBoundaryMode::FixedHead {
            head: prof.h_old[0],
            row: placeholder_row(prof.h_old[0]),
            flux: 0.0,
        }
    };

    if replay_fortran_dt {
        let run_inf = fixture["run_inf_rows"].as_array().unwrap();
        for (step_idx, row) in run_inf.iter().enumerate() {
            let t_cur = state.time();
            let printed_time = row["time"].as_f64().unwrap();
            let printed_dt = row["dt"].as_f64().unwrap();

            let next_print = print_targets[next_print_idx];
            let next_event = forcing
                .as_ref()
                .and_then(|(s, _)| s.events().get(state.atmospheric().event_cursor))
                .map(|e| e.time);
            let t_fix = next_event
                .filter(|&et| et > t_cur + TIME_EPS)
                .map_or(next_print, |et| next_print.min(et));

            let (target_time, step_dt) =
                if (printed_time - t_fix).abs() <= 1.0e-5 || t_cur + printed_dt >= t_fix - 1.0e-9 {
                    (t_fix, t_fix - t_cur)
                } else {
                    (t_cur + printed_dt, printed_dt)
                };

            let upper = if let Some((_, ref intervals)) = forcing {
                let cursor = state.atmospheric().event_cursor.min(intervals.len() - 1);
                UpperBoundary::Atmospheric {
                    critical_head: intervals[cursor].1,
                }
            } else {
                let (_, k_cur, cap_cur, _) =
                    evaluate_nodes_hysteretic(&params, &state, state.heads());
                let top_row = build_upper_flux_row(
                    &prof.x,
                    state.heads(),
                    &k_cur,
                    &cap_cur,
                    step_dt,
                    sel.cos_alpha,
                );
                UpperBoundary::Flux {
                    flux: -sel.flow.r_top,
                    row: top_row,
                }
            };

            let input = WaterStepInput {
                mesh: &mesh,
                materials: &models,
                sink: &sink,
                root_uptake: None,
                timestep: step_dt,
                target_time,
                face_averaging: FaceAveraging::Arithmetic,
                lower,
                upper,
            };
            let report = if let Some((ref sched, _)) = forcing {
                if sel.flow.w_layer {
                    advance_atmospheric_step(&mut state, &mut workspace, input, policy, sched)
                } else {
                    advance_atmospheric_step_with_runoff(
                        &mut state,
                        &mut workspace,
                        input,
                        policy,
                        sched,
                        100.0,
                    )
                }
            } else {
                advance_water_step(&mut state, &mut workspace, input, policy)
            }
            .map_err(|e| {
                format!(
                    "{} replay step {} (t={t_cur}, dt={step_dt}, upper={:?}): {e:?}",
                    spec.id,
                    step_idx + 1,
                    state.atmospheric().upper_mode
                )
            })?;

            let kod_top = if sel.physics.atm_bc {
                match state.atmospheric().upper_mode {
                    UpperBoundaryMode::AtmosphericFlux => -4,
                    UpperBoundaryMode::PondedHead => 4,
                }
            } else {
                sel.flow.kod_top
            };
            let v_bot = report.face_fluxes[0];
            let v_top = report.face_fluxes[n];
            let volume = integrate_moisture_volume(&prof.x, report.water_contents);
            steps.push(StepSnapshot {
                time: report.accepted_time,
                dt: report.timestep,
                iterations: report.iterations,
                retries: report.retries,
                kod_top,
                h_top: state.heads()[n - 1],
                v_top,
                v_bot,
                volume,
                normalized_residual: report.balance.normalized_residual,
            });

            if (state.time() - next_print).abs() <= TIME_EPS {
                node_blocks.push(record_block(next_print, &state, v_bot, v_top));
                next_print_idx += 1;
            }
        }
        assert_eq!(
            next_print_idx,
            print_targets.len(),
            "{}: replay missed print targets",
            spec.id
        );
    } else {
        let mut controller = VaporTimestepController::new(
            sel.time.dt,
            sel.time.dt_min,
            sel.time.dt_max,
            sel.time.d_mul,
            sel.time.d_mul2,
            sel.time.it_min,
            sel.time.it_max,
        );
        let mut current_dt = sel.time.dt;
        let mut linear_retries = 0usize;
        while next_print_idx < print_targets.len() {
            let t_cur = state.time();
            let next_print = print_targets[next_print_idx];
            let next_event = forcing
                .as_ref()
                .and_then(|(s, _)| s.events().get(state.atmospheric().event_cursor))
                .map(|e| e.time);
            let t_fix = next_event
                .filter(|&et| et > t_cur + TIME_EPS)
                .map_or(next_print, |et| next_print.min(et));
            let remaining = t_fix - t_cur;
            let raw_dt = current_dt.min(remaining);
            let (target_time, step_dt) = if remaining - raw_dt <= TIME_EPS {
                (t_fix, remaining)
            } else {
                (t_cur + raw_dt, raw_dt)
            };

            let upper = if let Some((_, ref intervals)) = forcing {
                let cursor = state.atmospheric().event_cursor.min(intervals.len() - 1);
                UpperBoundary::Atmospheric {
                    critical_head: intervals[cursor].1,
                }
            } else {
                let (_, k_cur, cap_cur, _) =
                    evaluate_nodes_hysteretic(&params, &state, state.heads());
                let top_row = build_upper_flux_row(
                    &prof.x,
                    state.heads(),
                    &k_cur,
                    &cap_cur,
                    step_dt,
                    sel.cos_alpha,
                );
                UpperBoundary::Flux {
                    flux: -sel.flow.r_top,
                    row: top_row,
                }
            };

            let input = WaterStepInput {
                mesh: &mesh,
                materials: &models,
                sink: &sink,
                root_uptake: None,
                timestep: step_dt,
                target_time,
                face_averaging: FaceAveraging::Arithmetic,
                lower,
                upper,
            };
            let step_res = if let Some((ref sched, _)) = forcing {
                if sel.flow.w_layer {
                    advance_atmospheric_step(&mut state, &mut workspace, input, policy, sched)
                } else {
                    advance_atmospheric_step_with_runoff(
                        &mut state,
                        &mut workspace,
                        input,
                        policy,
                        sched,
                        100.0,
                    )
                }
            } else {
                advance_water_step(&mut state, &mut workspace, input, policy)
            };
            let report = match step_res {
                Ok(report) => report,
                Err(WaterStepError::Linear(_)) if step_dt / retry_factor >= sel.time.dt_min => {
                    current_dt = (step_dt / retry_factor).max(sel.time.dt_min);
                    linear_retries += 1;
                    continue;
                }
                Err(e) => {
                    return Err(format!(
                        "{} adaptive step {} (t={t_cur}, dt={step_dt}, upper={:?}): {e:?}",
                        spec.id,
                        steps.len() + 1,
                        state.atmospheric().upper_mode
                    ));
                }
            };

            let kod_top = if sel.physics.atm_bc {
                match state.atmospheric().upper_mode {
                    UpperBoundaryMode::AtmosphericFlux => -4,
                    UpperBoundaryMode::PondedHead => 4,
                }
            } else {
                sel.flow.kod_top
            };
            let v_bot = report.face_fluxes[0];
            let v_top = report.face_fluxes[n];
            let volume = integrate_moisture_volume(&prof.x, report.water_contents);
            let step_retries = report.retries + linear_retries;
            linear_retries = 0;
            steps.push(StepSnapshot {
                time: report.accepted_time,
                dt: report.timestep,
                iterations: report.iterations,
                retries: step_retries,
                kod_top,
                h_top: state.heads()[n - 1],
                v_top,
                v_bot,
                volume,
                normalized_residual: report.balance.normalized_residual,
            });

            while next_print_idx < print_targets.len()
                && state.time() >= print_targets[next_print_idx] - TIME_EPS
            {
                node_blocks.push(record_block(
                    print_targets[next_print_idx],
                    &state,
                    v_bot,
                    v_top,
                ));
                next_print_idx += 1;
            }
            if next_print_idx < print_targets.len() {
                let np = print_targets[next_print_idx];
                let ne = forcing
                    .as_ref()
                    .and_then(|(s, _)| s.events().get(state.atmospheric().event_cursor))
                    .map(|e| e.time);
                let next_fix = ne
                    .filter(|&et| et > state.time() + TIME_EPS)
                    .map_or(np, |et| np.min(et));
                current_dt = controller.next_timestep(
                    report.timestep,
                    report.retries,
                    report.iterations,
                    state.time(),
                    next_fix,
                );
            }
        }
    }

    Ok(HysteresisRun {
        case_id: spec.id,
        replay_mode: replay_fortran_dt,
        wall_seconds: start.elapsed().as_secs_f64(),
        node_blocks,
        steps,
        final_state: state,
    })
}

fn run_replay_cached(idx: usize) -> &'static Result<HysteresisRun, String> {
    static REPLAY: [OnceLock<Result<HysteresisRun, String>>; 7] = [
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
    ];
    REPLAY[idx].get_or_init(|| run_hysteresis_case(CASES[idx], true))
}

fn run_adaptive_cached(idx: usize) -> &'static Result<HysteresisRun, String> {
    static ADAPTIVE: [OnceLock<Result<HysteresisRun, String>>; 7] = [
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
    ];
    ADAPTIVE[idx].get_or_init(|| run_hysteresis_case(CASES[idx], false))
}

fn run_picard_atm_cached(idx: usize) -> &'static Result<HysteresisRun, String> {
    static PICARD_ATM: [OnceLock<Result<HysteresisRun, String>>; 3] =
        [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    PICARD_ATM[idx].get_or_init(|| run_hysteresis_case_with_opt(CASES[idx], true, true))
}

// ----------------------------------------------------------------------------------------------
// Always-on structural & rollback tests
// ----------------------------------------------------------------------------------------------

#[test]
fn fixtures_and_cases_match_pinned_hashes() {
    for spec in CASES {
        let fixture = load_fixture(spec);
        assert_eq!(fixture["manifest"]["executable_sha256"], EXECUTABLE_SHA256);
        assert_eq!(fixture["hysteresis_config"]["i_model"], 0);
        assert_eq!(fixture["hysteresis_config"]["i_hyst"], spec.i_hyst);
        assert_eq!(fixture["hysteresis_config"]["i_kappa"], spec.i_kappa);
        let hashes = fixture["manifest"]["input_sha256"].as_object().unwrap();
        let case_dir = ref_dir().join("cases").join(spec.id);
        for (name, expected_hash) in hashes {
            let actual = sha256_hex(&case_dir.join(name));
            assert_eq!(
                actual,
                expected_hash.as_str().unwrap(),
                "{}: {name} differs from fixture manifest",
                spec.id
            );
        }
    }
}

#[test]
fn all_five_kool_parker_cases_complete_cleanly_in_adaptive_and_replay_modes() {
    for (idx, spec) in CASES[..5].iter().enumerate() {
        let fixture = load_fixture(*spec);
        let expected_tps = fixture["time_points"].as_array().unwrap().len();
        let expected_steps = fixture["run_inf_rows"].as_array().unwrap().len();
        let is_atmospheric = spec.id.starts_with("hyst_cycle_");

        for (label, res) in [
            ("replay", run_replay_cached(idx)),
            ("adaptive", run_adaptive_cached(idx)),
        ] {
            let run = res
                .as_ref()
                .unwrap_or_else(|e| panic!("{} ({label}) failed: {e}", spec.id));
            assert_eq!(run.node_blocks.len(), expected_tps, "{}", spec.id);
            if run.replay_mode {
                assert_eq!(run.steps.len(), expected_steps, "{}", spec.id);
            }
            for step in &run.steps {
                assert!(step.time.is_finite());
                assert!(step.dt > 0.0 && step.dt.is_finite());
                assert!(
                    step.iterations >= 3,
                    "{}: iHyst requires Iter >= 3",
                    spec.id
                );
                assert!(step.h_top.is_finite());
                assert!(step.v_top.is_finite());
                assert!(step.v_bot.is_finite());
                assert!(step.volume.is_finite());
                // `UpperBoundary::Atmospheric` re-assembles `top_row` every Picard iteration (~1e-14
                // closure), whereas `UpperBoundary::Flux` freezes the caller `BoundaryRow` at `h_old`.
                let max_res = if is_atmospheric { 1.0e-7 } else { 0.2 };
                assert!(
                    step.normalized_residual < max_res,
                    "{} step at t={}: normalized_residual={}",
                    spec.id,
                    step.time,
                    step.normalized_residual
                );
            }
            for block in &run.node_blocks {
                assert!(block.head.iter().all(|v| v.is_finite()));
                assert!(block.moisture.iter().all(|v| v.is_finite()));
                assert!(block.k.iter().all(|v| v.is_finite() && *v >= 0.0));
                assert!(block.c.iter().all(|v| v.is_finite() && *v >= 0.0));
                assert!(block.flux.iter().all(|v| v.is_finite()));
                assert!(block.kappa.iter().all(|&k| k == -1 || k == 1));
            }
        }
    }
}

#[test]
fn hyst_drain_i1_remains_on_drying_branch() {
    let run = run_replay_cached(0).as_ref().unwrap();
    assert_eq!(run.case_id, "hyst_drain_i1");
    for block in &run.node_blocks {
        assert!(
            block.kappa.iter().all(|&k| k == -1),
            "monotonic drainage should keep kappa = -1 at t={}",
            block.time
        );
    }
}

#[test]
fn hyst_imbib_i1_and_i2_remain_wetting_and_differ_in_conductivity() {
    let imbib_i1 = run_replay_cached(1).as_ref().unwrap();
    let imbib_i2 = run_replay_cached(2).as_ref().unwrap();
    assert_eq!(imbib_i1.case_id, "hyst_imbib_i1");
    assert_eq!(imbib_i2.case_id, "hyst_imbib_i2");

    for run in [imbib_i1, imbib_i2] {
        for block in &run.node_blocks {
            assert!(
                block.kappa.iter().all(|&k| k == 1),
                "{}: monotonic imbibition should keep kappa = +1 at t={}",
                run.case_id,
                block.time
            );
        }
    }

    let last_1 = imbib_i1.node_blocks.last().unwrap();
    let last_2 = imbib_i2.node_blocks.last().unwrap();
    let max_k_diff = last_1
        .k
        .iter()
        .zip(&last_2.k)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);
    assert!(
        max_k_diff > 1.0e-4,
        "iHyst=2 (AKW=KsW/KsD=0.6) must yield distinct K from iHyst=1 (AKW=1.0)"
    );
}

#[test]
fn hyst_cycle_kp_cases_exercise_reversals() {
    for idx in 3..5 {
        let run = run_replay_cached(idx).as_ref().unwrap();
        let mut saw_dry = false;
        let mut saw_wet = false;
        for block in &run.node_blocks {
            for &k in &block.kappa {
                if k == -1 {
                    saw_dry = true;
                } else if k == 1 {
                    saw_wet = true;
                }
            }
        }
        assert!(
            saw_dry && saw_wet,
            "{} must traverse both drying (-1) and wetting (+1) branches",
            run.case_id
        );
    }
}

fn assert_lenhard_case_completes(idx: usize) {
    let spec = CASES[idx];
    let fixture = load_fixture(spec);
    let expected_tps = fixture["time_points"].as_array().unwrap().len();
    for run in [
        run_replay_cached(idx).as_ref().unwrap(),
        run_adaptive_cached(idx).as_ref().unwrap(),
    ] {
        assert_eq!(run.node_blocks.len(), expected_tps, "{}", spec.id);
        let mut saw_dry = false;
        let mut saw_wet = false;
        for block in &run.node_blocks {
            for &k in &block.kappa {
                if k == -1 {
                    saw_dry = true;
                } else if k == 1 {
                    saw_wet = true;
                }
            }
        }
        assert!(saw_dry && saw_wet, "{} must reverse", spec.id);
        match run.final_state.hysteresis().unwrap() {
            HysteresisState::Lenhard(len) => {
                assert!(len.rswaw().iter().all(|v| v.is_finite() && *v <= 1.0));
                assert!(len.sarw().iter().all(|v| v.is_finite() && *v >= 0.0));
                assert!(len.ipsw().iter().all(|&ip| (1..=7).contains(&ip)));
            }
            _ => panic!("expected Lenhard state for {}", spec.id),
        }
    }
}

#[test]
fn hyst_cycle_i3_air_completes_and_exercises_lenhard_reversals() {
    assert_lenhard_case_completes(5);
}

#[test]
fn hyst_cycle_i3_noair_completes_and_exercises_lenhard_reversals() {
    assert_lenhard_case_completes(6);
}

#[test]
fn rollback_preserves_state_atomically_across_kp_and_lenhard_failures() {
    for spec in [CASES[4], CASES[5]] {
        let deck = parse_deck_from_case_dir(spec.id);
        let params = build_hysteretic_parameters(&deck);
        let model = HystereticVanGenuchtenModel::new(params).unwrap();
        let models: [&dyn HydraulicModel; 1] = [&model];
        let n = deck.profile.num_np;
        let mesh = Mesh1D::new(
            deck.profile.x.clone(),
            deck.profile.mat_num.clone(),
            None,
            1,
            0,
            deck.selector.cos_alpha,
        )
        .unwrap();
        let mode = HysteresisMode::from_i32(spec.i_hyst).unwrap().unwrap();
        let branch = InitialBranch::from_i32(spec.i_kappa).unwrap();
        let mats = [&params];
        let (hyst_state, initial_theta) = match mode {
            HysteresisMode::KoolParkerRetention
            | HysteresisMode::KoolParkerRetentionAndConductivity => {
                let kp = HysteresisState::new_kool_parker(
                    mode,
                    branch,
                    &deck.profile.h_old,
                    &deck.profile.mat_num,
                    &mats,
                )
                .unwrap();
                let mut th = Vec::with_capacity(n);
                if let HysteresisState::KoolParker(ref inner) = kp {
                    for (i, &h) in deck.profile.h_old.iter().enumerate() {
                        th.push(
                            evaluate_kool_parker_node(
                                &params,
                                mode,
                                inner.kappa()[i],
                                inner.a_th_s()[i],
                                inner.th_rr()[i],
                                inner.a_ks()[i],
                                inner.con_r()[i],
                                h,
                                h,
                            )
                            .unwrap()
                            .theta,
                        );
                    }
                }
                (kp, th)
            }
            HysteresisMode::LenhardEntrappedAir => HysteresisState::new_lenhard_with_initial_theta(
                branch,
                &deck.profile.h_old,
                &deck.profile.mat_num,
                &mats,
            )
            .unwrap(),
        };

        let mut state = WaterState::new(0.0, deck.profile.h_old.clone(), initial_theta)
            .unwrap()
            .with_hysteresis(hyst_state)
            .unwrap();
        let mut workspace = WaterWorkspace::with_hysteresis(n, 30, mode).unwrap();
        let sink = vec![0.0; n];

        let req = WaterStepInput {
            mesh: &mesh,
            materials: &models,
            sink: &sink,
            root_uptake: None,
            timestep: 0.25,
            target_time: 0.25,
            face_averaging: FaceAveraging::Arithmetic,
            lower: LowerBoundaryMode::PrescribedFlux { flux: 0.0 },
            upper: UpperBoundary::Head {
                head: -5.0,
                row: placeholder_row(-5.0),
                flux: 0.0,
            },
        };

        // 1) max_iterations = 2 fails the Iter >= 3 gate and preserves state bit-identically.
        let before_gate = state.clone();
        let err_gate = advance_water_step(
            &mut state,
            &mut workspace,
            req,
            WaterStepPolicy {
                max_iterations: 2,
                head_tolerance: 100.0,
                water_tolerance: 100.0,
                minimum_timestep: 0.25,
                retry_factor: 3.0,
                minimum_pivot: MINIMUM_PIVOT,
            },
        )
        .unwrap_err();
        assert!(matches!(err_gate, WaterStepError::NonConverged { .. }));
        assert_eq!(state, before_gate);

        // 2) Forced NonConverged after Iter == 2 reversal and retries rolls back atomically.
        let before_retry = state.clone();
        let err_retry = advance_water_step(
            &mut state,
            &mut workspace,
            req,
            WaterStepPolicy {
                max_iterations: 3,
                head_tolerance: 1.0e-15,
                water_tolerance: 1.0e-15,
                minimum_timestep: 0.03,
                retry_factor: 3.0,
                minimum_pivot: MINIMUM_PIVOT,
            },
        )
        .unwrap_err();
        assert!(matches!(
            err_retry,
            WaterStepError::NonConverged { retries, .. } if retries > 0
        ));
        assert_eq!(state, before_retry);

        // 3) Workspace remains valid and converges cleanly on a valid subsequent step.
        let ok = advance_water_step(
            &mut state,
            &mut workspace,
            req,
            WaterStepPolicy {
                max_iterations: 40,
                head_tolerance: 0.5,
                water_tolerance: 5.0e-4,
                minimum_timestep: 1.0e-4,
                retry_factor: 2.0,
                minimum_pivot: MINIMUM_PIVOT,
            },
        )
        .unwrap();
        assert!(ok.iterations >= 3);
        assert!(state.hysteresis().unwrap().kappa()[n - 1] == 1);
    }
}

#[test]
fn typed_rejections_preserve_state_and_enforce_water_only_scope() {
    assert!(matches!(
        WaterProductConfig::new_with_hysteresis(6, 1, 1, -1),
        Err(WaterStepError::Hydraulic(
            HydraulicError::UnsupportedSelector { selector: 6 }
        ))
    ));
    assert!(matches!(
        WaterProductConfig::new_with_hysteresis(0, 2, 1, -1),
        Err(WaterStepError::UnsupportedConfiguration {
            name: "domain_count",
            value: 2
        })
    ));
    assert!(matches!(
        WaterProductConfig::new_with_hysteresis(0, 1, 4, -1),
        Err(WaterStepError::Hydraulic(
            HydraulicError::UnsupportedSelector { selector: 4 }
        ))
    ));
    assert!(matches!(
        WaterProductConfig::new_with_hysteresis(0, 1, 1, 0),
        Err(WaterStepError::Hydraulic(
            HydraulicError::InvalidParameter {
                name: "i_kappa",
                ..
            }
        ))
    ));
    let base = WaterProductConfig::new_with_hysteresis(0, 1, 3, -1).unwrap();
    for (flag, expected) in [
        ((true, false, false, false, 0), "chem_with_hysteresis"),
        ((false, true, false, false, 0), "temp_with_hysteresis"),
        ((false, false, true, false, 0), "vapor_with_hysteresis"),
        ((false, false, false, true, 0), "meteo_with_hysteresis"),
        (
            (false, false, false, false, 1),
            "dual_porosity_with_hysteresis",
        ),
    ] {
        assert!(matches!(
            base.with_cross_physics(flag.0, flag.1, flag.2, flag.3, flag.4),
            Err(WaterStepError::UnsupportedConfiguration { name, .. }) if name == expected
        ));
    }

    // Mismatched workspace mode must fail before mutating state.
    let deck = parse_deck_from_case_dir("hyst_drain_i1");
    let params = build_hysteretic_parameters(&deck);
    let model = HystereticVanGenuchtenModel::new(params).unwrap();
    let models: [&dyn HydraulicModel; 1] = [&model];
    let mesh = Mesh1D::new(
        deck.profile.x.clone(),
        deck.profile.mat_num.clone(),
        None,
        1,
        0,
        1.0,
    )
    .unwrap();
    let mats = [&params];
    let hyst = HysteresisState::new_kool_parker(
        HysteresisMode::KoolParkerRetention,
        InitialBranch::Drying,
        &deck.profile.h_old,
        &deck.profile.mat_num,
        &mats,
    )
    .unwrap();
    let eval0 = params.drying().saturated_water_content().min(0.43);
    let _ = eval0;
    let mut state = WaterState::new(
        0.0,
        deck.profile.h_old.clone(),
        vec![0.40; deck.profile.num_np],
    )
    .unwrap()
    .with_hysteresis(hyst)
    .unwrap();
    let original = state.clone();
    let mut wrong_ws = WaterWorkspace::with_hysteresis(
        deck.profile.num_np,
        0,
        HysteresisMode::LenhardEntrappedAir,
    )
    .unwrap();
    let sink = vec![0.0; deck.profile.num_np];
    let req = WaterStepInput {
        mesh: &mesh,
        materials: &models,
        sink: &sink,
        root_uptake: None,
        timestep: 0.05,
        target_time: 0.05,
        face_averaging: FaceAveraging::Arithmetic,
        lower: LowerBoundaryMode::FreeDrainage,
        upper: UpperBoundary::Flux {
            flux: -0.05,
            row: placeholder_row(0.0),
        },
    };
    let err = advance_water_step(
        &mut state,
        &mut wrong_ws,
        req,
        WaterStepPolicy {
            max_iterations: 20,
            head_tolerance: 1.0,
            water_tolerance: 1.0e-3,
            minimum_timestep: 1.0e-3,
            retry_factor: 2.0,
            minimum_pivot: MINIMUM_PIVOT,
        },
    )
    .unwrap_err();
    assert!(matches!(err, WaterStepError::InvalidWorkspace { .. }));
    assert_eq!(state, original);
}

// ----------------------------------------------------------------------------------------------
// Measurement harness (reported only, never asserts bounds)
// ----------------------------------------------------------------------------------------------

#[derive(Default)]
struct ErrorAccumulator {
    count: usize,
    max_abs: f64,
    max_abs_time: f64,
    max_abs_depth: f64,
    max_abs_rust: f64,
    max_abs_ref: f64,
    max_rel: f64,
    max_rel_time: f64,
    max_rel_depth: f64,
    max_rel_rust: f64,
    max_rel_ref: f64,
    peak_ref: f64,
}

impl ErrorAccumulator {
    fn push(&mut self, time: f64, depth: f64, rust: f64, reference: f64) {
        self.count += 1;
        let abs = (rust - reference).abs();
        self.peak_ref = self.peak_ref.max(reference.abs());
        if abs >= self.max_abs {
            self.max_abs = abs;
            self.max_abs_time = time;
            self.max_abs_depth = depth;
            self.max_abs_rust = rust;
            self.max_abs_ref = reference;
        }
        if reference != 0.0 {
            let rel = abs / reference.abs();
            if rel >= self.max_rel {
                self.max_rel = rel;
                self.max_rel_time = time;
                self.max_rel_depth = depth;
                self.max_rel_rust = rust;
                self.max_rel_ref = reference;
            }
        }
    }

    fn to_json(&self) -> Value {
        let max_abs_over_peak = if self.peak_ref > 0.0 {
            self.max_abs / self.peak_ref
        } else {
            0.0
        };
        json!({
            "rows": self.count,
            "peak_ref": self.peak_ref,
            "max_abs": self.max_abs,
            "max_abs_over_peak_ref": max_abs_over_peak,
            "max_abs_at": {
                "time": self.max_abs_time,
                "depth": self.max_abs_depth,
                "rust": self.max_abs_rust,
                "reference": self.max_abs_ref,
            },
            "max_rel": self.max_rel,
            "max_rel_at": {
                "time": self.max_rel_time,
                "depth": self.max_rel_depth,
                "rust": self.max_rel_rust,
                "reference": self.max_rel_ref,
            },
        })
    }
}

fn vec_f64(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect()
}

fn matrix_f64(value: &Value) -> Vec<Vec<f64>> {
    value.as_array().unwrap().iter().map(vec_f64).collect()
}

fn matrix_i8(value: &Value) -> Vec<Vec<i8>> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            row.as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap() as i8)
                .collect()
        })
        .collect()
}

fn measure_single_run(spec: CaseSpec, run: &HysteresisRun) -> Value {
    let fixture = load_fixture(spec);
    let depths = vec_f64(&fixture["node_depths"]);
    let ref_head = matrix_f64(&fixture["head"]);
    let ref_moisture = matrix_f64(&fixture["moisture"]);
    let ref_k = matrix_f64(&fixture["k"]);
    let ref_c = matrix_f64(&fixture["c"]);
    let ref_flux = matrix_f64(&fixture["flux"]);
    let ref_kappa = matrix_i8(&fixture["kappa"]);

    assert_eq!(run.node_blocks.len(), ref_head.len());

    let mut head_acc = ErrorAccumulator::default();
    let mut moist_acc = ErrorAccumulator::default();
    let mut k_acc = ErrorAccumulator::default();
    let mut c_acc = ErrorAccumulator::default();
    let mut flux_acc = ErrorAccumulator::default();
    let mut kappa_total = 0usize;
    let mut kappa_mismatch = 0usize;
    let mut first_kappa_mismatch: Option<Value> = None;

    for (ti, block) in run.node_blocks.iter().enumerate() {
        for ni in 0..depths.len() {
            let d = depths[ni];
            head_acc.push(block.time, d, block.head[ni], ref_head[ti][ni]);
            moist_acc.push(block.time, d, block.moisture[ni], ref_moisture[ti][ni]);
            k_acc.push(block.time, d, block.k[ni], ref_k[ti][ni]);
            c_acc.push(block.time, d, block.c[ni], ref_c[ti][ni]);
            flux_acc.push(block.time, d, block.flux[ni], ref_flux[ti][ni]);
            kappa_total += 1;
            if block.kappa[ni] != ref_kappa[ti][ni] {
                kappa_mismatch += 1;
                if first_kappa_mismatch.is_none() {
                    first_kappa_mismatch = Some(json!({
                        "time": block.time,
                        "depth": d,
                        "rust": block.kappa[ni],
                        "reference": ref_kappa[ti][ni],
                    }));
                }
            }
        }
    }

    // BALANCE.OUT comparison at print times.
    let bal_rows = fixture["balance_rows"].as_array().unwrap();
    let mut w_vol_acc = ErrorAccumulator::default();
    let mut bal_top_acc = ErrorAccumulator::default();
    let mut bal_bot_acc = ErrorAccumulator::default();
    for (ti, block) in run.node_blocks.iter().enumerate() {
        let brow = &bal_rows[ti];
        let btime = brow["time"].as_f64().unwrap();
        assert!((btime - block.time).abs() <= 1.0e-6);
        let mut x_asc: Vec<f64> = depths.iter().copied().rev().collect();
        let mut th_asc: Vec<f64> = block.moisture.iter().copied().rev().collect();
        let _ = (&mut x_asc, &mut th_asc);
        let x_rev: Vec<f64> = depths.iter().copied().rev().collect();
        let th_rev: Vec<f64> = block.moisture.iter().copied().rev().collect();
        let vol = integrate_moisture_volume(&x_rev, &th_rev);
        w_vol_acc.push(btime, 0.0, vol, brow["w_volume"].as_f64().unwrap());
        bal_top_acc.push(
            btime,
            0.0,
            block.flux[0],
            brow["top_flux"].as_f64().unwrap(),
        );
        bal_bot_acc.push(
            btime,
            *depths.last().unwrap(),
            *block.flux.last().unwrap(),
            brow["bot_flux"].as_f64().unwrap(),
        );
    }

    // T_LEVEL.OUT comparison (available directly per step in replay mode, and at print times in both).
    let t_level_rows = fixture["t_level_rows"].as_array().unwrap();
    let run_inf_rows = fixture["run_inf_rows"].as_array().unwrap();
    let mut tlevel_json = json!(null);
    if run.replay_mode {
        let mut h_top_acc = ErrorAccumulator::default();
        let mut v_top_acc = ErrorAccumulator::default();
        let mut v_bot_acc = ErrorAccumulator::default();
        let mut vol_acc = ErrorAccumulator::default();
        let mut kod_mismatches = 0usize;
        let mut max_time_err = 0.0_f64;
        for (si, step) in run.steps.iter().enumerate() {
            let tl = &t_level_rows[si];
            let ri = &run_inf_rows[si];
            let t_ref = ri["time"].as_f64().unwrap();
            max_time_err = max_time_err.max((step.time - t_ref).abs());
            h_top_acc.push(t_ref, 0.0, step.h_top, tl["h_top"].as_f64().unwrap());
            v_top_acc.push(t_ref, 0.0, step.v_top, tl["v_top"].as_f64().unwrap());
            v_bot_acc.push(
                t_ref,
                *depths.last().unwrap(),
                step.v_bot,
                tl["v_bot"].as_f64().unwrap(),
            );
            vol_acc.push(t_ref, 0.0, step.volume, tl["volume"].as_f64().unwrap());
            if step.kod_top != ri["kod_t"].as_i64().unwrap() as i32 {
                kod_mismatches += 1;
            }
        }
        tlevel_json = json!({
            "steps": run.steps.len(),
            "max_replay_time_err": max_time_err,
            "kod_top_mismatches": kod_mismatches,
            "h_top": h_top_acc.to_json(),
            "v_top": v_top_acc.to_json(),
            "v_bot": v_bot_acc.to_json(),
            "volume": vol_acc.to_json(),
        });
    }

    let max_norm_res = run
        .steps
        .iter()
        .map(|s| s.normalized_residual)
        .fold(0.0_f64, f64::max);
    let total_retries: usize = run.steps.iter().map(|s| s.retries).sum();
    let total_iters: usize = run.steps.iter().map(|s| s.iterations).sum();

    json!({
        "case_id": spec.id,
        "i_hyst": spec.i_hyst,
        "i_kappa": spec.i_kappa,
        "replay_mode": run.replay_mode,
        "wall_seconds": run.wall_seconds,
        "steps": run.steps.len(),
        "total_iterations": total_iters,
        "total_retries": total_retries,
        "max_normalized_balance_residual": max_norm_res,
        "nod_inf": {
            "head": head_acc.to_json(),
            "moisture": moist_acc.to_json(),
            "k": k_acc.to_json(),
            "c": c_acc.to_json(),
            "flux": flux_acc.to_json(),
            "kappa": {
                "total": kappa_total,
                "mismatches": kappa_mismatch,
                "first_mismatch": first_kappa_mismatch,
            },
        },
        "balance": {
            "w_volume": w_vol_acc.to_json(),
            "top_flux": bal_top_acc.to_json(),
            "bot_flux": bal_bot_acc.to_json(),
        },
        "t_level": tlevel_json,
    })
}

#[test]
#[ignore = "measurement: writes .development/35.7.2/ (run with --ignored --nocapture)"]
fn measure_hysteresis_parity() {
    let out_dir = repo_root().join(".development/35.7.2");
    fs::create_dir_all(&out_dir).expect("create .development/35.7.2");

    let mut replay_reports = Vec::new();
    let mut adaptive_reports = Vec::new();
    let mut lines = Vec::new();
    lines.push("M7 Hysteresis Parity Measurement (Gate H-1 input)".to_string());
    lines.push(format!("executable_sha256: {EXECUTABLE_SHA256}"));
    lines.push(String::new());

    for (idx, &spec) in CASES.iter().enumerate() {
        let fmt_row = |label: &str, res: &Result<HysteresisRun, String>| match res {
            Ok(run) => {
                let v = measure_single_run(spec, run);
                let nod = &v["nod_inf"];
                let line = format!(
                    "{:<18} {:<8} steps={:>3} retries={:>2} wall={:.4}s | head_abs={:.4e} (rel={:.4e}) | theta_abs={:.4e} | k_abs={:.4e} (rel={:.4e}) | c_abs={:.4e} | flux_abs={:.4e} | kappa_bad={}/{} | norm_bal={:.2e}",
                    spec.id,
                    label,
                    v["steps"].as_u64().unwrap(),
                    v["total_retries"].as_u64().unwrap(),
                    v["wall_seconds"].as_f64().unwrap(),
                    nod["head"]["max_abs"].as_f64().unwrap(),
                    nod["head"]["max_rel"].as_f64().unwrap(),
                    nod["moisture"]["max_abs"].as_f64().unwrap(),
                    nod["k"]["max_abs"].as_f64().unwrap(),
                    nod["k"]["max_rel"].as_f64().unwrap(),
                    nod["c"]["max_abs"].as_f64().unwrap(),
                    nod["flux"]["max_abs"].as_f64().unwrap(),
                    nod["kappa"]["mismatches"].as_u64().unwrap(),
                    nod["kappa"]["total"].as_u64().unwrap(),
                    v["max_normalized_balance_residual"].as_f64().unwrap(),
                );
                (v, line)
            }
            Err(err) => {
                let v = json!({
                    "case_id": spec.id,
                    "i_hyst": spec.i_hyst,
                    "i_kappa": spec.i_kappa,
                    "replay_mode": label == "replay",
                    "error": err,
                });
                let line = format!("{:<18} {:<8} ERROR: {err}", spec.id, label);
                (v, line)
            }
        };

        let (replay, r_line) = fmt_row("replay", run_replay_cached(idx));
        let (adaptive, a_line) = fmt_row("adaptive", run_adaptive_cached(idx));
        println!("{r_line}");
        println!("{a_line}");
        lines.push(r_line);
        lines.push(a_line);

        replay_reports.push(replay);
        adaptive_reports.push(adaptive);
    }

    let mut picard_flux_diagnostics = Vec::new();
    for (idx, &spec) in CASES[..3].iter().enumerate() {
        if let Ok(diag_run) = run_picard_atm_cached(idx) {
            let v = measure_single_run(spec, diag_run);
            let nod = &v["nod_inf"];
            let d_line = format!(
                "{:<18} {:<8} steps={:>3} retries={:>2} wall={:.4}s | head_abs={:.4e} (rel={:.4e}) | theta_abs={:.4e} | k_abs={:.4e} (rel={:.4e}) | c_abs={:.4e} | flux_abs={:.4e} | kappa_bad={}/{} | norm_bal={:.2e}",
                spec.id,
                "picard-atm",
                v["steps"].as_u64().unwrap(),
                v["total_retries"].as_u64().unwrap(),
                v["wall_seconds"].as_f64().unwrap(),
                nod["head"]["max_abs"].as_f64().unwrap(),
                nod["head"]["max_rel"].as_f64().unwrap(),
                nod["moisture"]["max_abs"].as_f64().unwrap(),
                nod["k"]["max_abs"].as_f64().unwrap(),
                nod["k"]["max_rel"].as_f64().unwrap(),
                nod["c"]["max_abs"].as_f64().unwrap(),
                nod["flux"]["max_abs"].as_f64().unwrap(),
                nod["kappa"]["mismatches"].as_u64().unwrap(),
                nod["kappa"]["total"].as_u64().unwrap(),
                v["max_normalized_balance_residual"].as_f64().unwrap(),
            );
            println!("{d_line}");
            lines.push(d_line);
            picard_flux_diagnostics.push(v);
        }
    }

    let payload = json!({
        "executable_sha256": EXECUTABLE_SHA256,
        "replay": replay_reports,
        "adaptive": adaptive_reports,
        "picard_flux_diagnostic": picard_flux_diagnostics,
    });
    fs::write(
        out_dir.join("measurement.json"),
        serde_json::to_string_pretty(&payload).unwrap() + "\n",
    )
    .expect("write measurement.json");
    fs::write(out_dir.join("measurement.txt"), lines.join("\n") + "\n")
        .expect("write measurement.txt");
}

// ----------------------------------------------------------------------------------------------
// Asserting parity tests (bounds read from criteria.json, never hard-coded here)
// ----------------------------------------------------------------------------------------------

fn load_criteria() -> &'static Value {
    static CRITERIA: OnceLock<Value> = OnceLock::new();
    CRITERIA.get_or_init(|| {
        let path = ref_dir().join("criteria.json");
        assert_eq!(
            sha256_hex(&path),
            CRITERIA_SHA256,
            "reference/hysteresis_fortran/criteria.json SHA-256 differs from pinned value"
        );
        let value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(value["schema_version"], "hysteresis-criteria-v1");
        assert_eq!(value["executable_sha256"], EXECUTABLE_SHA256);
        assert_eq!(value["contract_sha256"], CONTRACT_SHA256);
        value
    })
}

fn criteria_abs(rule: &Value, label: &str) -> f64 {
    assert_eq!(rule["rule"], "abs", "{label}.rule");
    let abs = rule["absolute"].as_f64().expect("criteria absolute");
    assert!(abs.is_finite() && abs >= 0.0, "{label}.absolute");
    abs
}

fn criteria_abs_or_rel(rule: &Value, expected_rule: &str, label: &str) -> (f64, f64) {
    assert_eq!(rule["rule"], expected_rule, "{label}.rule");
    let abs = rule["absolute"].as_f64().expect("criteria absolute");
    let rel = rule["relative"].as_f64().expect("criteria relative");
    assert!(abs.is_finite() && abs >= 0.0, "{label}.absolute");
    assert!(rel.is_finite() && rel >= 0.0, "{label}.relative");
    (abs, rel)
}

fn criteria_max_le(rule: &Value, label: &str) -> f64 {
    assert_eq!(rule["rule"], "max_le", "{label}.rule");
    let max_val = rule["maximum"].as_f64().expect("criteria maximum");
    assert!(max_val.is_finite() && max_val >= 0.0, "{label}.maximum");
    max_val
}

fn criteria_cases_vec<'a>(rule: &'a Value, label: &str) -> Vec<&'a str> {
    rule["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("{label}.cases"))
        .iter()
        .map(|v| v.as_str().unwrap_or_else(|| panic!("{label}.cases item")))
        .collect()
}

fn assert_nod_inf_cases(
    mode_name: &str,
    case_indices: &[usize],
    runner: fn(usize) -> &'static Result<HysteresisRun, String>,
) {
    let crit = load_criteria();
    let rules = &crit["modes"][mode_name]["nod_inf"];
    assert!(rules.is_object(), "missing modes.{mode_name}.nod_inf");

    let (head_abs, head_rel) = criteria_abs_or_rel(
        &rules["head"],
        "max_abs_or_rel_ref",
        &format!("{mode_name}.nod_inf.head"),
    );
    let moist_bound = criteria_abs(&rules["moisture"], &format!("{mode_name}.nod_inf.moisture"));
    let k_bound = criteria_abs(&rules["k"], &format!("{mode_name}.nod_inf.k"));
    let c_bound = criteria_abs(&rules["c"], &format!("{mode_name}.nod_inf.c"));
    let flux_bound = criteria_abs(&rules["flux"], &format!("{mode_name}.nod_inf.flux"));

    let kappa_rule = &rules["kappa_mismatches"];
    assert_eq!(
        kappa_rule["rule"], "max_count",
        "{mode_name}.nod_inf.kappa_mismatches.rule"
    );
    let kp_kappa_max = kappa_rule["kool_parker_max"]
        .as_u64()
        .expect("kool_parker_max") as usize;
    let len_kappa_max = kappa_rule["lenhard_max"].as_u64().expect("lenhard_max") as usize;

    for &idx in case_indices {
        let spec = CASES[idx];
        let fixture = load_fixture(spec);
        let run = runner(idx).as_ref().unwrap();
        let depths = vec_f64(&fixture["node_depths"]);
        let ref_head = matrix_f64(&fixture["head"]);
        let ref_moisture = matrix_f64(&fixture["moisture"]);
        let ref_k = matrix_f64(&fixture["k"]);
        let ref_c = matrix_f64(&fixture["c"]);
        let ref_flux = matrix_f64(&fixture["flux"]);
        let ref_kappa = matrix_i8(&fixture["kappa"]);

        assert_eq!(run.node_blocks.len(), ref_head.len(), "{}", spec.id);
        let mut kappa_mismatches = 0usize;
        for (ti, block) in run.node_blocks.iter().enumerate() {
            for ni in 0..depths.len() {
                let d = depths[ni];
                let h_r = block.head[ni];
                let h_f = ref_head[ti][ni];
                let h_b = head_abs.max(head_rel * h_f.abs());
                assert!(
                    h_r.is_finite() && (h_r - h_f).abs() <= h_b,
                    "{} [{mode_name}] head t={} z={d}: rust={h_r} ref={h_f} diff={} > {h_b}",
                    spec.id,
                    block.time,
                    (h_r - h_f).abs()
                );

                for (fname, r_val, f_val, bound) in [
                    (
                        "moisture",
                        block.moisture[ni],
                        ref_moisture[ti][ni],
                        moist_bound,
                    ),
                    ("k", block.k[ni], ref_k[ti][ni], k_bound),
                    ("c", block.c[ni], ref_c[ti][ni], c_bound),
                    ("flux", block.flux[ni], ref_flux[ti][ni], flux_bound),
                ] {
                    let diff = (r_val - f_val).abs();
                    assert!(
                        r_val.is_finite() && diff <= bound,
                        "{} [{mode_name}] {fname} t={} z={d}: rust={r_val} ref={f_val} diff={diff} > {bound}",
                        spec.id,
                        block.time
                    );
                }

                if block.kappa[ni] != ref_kappa[ti][ni] {
                    kappa_mismatches += 1;
                }
            }
        }
        let max_kappa = if spec.i_hyst == 3 {
            len_kappa_max
        } else {
            kp_kappa_max
        };
        assert!(
            kappa_mismatches <= max_kappa,
            "{} [{mode_name}] kappa mismatches={kappa_mismatches} > {max_kappa}",
            spec.id
        );
    }
}

fn assert_balance_cases(
    mode_name: &str,
    case_indices: &[usize],
    runner: fn(usize) -> &'static Result<HysteresisRun, String>,
    single_w_vol_rule: bool,
) {
    let crit = load_criteria();
    let rules = &crit["modes"][mode_name]["balance"];
    assert!(rules.is_object(), "missing modes.{mode_name}.balance");

    let top_bound = criteria_abs(&rules["top_flux"], &format!("{mode_name}.balance.top_flux"));
    let bot_bound = criteria_abs(&rules["bot_flux"], &format!("{mode_name}.balance.bot_flux"));

    let (w_vol_single, w_vol_flux, flux_cases, w_vol_atm, atm_cases) = if single_w_vol_rule {
        (
            Some(criteria_abs(
                &rules["w_volume"],
                &format!("{mode_name}.balance.w_volume"),
            )),
            0.0,
            Vec::new(),
            0.0,
            Vec::new(),
        )
    } else {
        (
            None,
            criteria_abs(
                &rules["w_volume_flux"],
                &format!("{mode_name}.balance.w_volume_flux"),
            ),
            criteria_cases_vec(
                &rules["w_volume_flux"],
                &format!("{mode_name}.balance.w_volume_flux"),
            ),
            criteria_abs(
                &rules["w_volume_atm"],
                &format!("{mode_name}.balance.w_volume_atm"),
            ),
            criteria_cases_vec(
                &rules["w_volume_atm"],
                &format!("{mode_name}.balance.w_volume_atm"),
            ),
        )
    };

    for &idx in case_indices {
        let spec = CASES[idx];
        let fixture = load_fixture(spec);
        let run = runner(idx).as_ref().unwrap();
        let depths = vec_f64(&fixture["node_depths"]);
        let x_rev: Vec<f64> = depths.iter().copied().rev().collect();
        let bal_rows = fixture["balance_rows"].as_array().unwrap();
        assert_eq!(run.node_blocks.len(), bal_rows.len(), "{}", spec.id);

        let w_vol_bound = if let Some(b) = w_vol_single {
            b
        } else if flux_cases.contains(&spec.id) {
            w_vol_flux
        } else if atm_cases.contains(&spec.id) {
            w_vol_atm
        } else {
            panic!(
                "{} missing from {mode_name}.balance w_volume case lists",
                spec.id
            );
        };

        for (ti, block) in run.node_blocks.iter().enumerate() {
            let brow = &bal_rows[ti];
            let btime = brow["time"].as_f64().unwrap();
            assert!((btime - block.time).abs() <= 1.0e-6);
            let th_rev: Vec<f64> = block.moisture.iter().copied().rev().collect();
            let w_vol = integrate_moisture_volume(&x_rev, &th_rev);

            for (fname, r_val, f_val, bound) in [
                (
                    "w_volume",
                    w_vol,
                    brow["w_volume"].as_f64().unwrap(),
                    w_vol_bound,
                ),
                (
                    "top_flux",
                    block.flux[0],
                    brow["top_flux"].as_f64().unwrap(),
                    top_bound,
                ),
                (
                    "bot_flux",
                    *block.flux.last().unwrap(),
                    brow["bot_flux"].as_f64().unwrap(),
                    bot_bound,
                ),
            ] {
                let diff = (r_val - f_val).abs();
                assert!(
                    r_val.is_finite() && diff <= bound,
                    "{} [{mode_name}] balance.{fname} t={btime}: rust={r_val} ref={f_val} diff={diff} > {bound}",
                    spec.id
                );
            }
        }
    }
}

fn assert_t_level_cases(
    mode_name: &str,
    case_indices: &[usize],
    runner: fn(usize) -> &'static Result<HysteresisRun, String>,
    single_vol_rule: bool,
) {
    let crit = load_criteria();
    let rules = &crit["modes"][mode_name]["t_level"];
    assert!(rules.is_object(), "missing modes.{mode_name}.t_level");

    let (h_top_abs, h_top_rel) = criteria_abs_or_rel(
        &rules["h_top"],
        "max_abs_or_rel_ref",
        &format!("{mode_name}.t_level.h_top"),
    );
    let v_top_bound = criteria_abs(&rules["v_top"], &format!("{mode_name}.t_level.v_top"));
    let v_bot_bound = criteria_abs(&rules["v_bot"], &format!("{mode_name}.t_level.v_bot"));

    let (vol_single, vol_flux, flux_cases, vol_atm, atm_cases) = if single_vol_rule {
        (
            Some(criteria_abs(
                &rules["volume"],
                &format!("{mode_name}.t_level.volume"),
            )),
            0.0,
            Vec::new(),
            0.0,
            Vec::new(),
        )
    } else {
        (
            None,
            criteria_abs(
                &rules["volume_flux"],
                &format!("{mode_name}.t_level.volume_flux"),
            ),
            criteria_cases_vec(
                &rules["volume_flux"],
                &format!("{mode_name}.t_level.volume_flux"),
            ),
            criteria_abs(
                &rules["volume_atm"],
                &format!("{mode_name}.t_level.volume_atm"),
            ),
            criteria_cases_vec(
                &rules["volume_atm"],
                &format!("{mode_name}.t_level.volume_atm"),
            ),
        )
    };

    for &idx in case_indices {
        let spec = CASES[idx];
        let fixture = load_fixture(spec);
        let run = runner(idx).as_ref().unwrap();
        let tl_rows = fixture["t_level_rows"].as_array().unwrap();
        let ri_rows = fixture["run_inf_rows"].as_array().unwrap();
        assert_eq!(run.steps.len(), tl_rows.len(), "{}", spec.id);

        let vol_bound = if let Some(b) = vol_single {
            b
        } else if flux_cases.contains(&spec.id) {
            vol_flux
        } else if atm_cases.contains(&spec.id) {
            vol_atm
        } else {
            panic!(
                "{} missing from {mode_name}.t_level volume case lists",
                spec.id
            );
        };

        for (si, step) in run.steps.iter().enumerate() {
            let tl = &tl_rows[si];
            let t_ref = ri_rows[si]["time"].as_f64().unwrap();

            let h_f = tl["h_top"].as_f64().unwrap();
            let h_b = h_top_abs.max(h_top_rel * h_f.abs());
            assert!(
                step.h_top.is_finite() && (step.h_top - h_f).abs() <= h_b,
                "{} [{mode_name}] t_level.h_top step {} (t={t_ref}): rust={} ref={h_f} diff={} > {h_b}",
                spec.id,
                si + 1,
                step.h_top,
                (step.h_top - h_f).abs()
            );

            for (fname, r_val, f_val, bound) in [
                (
                    "v_top",
                    step.v_top,
                    tl["v_top"].as_f64().unwrap(),
                    v_top_bound,
                ),
                (
                    "v_bot",
                    step.v_bot,
                    tl["v_bot"].as_f64().unwrap(),
                    v_bot_bound,
                ),
                (
                    "volume",
                    step.volume,
                    tl["volume"].as_f64().unwrap(),
                    vol_bound,
                ),
            ] {
                let diff = (r_val - f_val).abs();
                assert!(
                    r_val.is_finite() && diff <= bound,
                    "{} [{mode_name}] t_level.{fname} step {} (t={t_ref}): rust={r_val} ref={f_val} diff={diff} > {bound}",
                    spec.id,
                    si + 1
                );
            }
        }
    }
}

fn assert_norm_bal_all_cases(
    mode_name: &str,
    runner: fn(usize) -> &'static Result<HysteresisRun, String>,
) {
    let crit = load_criteria();
    let rules = &crit["modes"][mode_name]["norm_bal"];
    assert!(rules.is_object(), "missing modes.{mode_name}.norm_bal");

    let buckets: Vec<(Vec<&str>, f64)> = ["flux", "i3_air", "i3_noair", "i1_i2_atm"]
        .into_iter()
        .map(|key| {
            let entry = &rules[key];
            (
                criteria_cases_vec(entry, &format!("{mode_name}.norm_bal.{key}")),
                criteria_max_le(entry, &format!("{mode_name}.norm_bal.{key}")),
            )
        })
        .collect();

    for (idx, &spec) in CASES.iter().enumerate() {
        let run = runner(idx).as_ref().unwrap();
        let bound = buckets
            .iter()
            .find(|(cases, _)| cases.contains(&spec.id))
            .map(|(_, b)| *b)
            .unwrap_or_else(|| panic!("{} missing from {mode_name}.norm_bal buckets", spec.id));
        let max_res = run
            .steps
            .iter()
            .map(|s| s.normalized_residual)
            .fold(0.0_f64, f64::max);
        assert!(
            max_res.is_finite() && max_res <= bound,
            "{} [{mode_name}] max normalized_residual={max_res} > {bound}",
            spec.id
        );
    }
}

#[test]
fn criteria_pin_and_metadata_match_contract() {
    let crit = load_criteria();
    let cases = crit["cases"].as_array().expect("criteria cases array");
    assert_eq!(cases.len(), CASES.len());
    for (expected, actual) in CASES.iter().zip(cases) {
        assert_eq!(actual.as_str(), Some(expected.id));
    }
    let picard_cases = crit["picard_atm_cases"]
        .as_array()
        .expect("picard_atm_cases array");
    assert_eq!(picard_cases.len(), 3);
    for (expected, actual) in CASES[..3].iter().zip(picard_cases) {
        assert_eq!(actual.as_str(), Some(expected.id));
    }
    let contract_path = repo_root().join(crit["contract_path"].as_str().expect("contract_path"));
    assert_eq!(sha256_hex(&contract_path), CONTRACT_SHA256);
}

#[test]
fn replay_nod_inf_parity_passes_criteria() {
    let all: Vec<usize> = (0..CASES.len()).collect();
    assert_nod_inf_cases("replay", &all, run_replay_cached);
}

#[test]
fn adaptive_nod_inf_parity_passes_criteria() {
    let all: Vec<usize> = (0..CASES.len()).collect();
    assert_nod_inf_cases("adaptive", &all, run_adaptive_cached);
}

#[test]
fn replay_and_adaptive_balance_parity_passes_criteria() {
    let all: Vec<usize> = (0..CASES.len()).collect();
    assert_balance_cases("replay", &all, run_replay_cached, false);
    assert_balance_cases("adaptive", &all, run_adaptive_cached, false);
}

#[test]
fn replay_t_level_parity_passes_criteria() {
    let all: Vec<usize> = (0..CASES.len()).collect();
    assert_t_level_cases("replay", &all, run_replay_cached, false);
}

#[test]
fn replay_and_adaptive_norm_bal_passes_criteria() {
    assert_norm_bal_all_cases("replay", run_replay_cached);
    assert_norm_bal_all_cases("adaptive", run_adaptive_cached);
}

#[test]
fn picard_atm_diagnostic_parity_passes_criteria() {
    let crit = load_criteria();
    let norm_bound = criteria_max_le(
        &crit["modes"]["picard_atm"]["norm_bal"],
        "picard_atm.norm_bal",
    );
    let indices = [0usize, 1, 2];
    assert_nod_inf_cases("picard_atm", &indices, run_picard_atm_cached);
    assert_balance_cases("picard_atm", &indices, run_picard_atm_cached, true);
    assert_t_level_cases("picard_atm", &indices, run_picard_atm_cached, true);
    for idx in indices {
        let run = run_picard_atm_cached(idx).as_ref().unwrap();
        let max_res = run
            .steps
            .iter()
            .map(|s| s.normalized_residual)
            .fold(0.0_f64, f64::max);
        assert!(
            max_res.is_finite() && max_res <= norm_bound,
            "{} [picard_atm] max normalized_residual={max_res} > {norm_bound}",
            CASES[idx].id
        );
    }
}

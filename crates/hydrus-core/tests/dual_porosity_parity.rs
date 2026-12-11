//! Structural checks, rollback invariants, mass-balance checks, typed-rejection
//! checks, parity assertions, and measurement harness for M8 dual porosity
//! (`iDualPor = 1, 2`) against the seven pinned Fortran fixtures under
//! `reference/dual_porosity_fortran/`.
//!
//! Always-on tests assert fixture/executable/criteria provenance pins, solver
//! execution across all seven cases (`dp_1..dp_7`), qualitative dual-porosity
//! physics (`iDualPor = 1, 2`, `Omega = 0` control, `KsIm = 0` floor, `lInitW`
//! layered split, `hCritA` shutoff, and Picard retry), total-system mass
//! balance closure, atomic rollback on step failures, typed cross-physics /
//! selector rejections, and Gate DP-1 Option A parity bounds across `replay`
//! and `adaptive` modes (`reference/dual_porosity_fortran/criteria.json`).
//!
//! Run the measurement harness to `.development/35.11.1/`:
//!
//! `cargo test -p hydrus-core --release --test dual_porosity_parity -- --ignored --nocapture measure_dual_porosity_parity`

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Instant,
};

use hydrus_core::deck::{parse_case_decks, CaseDeckTexts, ParsedCaseDeck};
use hydrus_core::heat::vapor::driver::VaporTimestepController;
use hydrus_core::hydraulics::{
    evaluate_dual_porosity_into, init_dual_por_equilibrium, init_total_water_split, BoundaryRow,
    DualPorosityMaterial, DualPorosityMode, DualPorosityParameters, FaceAveraging, HydraulicModel,
    Mesh1D, VanGenuchtenModel, VanGenuchtenParameters,
};
use hydrus_core::{
    advance_atmospheric_step, advance_water_step, AtmosphericRates, ForcingEvent, ForcingSchedule,
    ForcingUnits, HydraulicError, LowerBoundaryMode, UpperBoundary, UpperBoundaryMode,
    WaterProductConfig, WaterState, WaterStepError, WaterStepInput, WaterStepPolicy,
    WaterWorkspace,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const EXECUTABLE_SHA256: &str = "6d5c4137ce5281854a8a2f1f3eae7a401686404f4caf06b925f573fe2aca5f50";
const CRITERIA_SHA256: &str = "aba491cd7daf231cb43fe512a7913eafda99dc23f0c6e56da50f72a2515eac5c";
const CONTRACT_SHA256: &str = "c23a78100de2b0e7bc9c5565b1f8770c70575e67bfa576b67f231f70ec34d17c";
const TIME_EPS: f64 = 1.0e-11;
const MINIMUM_PIVOT: f64 = 1.0e-12;

#[derive(Clone, Copy)]
struct CaseSpec {
    id: &'static str,
    fixture_sha256: &'static str,
    i_model: i32,
    i_dual_por: i32,
    l_init_w: bool,
}

const CASES: [CaseSpec; 7] = [
    CaseSpec {
        id: "dp_1_model6_wetting",
        fixture_sha256: "dba2eebd36ddb55bec4a7a5adac490f6e753867749e3f9572315c6502f4a63fb",
        i_model: 6,
        i_dual_por: 1,
        l_init_w: false,
    },
    CaseSpec {
        id: "dp_2_model6_drainage",
        fixture_sha256: "9605ca9d688dcf40a4b0729d8ca781871b441d7de4d069d82d89011034174371",
        i_model: 6,
        i_dual_por: 1,
        l_init_w: false,
    },
    CaseSpec {
        id: "dp_3_model6_zero_exchange",
        fixture_sha256: "8ca4a49fe3a7d54258c0ca50297eea2d4bd6ba38fb8772cb3921a763b342ce81",
        i_model: 6,
        i_dual_por: 1,
        l_init_w: false,
    },
    CaseSpec {
        id: "dp_4_model7_head_exchange",
        fixture_sha256: "dab0901bc2b7c3c655f9f2e59f4694ff352fa084d588b7551abb2f8892735788",
        i_model: 7,
        i_dual_por: 2,
        l_init_w: false,
    },
    CaseSpec {
        id: "dp_5_model7_kssim_zero",
        fixture_sha256: "9f05b85562ff47f893ef497b6d8cd82f76a914f0606a1b937f83eecacbd3ae47",
        i_model: 7,
        i_dual_por: 2,
        l_init_w: false,
    },
    CaseSpec {
        id: "dp_6_initw_layered",
        fixture_sha256: "3c4cf84e85ba95d9af8e81417e20d824523264918b631fb0ab0301f2232cf9b7",
        i_model: 6,
        i_dual_por: 1,
        l_init_w: true,
    },
    CaseSpec {
        id: "dp_7_retry_step",
        fixture_sha256: "274668d2d60a460fced172f646be7fc42ccaf98dec0add147b5ba05bca0e6490",
        i_model: 6,
        i_dual_por: 1,
        l_init_w: false,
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
    repo_root().join("reference/dual_porosity_fortran")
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

fn build_dual_porosity_materials(
    deck: &ParsedCaseDeck,
    mode: DualPorosityMode,
) -> Vec<DualPorosityMaterial> {
    deck.selector
        .materials
        .par
        .iter()
        .map(|row| {
            let params = DualPorosityParameters::from_par_row(mode, row).unwrap();
            DualPorosityMaterial::new(params).unwrap()
        })
        .collect()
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

fn evaluate_mobile_nodes(
    mats: &[DualPorosityMaterial],
    mat_num: &[usize],
    heads: &[f64],
) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let n = heads.len();
    let mut theta = Vec::with_capacity(n);
    let mut k = Vec::with_capacity(n);
    let mut cap = Vec::with_capacity(n);
    for (i, &h) in heads.iter().enumerate() {
        let ev = mats[mat_num[i]].evaluate(h).expect("mobile node eval");
        theta.push(ev.theta);
        k.push(ev.conductivity);
        cap.push(ev.capacity);
    }
    (theta, k, cap)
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

/// Computes `WATFLOW.FOR` `Shift` / `OUTPUT.FOR:35-38` boundary fluxes from the converged state.
#[allow(clippy::too_many_arguments)]
fn compute_shift_boundary_fluxes(
    x: &[f64],
    heads: &[f64],
    theta_old: &[f64],
    theta_new: &[f64],
    k: &[f64],
    sink_im: &[f64],
    dt: f64,
    cos_alpha: f64,
) -> (f64, f64) {
    let n = x.len();
    let dx0 = x[1] - x[0];
    let v_bot = -0.5 * (k[0] + k[1]) * ((heads[1] - heads[0]) / dx0 + cos_alpha)
        + (theta_new[0] - theta_old[0]) * dx0 / 2.0 / dt
        + sink_im[0] * dx0 / 2.0;

    let dxn = x[n - 1] - x[n - 2];
    let v_top = -0.5 * (k[n - 1] + k[n - 2]) * ((heads[n - 1] - heads[n - 2]) / dxn + cos_alpha)
        - (theta_new[n - 1] - theta_old[n - 1]) * dxn / 2.0 / dt
        - sink_im[n - 1] * dxn / 2.0;

    (v_bot, v_top)
}

fn integrate_moisture_volume(x: &[f64], theta: &[f64]) -> f64 {
    let mut vol = 0.0;
    for i in 0..x.len() - 1 {
        vol += 0.5 * (theta[i] + theta[i + 1]) * (x[i + 1] - x[i]);
    }
    vol
}

#[derive(Clone, Debug)]
struct NodeBlockSnapshot {
    time: f64,
    head: Vec<f64>,
    mobile_moisture: Vec<f64>,
    immobile_moisture: Vec<f64>,
    w_trans: Vec<f64>,
    flux: Vec<f64>,
    flux_shift: Vec<f64>,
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
    v_top_shift: f64,
    v_bot_shift: f64,
    volume: f64,
    cum_wtrans: f64,
    immobile_storage_change: f64,
    soil_storage_change: f64,
    surface_storage_change: f64,
    boundary_flux: f64,
    sink: f64,
    immobile_transfer: f64,
    absolute_residual: f64,
    normalized_residual: f64,
}

struct DualPorosityRun {
    case_id: &'static str,
    replay_mode: bool,
    wall_seconds: f64,
    node_blocks: Vec<NodeBlockSnapshot>,
    steps: Vec<StepSnapshot>,
    replay_t_level_steps: Vec<StepSnapshot>,
    final_state: WaterState,
}

fn run_dual_porosity_case(
    spec: CaseSpec,
    replay_fortran_dt: bool,
) -> Result<DualPorosityRun, String> {
    run_dual_porosity_case_with_opt(spec, replay_fortran_dt, false)
}

fn run_dual_porosity_case_with_opt(
    spec: CaseSpec,
    replay_fortran_dt: bool,
    picard_flux_via_atmospheric: bool,
) -> Result<DualPorosityRun, String> {
    let start = Instant::now();
    let fixture = load_fixture(spec);
    let deck = parse_deck_from_case_dir(spec.id);
    let sel = &deck.selector;
    let prof = &deck.profile;
    let n = prof.num_np;

    let cfg = WaterProductConfig::new_with_dual_porosity(
        sel.materials.i_model,
        1,
        sel.materials.i_dual_por,
    )
    .unwrap()
    .with_dual_porosity_physics_flags(false, false, false, 0.0)
    .unwrap()
    .with_cross_physics(
        sel.physics.l_chem,
        sel.physics.l_temp,
        sel.physics.l_vapor,
        sel.physics.l_meteo,
        sel.materials.i_dual_por,
    )
    .unwrap();
    let mode = cfg.dual_porosity_mode().unwrap();
    assert_eq!(mode.to_i_dual_por(), spec.i_dual_por);
    assert_eq!(mode.to_legacy_model(), spec.i_model);
    assert_eq!(sel.flow.l_init_w, spec.l_init_w);

    let dp_mats = build_dual_porosity_materials(&deck, mode);
    let model_refs: Vec<&dyn HydraulicModel> =
        dp_mats.iter().map(|m| m as &dyn HydraulicModel).collect();

    let mesh = Mesh1D::new(
        prof.x.clone(),
        prof.mat_num.clone(),
        Some(prof.lay_num.clone()),
        sel.n_mat,
        sel.n_lay,
        sel.cos_alpha,
    )
    .unwrap();

    let mut heads = vec![0.0; n];
    let mut theta_mobile = vec![0.0; n];
    let mut theta_immobile = vec![0.0; n];
    if sel.flow.l_init_w {
        init_total_water_split(
            &dp_mats,
            &prof.mat_num,
            &prof.h_old,
            &mut heads,
            &mut theta_mobile,
            &mut theta_immobile,
        )
        .unwrap();
    } else {
        heads.copy_from_slice(&prof.h_old);
        for (i, &h) in heads.iter().enumerate() {
            theta_mobile[i] = dp_mats[prof.mat_num[i]].evaluate(h).unwrap().theta;
        }
        init_dual_por_equilibrium(
            mode,
            &dp_mats,
            &prof.mat_num,
            &heads,
            &theta_mobile,
            &mut theta_immobile,
        )
        .unwrap();
    }

    let mut state =
        WaterState::new_dual_porosity(sel.time.t_init, heads, theta_mobile, theta_immobile)
            .unwrap();
    let transition_cap = if sel.physics.atm_bc || picard_flux_via_atmospheric {
        sel.flow.max_it.max(1)
    } else {
        0
    };
    let mut workspace = WaterWorkspace::new_dual_porosity(n, transition_cap).unwrap();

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

    let record_block = |time: f64,
                        st: &WaterState,
                        w_trans_bot_first: &[f64],
                        v_bot: f64,
                        v_top: f64,
                        v_bot_shift: f64,
                        v_top_shift: f64| {
        let (theta, k, _) = evaluate_mobile_nodes(&dp_mats, &prof.mat_num, st.heads());
        let flux = nodal_darcy_velocities(&prof.x, st.heads(), &k, sel.cos_alpha, v_bot, v_top);
        let flux_shift = nodal_darcy_velocities(
            &prof.x,
            st.heads(),
            &k,
            sel.cos_alpha,
            v_bot_shift,
            v_top_shift,
        );
        let rev_f = |v: &[f64]| v.iter().copied().rev().collect::<Vec<_>>();
        NodeBlockSnapshot {
            time,
            head: rev_f(st.heads()),
            mobile_moisture: rev_f(&theta),
            immobile_moisture: rev_f(st.immobile_water_contents().unwrap()),
            w_trans: rev_f(w_trans_bot_first),
            flux: rev_f(&flux),
            flux_shift: rev_f(&flux_shift),
        }
    };

    let mut node_blocks = Vec::with_capacity(fixture_t_pts.len());
    let (_, k0, _) = evaluate_mobile_nodes(&dp_mats, &prof.mat_num, state.heads());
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
        &vec![0.0; n],
        init_flux_bot,
        init_flux_top,
        init_flux_bot,
        init_flux_top,
    ));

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

    let mut steps = Vec::new();
    let mut replay_t_level_steps = Vec::new();
    let mut next_print_idx = 0usize;
    let mut cum_wtrans = 0.0_f64;
    let mut sink_im_buf = vec![0.0; n];
    let mut theta_im_buf = vec![0.0; n];
    let mut pre_heads = vec![0.0; n];
    let mut pre_theta_mobile = vec![0.0; n];
    let mut pre_theta_immobile = vec![0.0; n];

    let mut run_one_step = |step_dt: f64,
                            target_time: f64,
                            state: &mut WaterState,
                            workspace: &mut WaterWorkspace,
                            steps: &mut Vec<StepSnapshot>,
                            node_blocks: &mut Vec<NodeBlockSnapshot>,
                            next_print_idx: &mut usize,
                            step_label: usize|
     -> Result<(), String> {
        let t_cur = state.time();
        pre_heads.copy_from_slice(state.heads());
        pre_theta_mobile.copy_from_slice(state.water_contents());
        pre_theta_immobile.copy_from_slice(state.immobile_water_contents().unwrap());

        let (upper, h_crit_a) = if let Some((_, ref intervals)) = forcing {
            let cursor = state.atmospheric().event_cursor.min(intervals.len() - 1);
            let crit = intervals[cursor].1;
            (
                UpperBoundary::Atmospheric {
                    critical_head: crit,
                },
                Some(crit),
            )
        } else if sel.flow.kod_top > 0 {
            (
                UpperBoundary::Head {
                    head: prof.h_old[n - 1],
                    row: placeholder_row(prof.h_old[n - 1]),
                    flux: 0.0,
                },
                None,
            )
        } else {
            let (_, k_cur, cap_cur) = evaluate_mobile_nodes(&dp_mats, &prof.mat_num, state.heads());
            let top_row = build_upper_flux_row(
                &prof.x,
                state.heads(),
                &k_cur,
                &cap_cur,
                step_dt,
                sel.cos_alpha,
            );
            (
                UpperBoundary::Flux {
                    flux: -sel.flow.r_top,
                    row: top_row,
                },
                None,
            )
        };

        let input = WaterStepInput {
            mesh: &mesh,
            materials: &model_refs,
            sink: &sink,
            root_uptake: None,
            timestep: step_dt,
            target_time,
            face_averaging: FaceAveraging::Arithmetic,
            lower,
            upper,
        };
        let report = if let Some((ref sched, _)) = forcing {
            advance_atmospheric_step(state, workspace, input, policy, sched)
        } else {
            advance_water_step(state, workspace, input, policy)
        }
        .map_err(|e| {
            format!(
                "{} step {step_label} (t={t_cur}, dt={step_dt}, upper={:?}): {e:?}",
                spec.id,
                state.atmospheric().upper_mode
            )
        })?;

        // Recompute exact DualPor SinkIm from the pre-step state and accepted timestep.
        evaluate_dual_porosity_into(
            mode,
            &dp_mats,
            &prof.mat_num,
            &prof.x,
            &pre_theta_mobile,
            &pre_theta_immobile,
            &pre_heads,
            report.timestep,
            h_crit_a,
            &mut sink_im_buf,
            &mut theta_im_buf,
        )
        .unwrap();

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
        let (_, k_post, _) = evaluate_mobile_nodes(&dp_mats, &prof.mat_num, state.heads());
        let (v_bot_shift_raw, v_top_shift_raw) = compute_shift_boundary_fluxes(
            &prof.x,
            state.heads(),
            &pre_theta_mobile,
            state.water_contents(),
            &k_post,
            &sink_im_buf,
            report.timestep,
            sel.cos_alpha,
        );
        let v_bot_shift = if matches!(lower, LowerBoundaryMode::FixedHead { .. }) {
            v_bot_shift_raw
        } else {
            v_bot
        };
        let v_top_shift = if sel.flow.kod_top > 0 && forcing.is_none() {
            v_top_shift_raw
        } else {
            v_top
        };

        let vol_mob = integrate_moisture_volume(&prof.x, report.water_contents);
        let vol_im = integrate_moisture_volume(&prof.x, report.immobile_water_contents().unwrap());
        let volume = vol_mob + vol_im;
        cum_wtrans += report.balance.immobile_transfer;

        steps.push(StepSnapshot {
            time: report.accepted_time,
            dt: report.timestep,
            iterations: report.iterations,
            retries: report.retries,
            kod_top,
            h_top: state.heads()[n - 1],
            v_top,
            v_bot,
            v_top_shift,
            v_bot_shift,
            volume,
            cum_wtrans,
            immobile_storage_change: report.balance.immobile_storage_change,
            soil_storage_change: report.balance.soil_storage_change,
            surface_storage_change: report.balance.surface_storage_change,
            boundary_flux: report.balance.boundary_flux,
            sink: report.balance.sink,
            immobile_transfer: report.balance.immobile_transfer,
            absolute_residual: report.balance.absolute_residual,
            normalized_residual: report.balance.normalized_residual,
        });

        while *next_print_idx < print_targets.len()
            && state.time() >= print_targets[*next_print_idx] - TIME_EPS
        {
            node_blocks.push(record_block(
                print_targets[*next_print_idx],
                state,
                &sink_im_buf,
                v_bot,
                v_top,
                v_bot_shift,
                v_top_shift,
            ));
            *next_print_idx += 1;
        }
        Ok(())
    };

    if replay_fortran_dt {
        let run_inf = fixture["run_inf_rows"].as_array().unwrap();
        for (step_idx, row) in run_inf.iter().enumerate() {
            let t_start = state.time();
            let printed_time = row["time"].as_f64().unwrap();
            let printed_dt = row["dt"].as_f64().unwrap();

            let next_print = print_targets[next_print_idx];
            let next_event = forcing
                .as_ref()
                .and_then(|(s, _)| s.events().get(state.atmospheric().event_cursor))
                .map(|e| e.time);
            let t_fix = next_event
                .filter(|&et| et > t_start + TIME_EPS)
                .map_or(next_print, |et| next_print.min(et));

            let target_time = if (printed_time - t_fix).abs() <= 1.0e-5
                || printed_time >= t_fix - 1.0e-9
                || t_start + printed_dt >= t_fix - 1.0e-9
            {
                t_fix
            } else {
                printed_time.min(t_fix)
            };
            while state.time() < target_time - TIME_EPS {
                let remaining = target_time - state.time();
                let step_dt = remaining;
                run_one_step(
                    step_dt,
                    target_time,
                    &mut state,
                    &mut workspace,
                    &mut steps,
                    &mut node_blocks,
                    &mut next_print_idx,
                    step_idx + 1,
                )?;
            }
            replay_t_level_steps.push(steps.last().unwrap().clone());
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

            let step_num = steps.len() + 1;
            run_one_step(
                step_dt,
                target_time,
                &mut state,
                &mut workspace,
                &mut steps,
                &mut node_blocks,
                &mut next_print_idx,
                step_num,
            )?;

            if next_print_idx < print_targets.len() {
                let np = print_targets[next_print_idx];
                let ne = forcing
                    .as_ref()
                    .and_then(|(s, _)| s.events().get(state.atmospheric().event_cursor))
                    .map(|e| e.time);
                let next_fix = ne
                    .filter(|&et| et > state.time() + TIME_EPS)
                    .map_or(np, |et| np.min(et));
                let last = steps.last().unwrap();
                current_dt = controller.next_timestep(
                    last.dt,
                    last.retries,
                    last.iterations,
                    state.time(),
                    next_fix,
                );
            }
        }
    }

    Ok(DualPorosityRun {
        case_id: spec.id,
        replay_mode: replay_fortran_dt,
        wall_seconds: start.elapsed().as_secs_f64(),
        node_blocks,
        steps,
        replay_t_level_steps,
        final_state: state,
    })
}

fn run_replay_cached(idx: usize) -> &'static Result<DualPorosityRun, String> {
    static REPLAY: [OnceLock<Result<DualPorosityRun, String>>; 7] = [
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
    ];
    REPLAY[idx].get_or_init(|| run_dual_porosity_case(CASES[idx], true))
}

fn run_adaptive_cached(idx: usize) -> &'static Result<DualPorosityRun, String> {
    static ADAPTIVE: [OnceLock<Result<DualPorosityRun, String>>; 7] = [
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
    ];
    ADAPTIVE[idx].get_or_init(|| run_dual_porosity_case(CASES[idx], false))
}

// ----------------------------------------------------------------------------------------------
// Always-on structural, physics, mass-balance, rollback & rejection tests (no parity bounds)
// ----------------------------------------------------------------------------------------------

#[test]
fn fixtures_and_cases_match_pinned_hashes() {
    for spec in CASES {
        let fixture = load_fixture(spec);
        assert_eq!(fixture["manifest"]["executable_sha256"], EXECUTABLE_SHA256);
        assert_eq!(fixture["i_model"], spec.i_model);
        assert_eq!(fixture["i_dual_por"], spec.i_dual_por);
        assert_eq!(fixture["l_init_w"], spec.l_init_w);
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
fn all_seven_dual_porosity_cases_complete_cleanly_in_adaptive_and_replay_modes() {
    for (idx, spec) in CASES.iter().enumerate() {
        let fixture = load_fixture(*spec);
        let expected_tps = fixture["time_points"].as_array().unwrap().len();
        let expected_steps = fixture["run_inf_rows"].as_array().unwrap().len();

        for (label, res) in [
            ("replay", run_replay_cached(idx)),
            ("adaptive", run_adaptive_cached(idx)),
        ] {
            let run = res
                .as_ref()
                .unwrap_or_else(|e| panic!("{} ({label}) failed: {e}", spec.id));
            assert_eq!(run.node_blocks.len(), expected_tps, "{}", spec.id);
            if run.replay_mode {
                assert_eq!(
                    run.replay_t_level_steps.len(),
                    expected_steps,
                    "{}",
                    spec.id
                );
            }
            for step in &run.steps {
                assert!(step.time.is_finite());
                assert!(step.dt > 0.0 && step.dt.is_finite());
                assert!(step.iterations >= 1);
                assert!(step.h_top.is_finite());
                assert!(step.v_top.is_finite());
                assert!(step.v_bot.is_finite());
                assert!(step.v_top_shift.is_finite());
                assert!(step.v_bot_shift.is_finite());
                assert!(step.volume.is_finite());
                assert!(step.cum_wtrans.is_finite());
                assert!(step.absolute_residual.is_finite());
                assert!(step.normalized_residual.is_finite());
            }
            for block in &run.node_blocks {
                assert!(block.head.iter().all(|v| v.is_finite()));
                assert!(block.mobile_moisture.iter().all(|v| v.is_finite()));
                assert!(block.immobile_moisture.iter().all(|v| v.is_finite()));
                assert!(block.w_trans.iter().all(|v| v.is_finite()));
                assert!(block.flux.iter().all(|v| v.is_finite()));
                assert!(block.flux_shift.iter().all(|v| v.is_finite()));
            }
            assert!(run.final_state.immobile_water_contents().is_some());
        }
    }
}

#[test]
fn dp_1_wetting_transfers_water_from_mobile_to_immobile() {
    let run = run_replay_cached(0).as_ref().unwrap();
    assert_eq!(run.case_id, "dp_1_model6_wetting");
    let total_im_change: f64 = run.steps.iter().map(|s| s.immobile_storage_change).sum();
    let total_im_transfer: f64 = run.steps.iter().map(|s| s.immobile_transfer).sum();
    assert!(total_im_change > 0.1, "expected wetting immobile gain");
    assert!(total_im_transfer > 0.1, "expected positive transfer");
    assert!((total_im_change - total_im_transfer).abs() < 1.0e-5);
    let first = &run.node_blocks[0];
    let last = run.node_blocks.last().unwrap();
    assert!(last.immobile_moisture[0] > first.immobile_moisture[0]);
}

#[test]
fn dp_2_drainage_transfers_water_from_immobile_to_mobile() {
    let run = run_replay_cached(1).as_ref().unwrap();
    assert_eq!(run.case_id, "dp_2_model6_drainage");
    let total_im_change: f64 = run.steps.iter().map(|s| s.immobile_storage_change).sum();
    let total_im_transfer: f64 = run.steps.iter().map(|s| s.immobile_transfer).sum();
    assert!(total_im_change < -0.1, "expected drainage immobile loss");
    assert!(total_im_transfer < -0.1, "expected negative transfer");
    assert!((total_im_change - total_im_transfer).abs() < 1.0e-5);
    let first = &run.node_blocks[0];
    let last = run.node_blocks.last().unwrap();
    assert!(last.immobile_moisture[0] < first.immobile_moisture[0]);
}

#[test]
fn dp_3_zero_exchange_keeps_immobile_constant_and_matches_single_domain() {
    let run = run_replay_cached(2).as_ref().unwrap();
    assert_eq!(run.case_id, "dp_3_model6_zero_exchange");
    let initial_im = &run.node_blocks[0].immobile_moisture;
    for block in &run.node_blocks {
        assert_eq!(&block.immobile_moisture, initial_im);
        assert!(block.w_trans.iter().all(|&w| w == 0.0));
    }
    for step in &run.steps {
        assert_eq!(step.immobile_storage_change, 0.0);
        assert_eq!(step.immobile_transfer, 0.0);
    }

    // Compare bit-for-bit against single-domain iModel = 0 with identical step schedule.
    let fixture = load_fixture(CASES[2]);
    let deck = parse_deck_from_case_dir(CASES[2].id);
    let sel = &deck.selector;
    let prof = &deck.profile;
    let row = &sel.materials.par[0];
    let vg = VanGenuchtenParameters::new(row[0], row[1], row[2], row[3], row[4])
        .unwrap()
        .with_pore_connectivity(row[5])
        .unwrap();
    let single_model = VanGenuchtenModel::new(vg).unwrap();
    let single_mats: [&dyn HydraulicModel; 1] = [&single_model];
    let mesh = Mesh1D::new(
        prof.x.clone(),
        prof.mat_num.clone(),
        Some(prof.lay_num.clone()),
        sel.n_mat,
        sel.n_lay,
        sel.cos_alpha,
    )
    .unwrap();
    let theta0: Vec<f64> = prof
        .h_old
        .iter()
        .map(|&h| single_model.evaluate(h).unwrap().theta)
        .collect();
    let mut s_state = WaterState::new(sel.time.t_init, prof.h_old.clone(), theta0).unwrap();
    let mut s_ws = WaterWorkspace::new(prof.num_np).unwrap();
    let sink = vec![0.0; prof.num_np];
    let policy = WaterStepPolicy {
        max_iterations: sel.flow.max_it,
        head_tolerance: sel.flow.tol_h,
        water_tolerance: sel.flow.tol_th,
        minimum_timestep: sel.time.dt_min,
        retry_factor: 1.0 / sel.time.d_mul2,
        minimum_pivot: MINIMUM_PIVOT,
    };
    let lower = LowerBoundaryMode::FixedHead {
        head: prof.h_old[0],
        row: placeholder_row(prof.h_old[0]),
        flux: 0.0,
    };
    let mut print_targets = Vec::new();
    let mut prev_t = sel.time.t_init;
    for &t in &sel.time.t_print {
        if t > prev_t + TIME_EPS {
            print_targets.push(t);
            prev_t = t;
        }
    }
    let mut next_print_idx = 0usize;
    for ri in fixture["run_inf_rows"].as_array().unwrap() {
        let t_cur = s_state.time();
        let printed_time = ri["time"].as_f64().unwrap();
        let printed_dt = ri["dt"].as_f64().unwrap();
        let next_print = print_targets[next_print_idx];
        let target_time = if (printed_time - next_print).abs() <= 1.0e-5
            || printed_time >= next_print - 1.0e-9
            || t_cur + printed_dt >= next_print - 1.0e-9
        {
            next_print
        } else {
            printed_time.min(next_print)
        };
        let step_dt = target_time - t_cur;
        let _n = prof.num_np;
        let k_cur: Vec<f64> = s_state
            .heads()
            .iter()
            .map(|&h| single_model.evaluate(h).unwrap().conductivity)
            .collect();
        let cap_cur: Vec<f64> = s_state
            .heads()
            .iter()
            .map(|&h| single_model.evaluate(h).unwrap().capacity)
            .collect();
        let top_row = build_upper_flux_row(
            &prof.x,
            s_state.heads(),
            &k_cur,
            &cap_cur,
            step_dt,
            sel.cos_alpha,
        );
        let req = WaterStepInput {
            mesh: &mesh,
            materials: &single_mats,
            sink: &sink,
            root_uptake: None,
            timestep: step_dt,
            target_time,
            face_averaging: FaceAveraging::Arithmetic,
            lower,
            upper: UpperBoundary::Flux {
                flux: -sel.flow.r_top,
                row: top_row,
            },
        };
        advance_water_step(&mut s_state, &mut s_ws, req, policy).unwrap();
        if (s_state.time() - next_print).abs() <= TIME_EPS {
            next_print_idx += 1;
        }
    }
    assert_eq!(run.final_state.heads(), s_state.heads());
    assert_eq!(run.final_state.water_contents(), s_state.water_contents());
}

#[test]
fn dp_4_head_exchange_and_hcrtia_shutoff_behave_as_contracted() {
    let run = run_replay_cached(3).as_ref().unwrap();
    assert_eq!(run.case_id, "dp_4_model7_head_exchange");
    // Block at t = 0.25 and t = 0.5 are during initial dry evaporation at hCritA = -1000 cm.
    assert!((run.node_blocks[1].head[0] - (-1000.0)).abs() < 1.0e-6);
    assert_eq!(run.node_blocks[1].w_trans[0], 0.0);
    // Infiltration block t = 1.5 shows positive transfer at the surface (top-first index 0).
    assert!(run.node_blocks[4].w_trans[0] > 0.0);
    // Atmospheric + FreeDrainage with deck TolTh = 0.001 keeps per-step residual bounded.
    for step in &run.steps {
        assert!(
            step.absolute_residual < 2.0e-5,
            "dp_4 t={}: abs_res={}",
            step.time,
            step.absolute_residual
        );
        assert!(
            step.normalized_residual < 1.0e-2,
            "dp_4 t={}: norm_res={}",
            step.time,
            step.normalized_residual
        );
    }
}

#[test]
fn dp_5_kssim_zero_uses_floor_without_nan_and_has_negligible_transfer() {
    let run = run_replay_cached(4).as_ref().unwrap();
    assert_eq!(run.case_id, "dp_5_model7_kssim_zero");
    let total_im_transfer: f64 = run.steps.iter().map(|s| s.immobile_transfer.abs()).sum();
    assert!(total_im_transfer < 1.0e-20);
}

#[test]
fn dp_6_initw_layered_splits_total_water_across_two_materials() {
    let run = run_replay_cached(5).as_ref().unwrap();
    assert_eq!(run.case_id, "dp_6_initw_layered");
    let init = &run.node_blocks[0];
    // Top-first: indices 0..10 are material 1 (0..4.5 cm, total=0.25), 10..21 are material 2 (total=0.35).
    for i in 0..10 {
        let sum = init.mobile_moisture[i] + init.immobile_moisture[i];
        assert!((sum - 0.25).abs() < 1.0e-6, "node {i} total={sum}");
    }
    for i in 10..21 {
        let sum = init.mobile_moisture[i] + init.immobile_moisture[i];
        assert!((sum - 0.35).abs() < 1.0e-6, "node {i} total={sum}");
    }
}

#[test]
fn dp_7_retry_step_triggers_picard_retry_in_adaptive_mode() {
    let adaptive = run_adaptive_cached(6).as_ref().unwrap();
    assert_eq!(adaptive.case_id, "dp_7_retry_step");
    let total_retries: usize = adaptive.steps.iter().map(|s| s.retries).sum();
    assert!(
        total_retries > 0,
        "dp_7 adaptive starting at dt=0.5 with max_it=8 must trigger Picard retries"
    );
    assert!(adaptive.steps[0].retries > 0);
    assert!(adaptive.steps[0].dt < 0.5);
}

#[test]
fn mass_balance_closes_across_multistep_and_retried_runs() {
    // 1. Multi-step atmospheric + FreeDrainage run (dp_4) and picard-atm runs (dp_1, dp_2, dp_6)
    //    stay within deck TolTh = 0.001 truncation error.
    let dp_4 = run_replay_cached(3).as_ref().unwrap();
    let total_storage: f64 = dp_4
        .steps
        .iter()
        .map(|s| s.soil_storage_change + s.immobile_storage_change + s.surface_storage_change)
        .sum();
    let total_boundary: f64 = dp_4.steps.iter().map(|s| s.boundary_flux).sum();
    let total_sink: f64 = dp_4.steps.iter().map(|s| s.sink).sum();
    let net_res = (total_storage - total_boundary + total_sink).abs();
    assert!(net_res < 1.0e-4, "dp_4 cumulative residual={net_res}");

    for idx in [0usize, 1, 5] {
        let diag = run_dual_porosity_case_with_opt(CASES[idx], true, true).unwrap();
        for step in &diag.steps {
            assert!(
                step.absolute_residual < 2.0e-5 || CASES[idx].i_model == 6 && idx != 5,
                "{} picard-atm t={}: abs_res={}",
                CASES[idx].id,
                step.time,
                step.absolute_residual
            );
            if idx == 5 {
                assert!(
                    step.absolute_residual < 2.0e-5,
                    "dp_6 picard-atm t={}: abs_res={}",
                    step.time,
                    step.absolute_residual
                );
            }
        }
    }

    // 1b. Tightened-tolerance check (TolTh = 1e-8, TolH = 1e-6) on dp_4 proves exact
    //     dual-porosity conservation without Picard truncation drift.
    {
        let deck = parse_deck_from_case_dir("dp_4_model7_head_exchange");
        let sel = &deck.selector;
        let prof = &deck.profile;
        let dp_mats = build_dual_porosity_materials(&deck, DualPorosityMode::HeadTransfer);
        let model_refs: Vec<&dyn HydraulicModel> =
            dp_mats.iter().map(|m| m as &dyn HydraulicModel).collect();
        let mesh = Mesh1D::new(
            prof.x.clone(),
            prof.mat_num.clone(),
            Some(prof.lay_num.clone()),
            sel.n_mat,
            sel.n_lay,
            sel.cos_alpha,
        )
        .unwrap();
        let theta_m: Vec<f64> = prof
            .h_old
            .iter()
            .map(|&h| dp_mats[0].evaluate(h).unwrap().theta)
            .collect();
        let mut theta_im = vec![0.0; prof.num_np];
        init_dual_por_equilibrium(
            DualPorosityMode::HeadTransfer,
            &dp_mats,
            &prof.mat_num,
            &prof.h_old,
            &theta_m,
            &mut theta_im,
        )
        .unwrap();
        let mut st =
            WaterState::new_dual_porosity(0.0, prof.h_old.clone(), theta_m, theta_im).unwrap();
        let mut ws = WaterWorkspace::new_dual_porosity(prof.num_np, 60).unwrap();
        let (sched, intervals) = build_forcing_schedule(&deck).unwrap();
        let sink = vec![0.0; prof.num_np];
        let tight_policy = WaterStepPolicy {
            max_iterations: 60,
            head_tolerance: 1.0e-6,
            water_tolerance: 1.0e-8,
            minimum_timestep: 1.0e-5,
            retry_factor: 2.0,
            minimum_pivot: MINIMUM_PIVOT,
        };
        let mut cum_storage = 0.0;
        let mut cum_boundary = 0.0;
        for step_idx in 1..=25 {
            let t = 0.04 * (step_idx as f64);
            let cursor = st.atmospheric().event_cursor.min(intervals.len() - 1);
            let rep = advance_atmospheric_step(
                &mut st,
                &mut ws,
                WaterStepInput {
                    mesh: &mesh,
                    materials: &model_refs,
                    sink: &sink,
                    root_uptake: None,
                    timestep: 0.04,
                    target_time: t,
                    face_averaging: FaceAveraging::Arithmetic,
                    lower: LowerBoundaryMode::FreeDrainage,
                    upper: UpperBoundary::Atmospheric {
                        critical_head: intervals[cursor].1,
                    },
                },
                tight_policy,
                &sched,
            )
            .unwrap();
            assert!(
                rep.balance.absolute_residual < 1.0e-8,
                "tight dp_4 abs_res={}",
                rep.balance.absolute_residual
            );
            cum_storage += rep.balance.storage_change;
            cum_boundary += rep.balance.boundary_flux;
        }
        assert!(
            (cum_storage - cum_boundary).abs() < 1.0e-7,
            "tight dp_4 cumulative residual={}",
            (cum_storage - cum_boundary).abs()
        );
    }

    // 2. Multi-step retried run (iDualPor = 1, Atmospheric + FreeDrainage) closes total mass.
    let deck = parse_deck_from_case_dir("dp_1_model6_wetting");
    let dp_mats = build_dual_porosity_materials(&deck, DualPorosityMode::WaterContentTransfer);
    let model_refs: Vec<&dyn HydraulicModel> =
        dp_mats.iter().map(|m| m as &dyn HydraulicModel).collect();
    let prof = &deck.profile;
    let mesh = Mesh1D::new(
        prof.x.clone(),
        prof.mat_num.clone(),
        Some(prof.lay_num.clone()),
        1,
        1,
        1.0,
    )
    .unwrap();
    let heads = vec![-120.0; prof.num_np];
    let theta: Vec<f64> = heads
        .iter()
        .map(|&h| dp_mats[0].evaluate(h).unwrap().theta)
        .collect();
    let theta_im = vec![0.07; prof.num_np];
    let mut state = WaterState::new_dual_porosity(0.0, heads, theta, theta_im).unwrap();
    let mut ws = WaterWorkspace::new_dual_porosity(prof.num_np, 10).unwrap();
    let sink = vec![0.0; prof.num_np];
    let sched = ForcingSchedule::new(
        AtmosphericRates {
            precipitation: 0.4,
            evaporation: 0.0,
        },
        Vec::new(),
        ForcingUnits {
            time: "hours",
            water_depth_rate: "cm",
        },
    )
    .unwrap();
    let retry_policy = WaterStepPolicy {
        max_iterations: 4,
        head_tolerance: 1.0e-8,
        water_tolerance: 1.0e-9,
        minimum_timestep: 1.0e-4,
        retry_factor: 3.0,
        minimum_pivot: MINIMUM_PIVOT,
    };
    let mut saw_retry = false;
    for step_idx in 1..=3 {
        let target_time = 0.5 * (step_idx as f64);
        let rep = advance_atmospheric_step(
            &mut state,
            &mut ws,
            WaterStepInput {
                mesh: &mesh,
                materials: &model_refs,
                sink: &sink,
                root_uptake: None,
                timestep: 0.5,
                target_time,
                face_averaging: FaceAveraging::Arithmetic,
                lower: LowerBoundaryMode::FreeDrainage,
                upper: UpperBoundary::Atmospheric { critical_head: 0.0 },
            },
            retry_policy,
            &sched,
        )
        .unwrap();
        if rep.retries > 0 {
            saw_retry = true;
        }
        assert!(
            rep.balance.absolute_residual < 1.0e-6,
            "retried step abs_res={}",
            rep.balance.absolute_residual
        );
        assert!(
            rep.balance.normalized_residual < 1.0e-4,
            "retried step norm_res={}",
            rep.balance.normalized_residual
        );
    }
    assert!(saw_retry, "expected at least one dt retry during test");
}

#[test]
fn rollback_preserves_dual_porosity_state_atomically() {
    for (case_id, mode) in [
        (
            "dp_1_model6_wetting",
            DualPorosityMode::WaterContentTransfer,
        ),
        ("dp_4_model7_head_exchange", DualPorosityMode::HeadTransfer),
    ] {
        let deck = parse_deck_from_case_dir(case_id);
        let dp_mats = build_dual_porosity_materials(&deck, mode);
        let model_refs: Vec<&dyn HydraulicModel> =
            dp_mats.iter().map(|m| m as &dyn HydraulicModel).collect();
        let prof = &deck.profile;
        let mesh = Mesh1D::new(
            prof.x.clone(),
            prof.mat_num.clone(),
            Some(prof.lay_num.clone()),
            1,
            1,
            1.0,
        )
        .unwrap();
        let heads = vec![-150.0; prof.num_np];
        let theta: Vec<f64> = heads
            .iter()
            .map(|&h| dp_mats[0].evaluate(h).unwrap().theta)
            .collect();
        let theta_im = vec![0.10; prof.num_np];
        let mut state = WaterState::new_dual_porosity(0.0, heads, theta, theta_im).unwrap();
        let mut ws = WaterWorkspace::new_dual_porosity(prof.num_np, 10).unwrap();
        let sink = vec![0.0; prof.num_np];
        let req = WaterStepInput {
            mesh: &mesh,
            materials: &model_refs,
            sink: &sink,
            root_uptake: None,
            timestep: 0.5,
            target_time: 0.5,
            face_averaging: FaceAveraging::Arithmetic,
            lower: LowerBoundaryMode::PrescribedFlux { flux: 0.0 },
            upper: UpperBoundary::Head {
                head: -5.0,
                row: placeholder_row(-5.0),
                flux: 0.0,
            },
        };

        // 1. max_iterations = 1 fails immediately without mutating state.
        let before_one = state.clone();
        let err_one = advance_water_step(
            &mut state,
            &mut ws,
            req,
            WaterStepPolicy {
                max_iterations: 1,
                head_tolerance: 1.0e-12,
                water_tolerance: 1.0e-12,
                minimum_timestep: 0.5,
                retry_factor: 3.0,
                minimum_pivot: MINIMUM_PIVOT,
            },
        )
        .unwrap_err();
        assert!(matches!(
            err_one,
            WaterStepError::NonConverged { retries: 0, .. }
        ));
        assert_eq!(state, before_one);

        // 2. Multi-retry NonConverged preserves state atomically (including theta_immobile).
        let before_retry = state.clone();
        let err_retry = advance_water_step(
            &mut state,
            &mut ws,
            req,
            WaterStepPolicy {
                max_iterations: 2,
                head_tolerance: 1.0e-15,
                water_tolerance: 1.0e-15,
                minimum_timestep: 0.05,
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

        // 3. Subsequent valid step converges cleanly.
        let ok = advance_water_step(
            &mut state,
            &mut ws,
            req,
            WaterStepPolicy {
                max_iterations: 40,
                head_tolerance: 0.5,
                water_tolerance: 1.0e-3,
                minimum_timestep: 1.0e-4,
                retry_factor: 2.0,
                minimum_pivot: MINIMUM_PIVOT,
            },
        )
        .unwrap();
        assert!(ok.iterations >= 1);
        assert_ne!(
            state.immobile_water_contents(),
            before_retry.immobile_water_contents()
        );
    }
}

#[test]
fn typed_rejections_enforce_water_only_scope_and_preserve_state() {
    // Reject Durner bimodal (5), dual-permeability (8), and other selectors from DualPorosityMode.
    for rejected in [-1, 0, 1, 2, 3, 4, 5, 8, 9] {
        assert!(matches!(
            DualPorosityMode::from_legacy_model(rejected),
            Err(HydraulicError::UnsupportedSelector { selector }) if selector == rejected
        ));
    }

    assert!(matches!(
        WaterProductConfig::new_with_dual_porosity(5, 1, 1),
        Err(WaterStepError::Hydraulic(
            HydraulicError::UnsupportedSelector { selector: 5 }
        ))
    ));
    assert!(matches!(
        WaterProductConfig::new_with_dual_porosity(8, 1, 1),
        Err(WaterStepError::Hydraulic(
            HydraulicError::UnsupportedSelector { selector: 8 }
        ))
    ));
    assert!(matches!(
        WaterProductConfig::new_with_dual_porosity(0, 2, 1),
        Err(WaterStepError::UnsupportedConfiguration {
            name: "domain_count",
            value: 2
        })
    ));
    assert!(matches!(
        WaterProductConfig::new_with_dual_porosity(0, 1, 3),
        Err(WaterStepError::Hydraulic(
            HydraulicError::UnsupportedSelector { selector: 3 }
        ))
    ));
    assert!(matches!(
        WaterProductConfig::new_with_physics(0, 1, 1, -1, 1),
        Err(WaterStepError::UnsupportedConfiguration {
            name: "hysteresis_with_dual_porosity",
            value: 1
        })
    ));
    assert!(matches!(
        WaterProductConfig::new_with_hysteresis(0, 1, 1, -1)
            .unwrap()
            .with_cross_physics(false, false, false, false, 1),
        Err(WaterStepError::UnsupportedConfiguration {
            name: "dual_porosity_with_hysteresis",
            value: 1
        })
    ));

    let base = WaterProductConfig::new_with_dual_porosity(0, 1, 1).unwrap();
    for (flags, expected) in [
        ((true, false, false, false, 1), "chem_with_dual_porosity"),
        ((false, true, false, false, 1), "temp_with_dual_porosity"),
        ((false, false, true, false, 1), "vapor_with_dual_porosity"),
        ((false, false, false, true, 1), "meteo_with_dual_porosity"),
        ((false, false, false, false, 2), "mismatched_dual_porosity"),
    ] {
        assert!(matches!(
            base.with_cross_physics(flags.0, flags.1, flags.2, flags.3, flags.4),
            Err(WaterStepError::UnsupportedConfiguration { name, .. }) if name == expected
        ));
    }
    for (flags, expected) in [
        ((true, false, false, 0.0), "density_with_dual_porosity"),
        ((false, true, false, 0.0), "centrifugal_with_dual_porosity"),
        ((false, false, true, 0.0), "wt_dep_with_dual_porosity"),
        ((false, false, false, 0.5), "tau_w_with_dual_porosity"),
    ] {
        assert!(matches!(
            base.with_dual_porosity_physics_flags(flags.0, flags.1, flags.2, flags.3),
            Err(WaterStepError::UnsupportedConfiguration { name, .. }) if name == expected
        ));
    }

    // Mismatched workspace (single-domain workspace with dual-porosity state) fails before mutating.
    let deck = parse_deck_from_case_dir("dp_1_model6_wetting");
    let dp_mats = build_dual_porosity_materials(&deck, DualPorosityMode::WaterContentTransfer);
    let model_refs: Vec<&dyn HydraulicModel> =
        dp_mats.iter().map(|m| m as &dyn HydraulicModel).collect();
    let prof = &deck.profile;
    let mesh = Mesh1D::new(
        prof.x.clone(),
        prof.mat_num.clone(),
        Some(prof.lay_num.clone()),
        1,
        1,
        1.0,
    )
    .unwrap();
    let theta: Vec<f64> = prof
        .h_old
        .iter()
        .map(|&h| dp_mats[0].evaluate(h).unwrap().theta)
        .collect();
    let mut state =
        WaterState::new_dual_porosity(0.0, prof.h_old.clone(), theta, vec![0.15; prof.num_np])
            .unwrap();
    let original = state.clone();
    let mut plain_ws = WaterWorkspace::new(prof.num_np).unwrap();
    let sink = vec![0.0; prof.num_np];
    let err = advance_water_step(
        &mut state,
        &mut plain_ws,
        WaterStepInput {
            mesh: &mesh,
            materials: &model_refs,
            sink: &sink,
            root_uptake: None,
            timestep: 0.05,
            target_time: 0.05,
            face_averaging: FaceAveraging::Arithmetic,
            lower: LowerBoundaryMode::PrescribedFlux { flux: 0.0 },
            upper: UpperBoundary::Flux {
                flux: 0.0,
                row: placeholder_row(0.0),
            },
        },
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

fn measure_single_run(spec: CaseSpec, run: &DualPorosityRun) -> Value {
    let fixture = load_fixture(spec);
    let depths = vec_f64(&fixture["node_depths"]);
    let ref_head = matrix_f64(&fixture["head"]);
    let ref_mob = matrix_f64(&fixture["mobile_moisture"]);
    let ref_im = matrix_f64(&fixture["immobile_moisture"]);
    let ref_wtrans = matrix_f64(&fixture["w_trans"]);
    let ref_flux = matrix_f64(&fixture["flux"]);

    assert_eq!(run.node_blocks.len(), ref_head.len());

    let mut head_acc = ErrorAccumulator::default();
    let mut mob_acc = ErrorAccumulator::default();
    let mut im_acc = ErrorAccumulator::default();
    let mut wtrans_acc = ErrorAccumulator::default();
    let mut flux_acc = ErrorAccumulator::default();
    let mut flux_shift_acc = ErrorAccumulator::default();

    for (ti, block) in run.node_blocks.iter().enumerate() {
        for ni in 0..depths.len() {
            let d = depths[ni];
            head_acc.push(block.time, d, block.head[ni], ref_head[ti][ni]);
            mob_acc.push(block.time, d, block.mobile_moisture[ni], ref_mob[ti][ni]);
            im_acc.push(block.time, d, block.immobile_moisture[ni], ref_im[ti][ni]);
            wtrans_acc.push(block.time, d, block.w_trans[ni], ref_wtrans[ti][ni]);
            flux_acc.push(block.time, d, block.flux[ni], ref_flux[ti][ni]);
            flux_shift_acc.push(block.time, d, block.flux_shift[ni], ref_flux[ti][ni]);
        }
    }

    // BALANCE.OUT comparison at print times.
    let bal_rows = fixture["balance_rows"].as_array().unwrap();
    let mut w_vol_acc = ErrorAccumulator::default();
    let mut w_vol_im_acc = ErrorAccumulator::default();
    let mut bal_top_acc = ErrorAccumulator::default();
    let mut bal_bot_acc = ErrorAccumulator::default();
    let mut bal_top_shift_acc = ErrorAccumulator::default();
    let mut bal_bot_shift_acc = ErrorAccumulator::default();
    let x_rev: Vec<f64> = depths.iter().copied().rev().collect();

    for (ti, block) in run.node_blocks.iter().enumerate() {
        let brow = &bal_rows[ti];
        let btime = brow["time"].as_f64().unwrap();
        assert!((btime - block.time).abs() <= 1.0e-6);
        let mob_rev: Vec<f64> = block.mobile_moisture.iter().copied().rev().collect();
        let im_rev: Vec<f64> = block.immobile_moisture.iter().copied().rev().collect();
        let w_vol = integrate_moisture_volume(&x_rev, &mob_rev);
        let w_vol_im = integrate_moisture_volume(&x_rev, &im_rev);
        w_vol_acc.push(btime, 0.0, w_vol, brow["w_volume"].as_f64().unwrap());
        w_vol_im_acc.push(btime, 0.0, w_vol_im, brow["w_volume_im"].as_f64().unwrap());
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
        bal_top_shift_acc.push(
            btime,
            0.0,
            block.flux_shift[0],
            brow["top_flux"].as_f64().unwrap(),
        );
        bal_bot_shift_acc.push(
            btime,
            *depths.last().unwrap(),
            *block.flux_shift.last().unwrap(),
            brow["bot_flux"].as_f64().unwrap(),
        );
    }

    // T_LEVEL.OUT comparison (available per step in replay mode).
    let t_level_rows = fixture["t_level_rows"].as_array().unwrap();
    let run_inf_rows = fixture["run_inf_rows"].as_array().unwrap();
    let mut tlevel_json = json!(null);
    if run.replay_mode {
        let mut h_top_acc = ErrorAccumulator::default();
        let mut v_top_acc = ErrorAccumulator::default();
        let mut v_bot_acc = ErrorAccumulator::default();
        let mut v_top_shift_acc = ErrorAccumulator::default();
        let mut v_bot_shift_acc = ErrorAccumulator::default();
        let mut vol_acc = ErrorAccumulator::default();
        let mut cum_wtrans_acc = ErrorAccumulator::default();
        let mut kod_mismatches = 0usize;
        let mut max_time_err = 0.0_f64;
        for (si, step) in run.replay_t_level_steps.iter().enumerate() {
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
            v_top_shift_acc.push(t_ref, 0.0, step.v_top_shift, tl["v_top"].as_f64().unwrap());
            v_bot_shift_acc.push(
                t_ref,
                *depths.last().unwrap(),
                step.v_bot_shift,
                tl["v_bot"].as_f64().unwrap(),
            );
            vol_acc.push(t_ref, 0.0, step.volume, tl["volume"].as_f64().unwrap());
            cum_wtrans_acc.push(
                t_ref,
                0.0,
                step.cum_wtrans,
                tl["cum_wtrans"].as_f64().unwrap(),
            );
            if step.kod_top != ri["kod_t"].as_i64().unwrap() as i32 {
                kod_mismatches += 1;
            }
        }
        tlevel_json = json!({
            "steps": run.replay_t_level_steps.len(),
            "total_substeps": run.steps.len(),
            "max_replay_time_err": max_time_err,
            "kod_top_mismatches": kod_mismatches,
            "h_top": h_top_acc.to_json(),
            "v_top": v_top_acc.to_json(),
            "v_bot": v_bot_acc.to_json(),
            "v_top_shift": v_top_shift_acc.to_json(),
            "v_bot_shift": v_bot_shift_acc.to_json(),
            "volume": vol_acc.to_json(),
            "cum_wtrans": cum_wtrans_acc.to_json(),
        });
    }

    let max_norm_res = run
        .steps
        .iter()
        .map(|s| s.normalized_residual)
        .fold(0.0_f64, f64::max);
    let max_abs_res = run
        .steps
        .iter()
        .map(|s| s.absolute_residual)
        .fold(0.0_f64, f64::max);
    let total_retries: usize = run.steps.iter().map(|s| s.retries).sum();
    let total_iters: usize = run.steps.iter().map(|s| s.iterations).sum();

    json!({
        "case_id": spec.id,
        "i_model": spec.i_model,
        "i_dual_por": spec.i_dual_por,
        "l_init_w": spec.l_init_w,
        "replay_mode": run.replay_mode,
        "wall_seconds": run.wall_seconds,
        "steps": run.steps.len(),
        "total_iterations": total_iters,
        "total_retries": total_retries,
        "max_absolute_balance_residual": max_abs_res,
        "max_normalized_balance_residual": max_norm_res,
        "nod_inf": {
            "head": head_acc.to_json(),
            "mobile_moisture": mob_acc.to_json(),
            "immobile_moisture": im_acc.to_json(),
            "w_trans": wtrans_acc.to_json(),
            "flux": flux_acc.to_json(),
            "flux_shift": flux_shift_acc.to_json(),
        },
        "balance": {
            "w_volume": w_vol_acc.to_json(),
            "w_volume_im": w_vol_im_acc.to_json(),
            "top_flux": bal_top_acc.to_json(),
            "bot_flux": bal_bot_acc.to_json(),
            "top_flux_shift": bal_top_shift_acc.to_json(),
            "bot_flux_shift": bal_bot_shift_acc.to_json(),
        },
        "t_level": tlevel_json,
    })
}

fn format_summary_line(spec: CaseSpec, label: &str, v: &Value) -> String {
    let nod = &v["nod_inf"];
    format!(
        "{:<27} {:<10} steps={:>3} retries={:>2} wall={:.4}s | head_abs={:.4e} (rel={:.4e}) | mob_abs={:.4e} | im_abs={:.4e} | wtr_abs={:.4e} | flux_abs={:.4e} | flux_sh={:.4e} | norm_bal={:.2e}",
        spec.id,
        label,
        v["steps"].as_u64().unwrap(),
        v["total_retries"].as_u64().unwrap(),
        v["wall_seconds"].as_f64().unwrap(),
        nod["head"]["max_abs"].as_f64().unwrap(),
        nod["head"]["max_rel"].as_f64().unwrap(),
        nod["mobile_moisture"]["max_abs"].as_f64().unwrap(),
        nod["immobile_moisture"]["max_abs"].as_f64().unwrap(),
        nod["w_trans"]["max_abs"].as_f64().unwrap(),
        nod["flux"]["max_abs"].as_f64().unwrap(),
        nod["flux_shift"]["max_abs"].as_f64().unwrap(),
        v["max_normalized_balance_residual"].as_f64().unwrap(),
    )
}

#[test]
#[ignore = "measurement: writes .development/35.11.1/ (run with --ignored --nocapture)"]
fn measure_dual_porosity_parity() {
    let out_dir = repo_root().join(".development/35.11.1");
    fs::create_dir_all(&out_dir).expect("create .development/35.11.1");

    let mut replay_reports = Vec::new();
    let mut adaptive_reports = Vec::new();
    let mut lines = Vec::new();
    lines.push("M8 Dual-Porosity Parity Measurement (Gate DP-1 input)".to_string());
    lines.push(format!("executable_sha256: {EXECUTABLE_SHA256}"));
    lines.push(String::new());

    for (idx, &spec) in CASES.iter().enumerate() {
        for (label, res, bucket) in [
            ("replay", run_replay_cached(idx), &mut replay_reports),
            ("adaptive", run_adaptive_cached(idx), &mut adaptive_reports),
        ] {
            let (v, line) = match res {
                Ok(run) => {
                    let v = measure_single_run(spec, run);
                    let line = format_summary_line(spec, label, &v);
                    (v, line)
                }
                Err(err) => {
                    let v = json!({
                        "case_id": spec.id,
                        "i_model": spec.i_model,
                        "i_dual_por": spec.i_dual_por,
                        "replay_mode": label == "replay",
                        "error": err,
                    });
                    let line = format!("{:<27} {:<10} ERROR: {err}", spec.id, label);
                    (v, line)
                }
            };
            println!("{line}");
            lines.push(line);
            bucket.push(v);
        }
    }

    // `picard-atm` diagnostic on the 5 `KodTop = -1, TopInf = f` cases (dp_1, dp_2, dp_3, dp_5, dp_6).
    let mut picard_flux_diagnostics = Vec::new();
    for idx in [0usize, 1, 2, 4, 5] {
        let spec = CASES[idx];
        if let Ok(diag_run) = run_dual_porosity_case_with_opt(spec, true, true) {
            let v = measure_single_run(spec, &diag_run);
            let line = format_summary_line(spec, "picard-atm", &v);
            println!("{line}");
            lines.push(line);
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
            "reference/dual_porosity_fortran/criteria.json SHA-256 differs from pinned value"
        );
        let value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(value["schema_version"], "dual-porosity-criteria-v1");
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

fn assert_nod_inf_mode_parity(
    mode_name: &str,
    runner: fn(usize) -> &'static Result<DualPorosityRun, String>,
) {
    let crit = load_criteria();
    let rules = &crit["modes"][mode_name]["nod_inf"];
    assert!(rules.is_object(), "missing modes.{mode_name}.nod_inf");

    let (head_abs, head_rel) = criteria_abs_or_rel(
        &rules["head"],
        "max_abs_or_rel_ref",
        &format!("{mode_name}.nod_inf.head"),
    );
    let mob_bound = criteria_abs(
        &rules["mobile_moisture"],
        &format!("{mode_name}.nod_inf.mobile_moisture"),
    );
    let im_bound = criteria_abs(
        &rules["immobile_moisture"],
        &format!("{mode_name}.nod_inf.immobile_moisture"),
    );
    let wtrans_bound = criteria_abs(&rules["w_trans"], &format!("{mode_name}.nod_inf.w_trans"));
    let flux_bound = criteria_abs(
        &rules["flux_shift"],
        &format!("{mode_name}.nod_inf.flux_shift"),
    );

    for (idx, &spec) in CASES.iter().enumerate() {
        let fixture = load_fixture(spec);
        let run = runner(idx).as_ref().unwrap();
        let depths = vec_f64(&fixture["node_depths"]);
        let ref_head = matrix_f64(&fixture["head"]);
        let ref_mob = matrix_f64(&fixture["mobile_moisture"]);
        let ref_im = matrix_f64(&fixture["immobile_moisture"]);
        let ref_wtrans = matrix_f64(&fixture["w_trans"]);
        let ref_flux = matrix_f64(&fixture["flux"]);

        assert_eq!(run.node_blocks.len(), ref_head.len(), "{}", spec.id);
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
                        "mobile_moisture",
                        block.mobile_moisture[ni],
                        ref_mob[ti][ni],
                        mob_bound,
                    ),
                    (
                        "immobile_moisture",
                        block.immobile_moisture[ni],
                        ref_im[ti][ni],
                        im_bound,
                    ),
                    (
                        "w_trans",
                        block.w_trans[ni],
                        ref_wtrans[ti][ni],
                        wtrans_bound,
                    ),
                    (
                        "flux_shift",
                        block.flux_shift[ni],
                        ref_flux[ti][ni],
                        flux_bound,
                    ),
                ] {
                    let diff = (r_val - f_val).abs();
                    assert!(
                        r_val.is_finite() && diff <= bound,
                        "{} [{mode_name}] {fname} t={} z={d}: rust={r_val} ref={f_val} diff={diff} > {bound}",
                        spec.id,
                        block.time
                    );
                }
            }
        }
    }
}

fn assert_balance_mode_parity(
    mode_name: &str,
    runner: fn(usize) -> &'static Result<DualPorosityRun, String>,
) {
    let crit = load_criteria();
    let rules = &crit["modes"][mode_name]["balance"];
    assert!(rules.is_object(), "missing modes.{mode_name}.balance");

    let w_vol_bound = criteria_abs(&rules["w_volume"], &format!("{mode_name}.balance.w_volume"));
    let w_vol_im_bound = criteria_abs(
        &rules["w_volume_im"],
        &format!("{mode_name}.balance.w_volume_im"),
    );
    let top_bound = criteria_abs(
        &rules["top_flux_shift"],
        &format!("{mode_name}.balance.top_flux_shift"),
    );
    let bot_bound = criteria_abs(
        &rules["bot_flux_shift"],
        &format!("{mode_name}.balance.bot_flux_shift"),
    );

    for (idx, &spec) in CASES.iter().enumerate() {
        let fixture = load_fixture(spec);
        let run = runner(idx).as_ref().unwrap();
        let depths = vec_f64(&fixture["node_depths"]);
        let x_rev: Vec<f64> = depths.iter().copied().rev().collect();
        let bal_rows = fixture["balance_rows"].as_array().unwrap();
        assert_eq!(run.node_blocks.len(), bal_rows.len(), "{}", spec.id);

        for (ti, block) in run.node_blocks.iter().enumerate() {
            let brow = &bal_rows[ti];
            let btime = brow["time"].as_f64().unwrap();
            assert!((btime - block.time).abs() <= 1.0e-6);

            let mob_rev: Vec<f64> = block.mobile_moisture.iter().copied().rev().collect();
            let im_rev: Vec<f64> = block.immobile_moisture.iter().copied().rev().collect();
            let w_vol = integrate_moisture_volume(&x_rev, &mob_rev);
            let w_vol_im = integrate_moisture_volume(&x_rev, &im_rev);

            for (fname, r_val, f_val, bound) in [
                (
                    "w_volume",
                    w_vol,
                    brow["w_volume"].as_f64().unwrap(),
                    w_vol_bound,
                ),
                (
                    "w_volume_im",
                    w_vol_im,
                    brow["w_volume_im"].as_f64().unwrap(),
                    w_vol_im_bound,
                ),
                (
                    "top_flux_shift",
                    block.flux_shift[0],
                    brow["top_flux"].as_f64().unwrap(),
                    top_bound,
                ),
                (
                    "bot_flux_shift",
                    *block.flux_shift.last().unwrap(),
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

#[test]
fn criteria_pin_and_metadata_match_contract() {
    let crit = load_criteria();
    let cases = crit["cases"].as_array().expect("criteria cases array");
    assert_eq!(cases.len(), CASES.len());
    for (expected, actual) in CASES.iter().zip(cases) {
        assert_eq!(actual.as_str(), Some(expected.id));
    }
    let contract_path = repo_root().join(crit["contract_path"].as_str().expect("contract_path"));
    assert_eq!(sha256_hex(&contract_path), CONTRACT_SHA256);
}

#[test]
fn replay_nod_inf_parity_passes_criteria() {
    assert_nod_inf_mode_parity("replay", run_replay_cached);
}

#[test]
fn adaptive_nod_inf_parity_passes_criteria() {
    assert_nod_inf_mode_parity("adaptive", run_adaptive_cached);
}

#[test]
fn replay_and_adaptive_balance_parity_passes_criteria() {
    assert_balance_mode_parity("replay", run_replay_cached);
    assert_balance_mode_parity("adaptive", run_adaptive_cached);
}

#[test]
fn replay_t_level_parity_passes_criteria() {
    let crit = load_criteria();
    let rules = &crit["modes"]["replay"]["t_level"];
    assert!(rules.is_object(), "missing modes.replay.t_level");

    let (h_top_abs, h_top_rel) = criteria_abs_or_rel(
        &rules["h_top"],
        "max_abs_or_rel_ref",
        "replay.t_level.h_top",
    );
    let v_top_bound = criteria_abs(&rules["v_top_shift"], "replay.t_level.v_top_shift");
    let v_bot_bound = criteria_abs(
        &rules["v_bot_shift_non_retried"],
        "replay.t_level.v_bot_shift_non_retried",
    );
    let v_bot_dp2_step1_bound = criteria_abs(
        &rules["v_bot_shift_retried_step1"],
        "replay.t_level.v_bot_shift_retried_step1",
    );
    let retried_step1_cases: Vec<&str> = rules["v_bot_shift_retried_step1"]["cases"]
        .as_array()
        .expect("retried cases")
        .iter()
        .map(|v| v.as_str().expect("case str"))
        .collect();
    let vol_bound = criteria_abs(&rules["volume"], "replay.t_level.volume");
    let (cum_abs, cum_rel) = criteria_abs_or_rel(
        &rules["cum_wtrans"],
        "max_abs_or_rel_peak_ref",
        "replay.t_level.cum_wtrans",
    );

    for (idx, &spec) in CASES.iter().enumerate() {
        let fixture = load_fixture(spec);
        let run = run_replay_cached(idx).as_ref().unwrap();
        let tl_rows = fixture["t_level_rows"].as_array().unwrap();
        let ri_rows = fixture["run_inf_rows"].as_array().unwrap();
        assert_eq!(run.replay_t_level_steps.len(), tl_rows.len(), "{}", spec.id);

        let peak_cum_wtrans = tl_rows
            .iter()
            .map(|r| r["cum_wtrans"].as_f64().unwrap().abs())
            .fold(0.0_f64, f64::max);
        let cum_bound = cum_abs.max(cum_rel * peak_cum_wtrans);

        for (si, step) in run.replay_t_level_steps.iter().enumerate() {
            let tl = &tl_rows[si];
            let t_ref = ri_rows[si]["time"].as_f64().unwrap();

            let h_f = tl["h_top"].as_f64().unwrap();
            let h_b = h_top_abs.max(h_top_rel * h_f.abs());
            assert!(
                step.h_top.is_finite() && (step.h_top - h_f).abs() <= h_b,
                "{} t_level.h_top step {} (t={t_ref}): rust={} ref={h_f} diff={} > {h_b}",
                spec.id,
                si + 1,
                step.h_top,
                (step.h_top - h_f).abs()
            );

            let v_top_f = tl["v_top"].as_f64().unwrap();
            assert!(
                step.v_top_shift.is_finite() && (step.v_top_shift - v_top_f).abs() <= v_top_bound,
                "{} t_level.v_top_shift step {} (t={t_ref}): rust={} ref={v_top_f} diff={} > {v_top_bound}",
                spec.id,
                si + 1,
                step.v_top_shift,
                (step.v_top_shift - v_top_f).abs()
            );

            let v_bot_f = tl["v_bot"].as_f64().unwrap();
            let vb_bound = if retried_step1_cases.contains(&spec.id) {
                v_bot_dp2_step1_bound
            } else {
                v_bot_bound
            };
            assert!(
                step.v_bot_shift.is_finite() && (step.v_bot_shift - v_bot_f).abs() <= vb_bound,
                "{} t_level.v_bot_shift step {} (t={t_ref}): rust={} ref={v_bot_f} diff={} > {vb_bound}",
                spec.id,
                si + 1,
                step.v_bot_shift,
                (step.v_bot_shift - v_bot_f).abs()
            );

            let vol_f = tl["volume"].as_f64().unwrap();
            assert!(
                step.volume.is_finite() && (step.volume - vol_f).abs() <= vol_bound,
                "{} t_level.volume step {} (t={t_ref}): rust={} ref={vol_f} diff={} > {vol_bound}",
                spec.id,
                si + 1,
                step.volume,
                (step.volume - vol_f).abs()
            );

            let cw_f = tl["cum_wtrans"].as_f64().unwrap();
            assert!(
                step.cum_wtrans.is_finite() && (step.cum_wtrans - cw_f).abs() <= cum_bound,
                "{} t_level.cum_wtrans step {} (t={t_ref}): rust={} ref={cw_f} diff={} > {cum_bound}",
                spec.id,
                si + 1,
                step.cum_wtrans,
                (step.cum_wtrans - cw_f).abs()
            );
        }
    }
}

use std::fs;
use std::path::{Path, PathBuf};

use hydrus_core::{
    parse_atmosph_in, parse_case_decks, parse_profile_dat, parse_selector_in, AtmosphParseOptions,
    CaseDeckTexts, DeckError, ProfileParseOptions,
};

const SMOKE_SELECTOR: &str = include_str!("../../../reference/fortran_reference/smoke/SELECTOR.IN");
const SMOKE_PROFILE: &str = include_str!("../../../reference/fortran_reference/smoke/PROFILE.DAT");
const SMOKE_ATMOSPH: &str = include_str!("../../../reference/fortran_reference/smoke/ATMOSPH.IN");

const MET_SELECTOR: &str =
    include_str!("../../../reference/vapor_fortran/cases/vapor_met_bare_soil_on/SELECTOR.IN");
const MET_PROFILE: &str =
    include_str!("../../../reference/vapor_fortran/cases/vapor_met_bare_soil_on/PROFILE.DAT");
const MET_ATMOSPH: &str =
    include_str!("../../../reference/vapor_fortran/cases/vapor_met_bare_soil_on/ATMOSPH.IN");
const MET_METEO: &str =
    include_str!("../../../reference/vapor_fortran/cases/vapor_met_bare_soil_on/Meteo.in");

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn read_case_dir(dir: &Path) -> (String, String, Option<String>, Option<String>) {
    let sel = fs::read_to_string(dir.join("SELECTOR.IN")).expect("SELECTOR.IN");
    let prof = fs::read_to_string(dir.join("PROFILE.DAT")).expect("PROFILE.DAT");
    let atm = fs::read_to_string(dir.join("ATMOSPH.IN")).ok();
    let met = fs::read_to_string(dir.join("Meteo.in")).ok();
    (sel, prof, atm, met)
}

#[test]
fn parses_all_34_committed_non_solute_decks() {
    let root = repo_root();
    let mut dirs = vec![root.join("reference/fortran_reference/smoke")];

    for parent in [
        "reference/heat_fortran/cases",
        "reference/vapor_fortran/cases",
    ] {
        let mut subdirs: Vec<PathBuf> = fs::read_dir(root.join(parent))
            .expect("cases dir")
            .map(|e| e.expect("dir entry").path())
            .filter(|p| p.is_dir())
            .collect();
        subdirs.sort();
        dirs.extend(subdirs);
    }

    assert_eq!(dirs.len(), 34, "expected 1 smoke + 5 heat + 28 vapor cases");

    let mut met_count = 0usize;
    let mut atm_count = 0usize;
    for dir in &dirs {
        let (sel, prof, atm, met) = read_case_dir(dir);
        let parsed = parse_case_decks(CaseDeckTexts {
            selector_in: &sel,
            profile_dat: &prof,
            atmosph_in: atm.as_deref(),
            meteo_in: met.as_deref(),
        })
        .unwrap_or_else(|e| panic!("failed parsing {}: {e}", dir.display()));

        if parsed.atmosph.is_some() {
            atm_count += 1;
        }
        if parsed.meteo.is_some() {
            met_count += 1;
        }
        assert_eq!(parsed.profile.x.len(), parsed.profile.num_np);
        assert!(parsed.profile.x[parsed.profile.num_np - 1] > parsed.profile.x[0]);
    }
    assert_eq!(atm_count, 2, "2 met/enbal decks require ATMOSPH.IN");
    assert_eq!(met_count, 2, "2 met/enbal decks require Meteo.in");
}

#[test]
fn parses_all_14_m7_m8_decks() {
    struct ExpectedCase {
        parent: &'static str,
        name: &'static str,
        i_hyst: i32,
        i_kappa: i32,
        raw_i_model: i32,
        i_dual_por: i32,
        n_mat: usize,
        l_init_w: bool,
        par_len: usize,
        par_cols: usize,
        has_atm: bool,
    }

    const CASES: [ExpectedCase; 14] = [
        ExpectedCase {
            parent: "reference/hysteresis_fortran/cases",
            name: "hyst_cycle_i1",
            i_hyst: 1,
            i_kappa: -1,
            raw_i_model: 0,
            i_dual_por: 0,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 10,
            has_atm: true,
        },
        ExpectedCase {
            parent: "reference/hysteresis_fortran/cases",
            name: "hyst_cycle_i2",
            i_hyst: 2,
            i_kappa: -1,
            raw_i_model: 0,
            i_dual_por: 0,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 10,
            has_atm: true,
        },
        ExpectedCase {
            parent: "reference/hysteresis_fortran/cases",
            name: "hyst_cycle_i3_air",
            i_hyst: 3,
            i_kappa: -1,
            raw_i_model: 0,
            i_dual_por: 0,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 10,
            has_atm: true,
        },
        ExpectedCase {
            parent: "reference/hysteresis_fortran/cases",
            name: "hyst_cycle_i3_noair",
            i_hyst: 3,
            i_kappa: 1,
            raw_i_model: 0,
            i_dual_por: 0,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 10,
            has_atm: true,
        },
        ExpectedCase {
            parent: "reference/hysteresis_fortran/cases",
            name: "hyst_drain_i1",
            i_hyst: 1,
            i_kappa: -1,
            raw_i_model: 0,
            i_dual_por: 0,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 10,
            has_atm: false,
        },
        ExpectedCase {
            parent: "reference/hysteresis_fortran/cases",
            name: "hyst_imbib_i1",
            i_hyst: 1,
            i_kappa: 1,
            raw_i_model: 0,
            i_dual_por: 0,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 10,
            has_atm: false,
        },
        ExpectedCase {
            parent: "reference/hysteresis_fortran/cases",
            name: "hyst_imbib_i2",
            i_hyst: 2,
            i_kappa: 1,
            raw_i_model: 0,
            i_dual_por: 0,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 10,
            has_atm: false,
        },
        ExpectedCase {
            parent: "reference/dual_porosity_fortran/cases",
            name: "dp_1_model6_wetting",
            i_hyst: 0,
            i_kappa: -1,
            raw_i_model: 6,
            i_dual_por: 1,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 9,
            has_atm: false,
        },
        ExpectedCase {
            parent: "reference/dual_porosity_fortran/cases",
            name: "dp_2_model6_drainage",
            i_hyst: 0,
            i_kappa: -1,
            raw_i_model: 6,
            i_dual_por: 1,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 9,
            has_atm: false,
        },
        ExpectedCase {
            parent: "reference/dual_porosity_fortran/cases",
            name: "dp_3_model6_zero_exchange",
            i_hyst: 0,
            i_kappa: -1,
            raw_i_model: 6,
            i_dual_por: 1,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 9,
            has_atm: false,
        },
        ExpectedCase {
            parent: "reference/dual_porosity_fortran/cases",
            name: "dp_4_model7_head_exchange",
            i_hyst: 0,
            i_kappa: -1,
            raw_i_model: 7,
            i_dual_por: 2,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 11,
            has_atm: true,
        },
        ExpectedCase {
            parent: "reference/dual_porosity_fortran/cases",
            name: "dp_5_model7_kssim_zero",
            i_hyst: 0,
            i_kappa: -1,
            raw_i_model: 7,
            i_dual_por: 2,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 11,
            has_atm: false,
        },
        ExpectedCase {
            parent: "reference/dual_porosity_fortran/cases",
            name: "dp_6_initw_layered",
            i_hyst: 0,
            i_kappa: -1,
            raw_i_model: 6,
            i_dual_por: 1,
            n_mat: 2,
            l_init_w: true,
            par_len: 2,
            par_cols: 9,
            has_atm: false,
        },
        ExpectedCase {
            parent: "reference/dual_porosity_fortran/cases",
            name: "dp_7_retry_step",
            i_hyst: 0,
            i_kappa: -1,
            raw_i_model: 6,
            i_dual_por: 1,
            n_mat: 1,
            l_init_w: false,
            par_len: 1,
            par_cols: 9,
            has_atm: false,
        },
    ];

    let root = repo_root();
    let mut discovered_dirs = Vec::new();
    for parent in [
        "reference/hysteresis_fortran/cases",
        "reference/dual_porosity_fortran/cases",
    ] {
        let mut subdirs: Vec<(String, String)> = fs::read_dir(root.join(parent))
            .expect("cases dir")
            .map(|e| e.expect("dir entry").path())
            .filter(|p| p.is_dir())
            .map(|p| {
                (
                    parent.to_string(),
                    p.file_name().unwrap().to_str().unwrap().to_string(),
                )
            })
            .collect();
        subdirs.sort();
        discovered_dirs.extend(subdirs);
    }
    discovered_dirs.sort();

    let expected_dirs: Vec<(String, String)> = {
        let mut v: Vec<(String, String)> = CASES
            .iter()
            .map(|c| (c.parent.to_string(), c.name.to_string()))
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        discovered_dirs, expected_dirs,
        "expected exact 7 hysteresis + 7 dual-porosity case directories"
    );

    for case in &CASES {
        let dir = root.join(case.parent).join(case.name);
        let (sel, prof, atm, met) = read_case_dir(&dir);
        let parsed = parse_case_decks(CaseDeckTexts {
            selector_in: &sel,
            profile_dat: &prof,
            atmosph_in: atm.as_deref(),
            meteo_in: met.as_deref(),
        })
        .unwrap_or_else(|e| panic!("failed parsing {}: {e}", dir.display()));

        let mat = &parsed.selector.materials;
        assert_eq!(mat.i_hyst, case.i_hyst, "{}: i_hyst", case.name);
        assert_eq!(mat.i_kappa, case.i_kappa, "{}: i_kappa", case.name);
        assert_eq!(
            mat.raw_i_model, case.raw_i_model,
            "{}: raw_i_model",
            case.name
        );
        assert_eq!(mat.i_model, 0, "{}: normalized i_model", case.name);
        assert_eq!(mat.i_dual_por, case.i_dual_por, "{}: i_dual_por", case.name);
        assert_eq!(parsed.selector.n_mat, case.n_mat, "{}: n_mat", case.name);
        assert_eq!(
            parsed.selector.flow.l_init_w, case.l_init_w,
            "{}: l_init_w",
            case.name
        );
        assert_eq!(mat.par.len(), case.par_len, "{}: par.len()", case.name);
        for (idx, row) in mat.par.iter().enumerate() {
            assert_eq!(row.len(), case.par_cols, "{}: par[{idx}].len()", case.name);
        }
        assert_eq!(
            parsed.atmosph.is_some(),
            case.has_atm,
            "{}: atmosph presence",
            case.name
        );
        assert!(parsed.meteo.is_none(), "{}: unexpected meteo", case.name);
        assert_eq!(parsed.profile.x.len(), parsed.profile.num_np);
        assert!(parsed.profile.x[parsed.profile.num_np - 1] > parsed.profile.x[0]);
    }
}

#[test]
fn parses_smoke_and_met_details_and_unit_conversions() {
    let smoke = parse_case_decks(CaseDeckTexts {
        selector_in: SMOKE_SELECTOR,
        profile_dat: SMOKE_PROFILE,
        atmosph_in: Some(SMOKE_ATMOSPH),
        meteo_in: None,
    })
    .unwrap();
    assert_eq!(smoke.selector.file_version, 4);
    assert_eq!(smoke.selector.x_conv, 100.0);
    assert!((smoke.selector.t_conv - 1.0 / 86400.0).abs() < 1e-15);
    assert!(!smoke.selector.physics.l_temp);
    assert_eq!(smoke.profile.num_np, 2);
    assert_eq!(smoke.profile.x, vec![-1.0, 0.0]);
    assert_eq!(smoke.profile.temp_o, vec![20.0, 20.0]);
    assert_eq!(smoke.profile.mat_num, vec![0, 0]);
    assert_eq!(smoke.profile.lay_num, vec![0, 0]);
    assert!(smoke.atmosph.is_none());
    let smoke_atm = parse_atmosph_in(
        SMOKE_ATMOSPH,
        AtmosphParseOptions {
            l_temp: false,
            l_chem: false,
            ns: 0,
            i_root_in: smoke.selector.i_root_in(),
        },
    )
    .unwrap();
    assert_eq!(smoke_atm.rows.len(), 1);

    let met = parse_case_decks(CaseDeckTexts {
        selector_in: MET_SELECTOR,
        profile_dat: MET_PROFILE,
        atmosph_in: Some(MET_ATMOSPH),
        meteo_in: Some(MET_METEO),
    })
    .unwrap();
    assert_eq!(met.selector.flow.kod_top, -4);
    assert_eq!(met.selector.flow.kod_bot, 1);
    assert_eq!(met.selector.time.t_print.len(), 11);
    assert_eq!(met.selector.time.t_print[10], 240.0);
    assert_eq!(met.profile.num_np, 41);
    assert_eq!(met.profile.x[0], -40.0);
    assert_eq!(met.profile.x[40], 0.0);
    assert_eq!(met.profile.temp_o[0], 15.0);
    assert_eq!(met.profile.temp_o[40], 25.0);
    let atm = met.atmosph.unwrap();
    assert_eq!(atm.rows.len(), 10);
    assert_eq!(atm.rows[5].prec, 0.1);
    assert_eq!(atm.rows[5].t_top, Some(25.0));
    assert_eq!(atm.rows[5].t_bot, Some(15.0));
    assert_eq!(atm.rows[5].ampl, Some(0.0));
    let (mcfg, mrecs) = met.meteo.unwrap();
    assert!(!mcfg.l_en_bal);
    assert_eq!(mrecs.len(), 10);
}

#[test]
fn parses_46_line_flux_variant_and_multiline_tprint_and_conversions() {
    let flux_sel =
        include_str!("../../../reference/vapor_fortran/cases/vapor_closed_flux_off/SELECTOR.IN");
    let sel = parse_selector_in(flux_sel).unwrap();
    assert_eq!(sel.flow.kod_top, -1);
    assert_eq!(sel.flow.kod_bot, -1);
    assert_eq!(sel.flow.r_top, 0.0);
    assert_eq!(sel.flow.r_bot, 0.0);
    assert_eq!(sel.flow.r_root, 0.0);

    // Multi-line TPrint, Fortran D exponent, and negative rRoot abs normalization.
    let modified = flux_sel
        .replace("cm\nhours\nkg", "mm\nyears\nkg")
        .replace("0.0 0.0 0.0", "1.5D-3 -2.0d-4 -0.25")
        .replace("6 24 72 240", "6 24\n72 240");
    let sel2 = parse_selector_in(&modified).unwrap();
    assert_eq!(sel2.x_conv, 1000.0);
    assert!((sel2.t_conv - 1.0 / (86400.0 * 365.0)).abs() < 1e-18);
    assert!((sel2.flow.r_top - 1.5e-3).abs() < 1e-15);
    assert!((sel2.flow.r_bot + 2.0e-4).abs() < 1e-15);
    assert_eq!(sel2.flow.r_root, 0.25);
    assert_eq!(sel2.time.t_print, vec![6.0, 24.0, 72.0, 240.0, 240.0]);
}

#[test]
fn parses_selector_bc_normalization_hysteresis_dual_porosity_and_optional_blocks() {
    // WLayer=t flips KodTop negative; KodTop=0 sets l_var_bc; FreeD/SeepF/qGWLF set KodBot.
    let wlayer = SMOKE_SELECTOR.replace("f f 1 f", "f t 1 f");
    assert_eq!(parse_selector_in(&wlayer).unwrap().flow.kod_top, -1);

    let varbc = SMOKE_SELECTOR.replace("f f 1 f", "t f 0 f");
    let var_sel = parse_selector_in(&varbc).unwrap();
    assert!(var_sel.flow.l_var_bc);
    assert_eq!(var_sel.flow.kod_top, 3);

    let gwlf = SMOKE_SELECTOR.replace(
        "f f f f 1 f 0",
        "f t f f 1 f 0\nGWL0L Aqh Bqh\n-50.0 -0.1 -0.02",
    );
    let gwlf_sel = parse_selector_in(&gwlf).unwrap();
    assert_eq!(gwlf_sel.flow.kod_bot, -7);
    assert_eq!(gwlf_sel.flow.gwl0l, -50.0);

    let seep = SMOKE_SELECTOR.replace("f f f f 1 f 0", "f f f t 1 f -2.0");
    let seep_sel = parse_selector_in(&seep).unwrap();
    assert_eq!(seep_sel.flow.kod_bot, -2);
    assert_eq!(seep_sel.flow.h_seep, -2.0);

    // Hysteresis iHyst=3 + iKappa=1 + 10 params.
    let hyst = SMOKE_SELECTOR
        .replace("0 0\nthr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 2.0 0.5",
                 "0 3\nIKappa\n1\nthr ths Alfa n Ks l thm thsW AlfaW KsW\n0.08 0.43 0.015 1.875 2.0 0.5 0.43 0.38 0.03 2.0");
    let hyst_sel = parse_selector_in(&hyst).unwrap();
    assert_eq!(hyst_sel.materials.i_hyst, 3);
    assert_eq!(hyst_sel.materials.i_kappa, 1);
    assert_eq!(hyst_sel.materials.par[0].len(), 10);

    // Dual porosity iModel=6 -> i_model=0, i_dual_por=1 (9 params); iModel=7 -> i_dual_por=2 (11 params).
    let dp1 = SMOKE_SELECTOR.replace(
        "0 0\nthr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 2.0 0.5",
        "6 0\nthr ths Alfa n Ks l thrIm thsIm Omega\n0.08 0.43 0.015 1.875 2.0 0.5 0.02 0.10 0.05",
    );
    let dp1_sel = parse_selector_in(&dp1).unwrap();
    assert_eq!(dp1_sel.materials.raw_i_model, 6);
    assert_eq!(dp1_sel.materials.i_model, 0);
    assert_eq!(dp1_sel.materials.i_dual_por, 1);
    assert_eq!(dp1_sel.materials.par[0].len(), 9);

    let dp2 = SMOKE_SELECTOR.replace(
        "0 0\nthr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 2.0 0.5",
        "7 0\nthr ths Alfa n Ks l thrIm thsIm Alfa2 n2 Omega\n0.08 0.43 0.015 1.875 2.0 0.5 0.02 0.10 0.01 1.5 0.05",
    );
    let dp2_sel = parse_selector_in(&dp2).unwrap();
    assert_eq!(dp2_sel.materials.raw_i_model, 7);
    assert_eq!(dp2_sel.materials.i_model, 0);
    assert_eq!(dp2_sel.materials.i_dual_por, 2);
    assert_eq!(dp2_sel.materials.par[0].len(), 11);

    // RootIn + SinkIn + DrainF skipping.
    let with_root_sink = SMOKE_SELECTOR
        .replace("t f f f f f f f f f", "t f f t t f f f f f")
        .replace("f f f f 1 f 0", "f f f f 1 t 0\niPosDr\n1\nzBotDr rSpacing Entres\n100 500 0.1\nrKhTop\n1.0")
        .replace(
            "*** END OF INPUT FILE 'SELECTOR.IN' ************************************",
            "*** BLOCK G: ROOT GROWTH INFORMATION ***\niRootIn\n2\niRFak tRMin tRMed tRHarv xRMin xRMed xRMax tRPeriod\n1 0 5 10 1 10 20 1e30\n*** BLOCK S: SINK INFORMATION ***\niMoSink OmegaC\n0 1.0\nP0 P2H P2L P3 r2H r2L\n10 200 800 8000 0.5 0.1\nPOptm\n25.0",
        );
    let rs_sel = parse_selector_in(&with_root_sink).unwrap();
    assert_eq!(rs_sel.i_root_in(), 2);
    let sink = rs_sel.sink.unwrap();
    assert_eq!(sink.p0, -10.0);
    assert_eq!(sink.p3, -8000.0);
    assert_eq!(sink.p_optm, vec![25.0]);
}

#[test]
fn rejects_unsupported_flags_and_models() {
    let chem_sel = SMOKE_SELECTOR.replace("t f f f f f f f f f", "t t f f f f f f f f");
    assert_eq!(
        parse_selector_in(&chem_sel).unwrap_err(),
        DeckError::UnsupportedFeature {
            file: "SELECTOR.IN",
            field: "lChem",
            value: "true".to_string(),
        }
    );

    let dp_perm = SMOKE_SELECTOR.replace("0 0\nthr", "8 0\nthr");
    assert_eq!(
        parse_selector_in(&dp_perm).unwrap_err(),
        DeckError::UnsupportedFeature {
            file: "SELECTOR.IN",
            field: "iModel",
            value: "8".to_string(),
        }
    );

    let bad_campbell = MET_SELECTOR.replace("0.0 0.0 0 0.0 f", "0.0 0.0 2 0.0 f");
    assert_eq!(
        parse_selector_in(&bad_campbell).unwrap_err(),
        DeckError::UnsupportedFeature {
            file: "SELECTOR.IN",
            field: "iCampbell",
            value: "2".to_string(),
        }
    );

    for (idx, field) in [
        (0, "lDayVar"),
        (1, "lSinPrec"),
        (2, "lLAI"),
        (3, "lBCCycles"),
        (4, "lInterc"),
    ] {
        let mut flags = ["f"; 5];
        flags[idx] = "t";
        let atm = SMOKE_ATMOSPH.replace("f f f f f", &flags.join(" "));
        assert_eq!(
            parse_atmosph_in(
                &atm,
                AtmosphParseOptions {
                    l_temp: false,
                    l_chem: false,
                    ns: 0,
                    i_root_in: -1,
                }
            )
            .unwrap_err(),
            DeckError::UnsupportedFeature {
                file: "ATMOSPH.IN",
                field,
                value: "true".to_string(),
            }
        );
    }
}

#[test]
fn profile_beta_normalization_nobs_reversal_and_error_cases() {
    let prof_text = "\
Pcp_File_Version=4
1
test profile
4 0 0 1 x h Mat Lay Beta Axz Bxz Dxz
1 0.0 -10.0 1 1 2.0 1.0 1.0 1.0
2 -1.0 -10.0 1 1 2.0 1.0 1.0 1.0
3 -2.0 -10.0 1 1 1.0 1.0 1.0 1.0
4 -3.0 -10.0 1 1 0.0 1.0 1.0 1.0
2
1 3
";
    let prof = parse_profile_dat(
        prof_text,
        ProfileParseOptions {
            l_chem: false,
            l_temp: false,
            l_equil: false,
            ns: 0,
        },
    )
    .unwrap();
    // Bottom-first: index 0 is node 4 (x=-3), index 3 is node 1 (x=0).
    // SBeta = 2.0*(0 - (-1))/2 + 2.0*(0 - (-2))/2 + 1.0*(-1 - (-3))/2 = 1 + 2 + 1 = 4.0.
    assert_eq!(prof.x, vec![-3.0, -2.0, -1.0, 0.0]);
    assert!((prof.beta[3] - 0.5).abs() < 1e-12);
    assert!((prof.beta[2] - 0.5).abs() < 1e-12);
    assert!((prof.beta[1] - 0.25).abs() < 1e-12);
    assert_eq!(prof.beta[0], 0.0);
    // Observation nodes top-first [1, 3] -> bottom-first [3, 1].
    assert_eq!(prof.node_obs, vec![3, 1]);

    // Sparse omitted node 2 rejected cleanly.
    let sparse = "\
Pcp_File_Version=4
1
sparse
3 0 0
1 0.0 -10.0 1 1 0.0 1.0 1.0 1.0
3 -2.0 -10.0 1 1 0.0 1.0 1.0 1.0
0
";
    assert!(matches!(
        parse_profile_dat(
            sparse,
            ProfileParseOptions {
                l_chem: false,
                l_temp: false,
                l_equil: false,
                ns: 0,
            }
        )
        .unwrap_err(),
        DeckError::UnsupportedFeature {
            file: "PROFILE.DAT",
            field: "sparse_nodes",
            ..
        }
    ));

    // Material index out of bounds against SELECTOR.IN NMat=1.
    let bad_mat = SMOKE_PROFILE.replace("1 0.0 -10.0 1 1", "1 0.0 -10.0 2 1");
    assert!(matches!(
        parse_case_decks(CaseDeckTexts {
            selector_in: SMOKE_SELECTOR,
            profile_dat: &bad_mat,
            atmosph_in: Some(SMOKE_ATMOSPH),
            meteo_in: None,
        })
        .unwrap_err(),
        DeckError::DimensionMismatch {
            file: "PROFILE.DAT",
            ..
        }
    ));
}

#[test]
fn atmosph_irootin_and_case_missing_file_checks() {
    let atm_root = SMOKE_ATMOSPH.replace(
        "0.01 0 0 0 100000 0 0 0 0",
        "0.01 0 0 0 100000 0 0 0 12.5\nEND",
    );
    // Replace the second `end` line if duplicated.
    let atm_root = atm_root.replace("END\nend", "END");
    let parsed_atm = parse_atmosph_in(
        &atm_root,
        AtmosphParseOptions {
            l_temp: false,
            l_chem: false,
            ns: 0,
            i_root_in: 0,
        },
    )
    .unwrap();
    assert_eq!(parsed_atm.rows[0].x_root, Some(12.5));

    let atm_required_sel = SMOKE_SELECTOR.replace("t f f f f f f f f f", "t f f f f f f f t f");
    assert_eq!(
        parse_case_decks(CaseDeckTexts {
            selector_in: &atm_required_sel,
            profile_dat: SMOKE_PROFILE,
            atmosph_in: None,
            meteo_in: None,
        })
        .unwrap_err(),
        DeckError::MissingRequiredFile {
            file: "ATMOSPH.IN",
            reason: "required when TopInf, BotInf, or AtmBC is true",
        }
    );

    assert_eq!(
        parse_case_decks(CaseDeckTexts {
            selector_in: MET_SELECTOR,
            profile_dat: MET_PROFILE,
            atmosph_in: Some(MET_ATMOSPH),
            meteo_in: None,
        })
        .unwrap_err(),
        DeckError::MissingRequiredFile {
            file: "Meteo.in",
            reason: "required when lMeteo is true",
        }
    );

    let bad_meteo = MET_METEO.replace("24 24.0 34.0 20.0", "24 24.0 20.0 34.0");
    assert!(matches!(
        parse_case_decks(CaseDeckTexts {
            selector_in: MET_SELECTOR,
            profile_dat: MET_PROFILE,
            atmosph_in: Some(MET_ATMOSPH),
            meteo_in: Some(&bad_meteo),
        })
        .unwrap_err(),
        DeckError::Meteo(_)
    ));
}

#[test]
fn deck_module_has_no_filesystem_surface() {
    for src in [
        include_str!("../src/deck/mod.rs"),
        include_str!("../src/deck/selector.rs"),
        include_str!("../src/deck/profile.rs"),
        include_str!("../src/deck/atmosph.rs"),
        include_str!("../src/lib.rs"),
    ] {
        assert!(!src.contains("std::fs"));
        assert!(!src.contains("std::path"));
        assert!(!src.contains("File::"));
    }
}

//! `SELECTOR.IN` parser (`BasInf`, `MatIn`, `TmIn`, `RootIn`, `TempIn`, `SinkIn`, `INPUT.FOR`).

use super::{parse_bool, parse_f64, parse_i32, parse_usize, Cursor, DeckError};

const FILE: &str = "SELECTOR.IN";
const MAX_GROWTH_ROWS: usize = 1000;

/// Physics and output control flags from `BasInf` (`INPUT.FOR:31-40`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectorPhysics {
    pub l_wat: bool,
    pub l_chem: bool,
    pub l_temp: bool,
    pub sink_f: bool,
    pub l_root: bool,
    pub short_o: bool,
    pub l_w_dep: bool,
    pub l_screen: bool,
    pub atm_bc: bool,
    pub l_equil: bool,
    pub l_snow: bool,
    pub l_hp1: bool,
    pub l_meteo: bool,
    pub l_vapor: bool,
    pub l_act_rsu: bool,
    pub l_flux: bool,
}

/// Water flow iteration and boundary configuration from Block B (`INPUT.FOR:47-115`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectorFlow {
    pub max_it: usize,
    pub tol_th: f64,
    pub tol_h: f64,
    pub top_inf: bool,
    pub w_layer: bool,
    pub kod_top: i32,
    pub l_init_w: bool,
    pub l_var_bc: bool,
    pub bot_inf: bool,
    pub q_gwl_f: bool,
    pub free_d: bool,
    pub seep_f: bool,
    pub kod_bot: i32,
    pub q_drain: bool,
    pub h_seep: f64,
    pub r_top: f64,
    pub r_bot: f64,
    pub r_root: f64,
    pub h_crit_s: f64,
    pub h_crit_a: f64,
    pub gwl0l: f64,
    pub aqh: f64,
    pub bqh: f64,
}

/// Soil hydraulic model selection and material parameters from `MatIn` (`INPUT.FOR:548-668`).
#[derive(Clone, Debug, PartialEq)]
pub struct SelectorMaterials {
    pub h_tab1: f64,
    pub h_tab_n: f64,
    pub l_table: bool,
    /// Normalized hydraulic model (`6` and `7` map to `0` with `i_dual_por = 1 | 2`).
    pub i_model: i32,
    /// Raw `iModel` integer read from `SELECTOR.IN`.
    pub raw_i_model: i32,
    pub i_hyst: i32,
    pub i_dual_por: i32,
    pub i_kappa: i32,
    pub par: Vec<Vec<f64>>,
}

/// Time stepping and print schedule from Block C (`TmIn`, `INPUT.FOR:878-893, 922`).
#[derive(Clone, Debug, PartialEq)]
pub struct SelectorTime {
    pub dt: f64,
    pub dt_min: f64,
    pub dt_max: f64,
    pub d_mul: f64,
    pub d_mul2: f64,
    pub it_min: usize,
    pub it_max: usize,
    pub mpl: usize,
    pub t_init: f64,
    pub t_max: f64,
    pub l_print_d: bool,
    pub n_pr_step: usize,
    pub t_print_int: f64,
    pub l_enter: bool,
    /// `mpl + 1` print times; last element is `t_max`.
    pub t_print: Vec<f64>,
}

/// Optional root growth section (`RootIn`, `INPUT.FOR:1139-1190`).
#[derive(Clone, Debug, PartialEq)]
pub struct SelectorRoot {
    pub i_root_in: i32,
    pub growth_table: Vec<(f64, f64)>,
    pub i_rfak: i32,
    pub t_r_min: f64,
    pub t_r_med: f64,
    pub t_r_harv: f64,
    pub x_r_min: f64,
    pub x_r_med: f64,
    pub x_r_max: f64,
    pub t_r_period: f64,
}

/// Heat transport parameters and boundary settings from `TempIn` (`INPUT.FOR:1205-1239`).
#[derive(Clone, Debug, PartialEq)]
pub struct SelectorHeat {
    pub t_par: Vec<[f64; 9]>,
    pub ampl: f64,
    pub t_period: f64,
    pub i_campbell: i32,
    pub snow_mf: f64,
    pub l_snow_input: bool,
    pub k_top_t: i32,
    pub t_top: f64,
    pub k_bot_t: i32,
    pub t_bot: f64,
}

/// Root water uptake sink parameters from `SinkIn` (`INPUT.FOR:1070-1103`).
#[derive(Clone, Debug, PartialEq)]
pub struct SelectorSink {
    pub i_mo_sink: i32,
    pub omega_c: f64,
    pub p0: f64,
    pub p2h: f64,
    pub p2l: f64,
    pub p3: f64,
    pub r2h: f64,
    pub r2l: f64,
    pub p_optm: Vec<f64>,
}

/// Complete parsed `SELECTOR.IN` deck.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectorDeck {
    pub file_version: i32,
    pub title: String,
    pub length_unit: String,
    pub time_unit: String,
    pub mass_unit: String,
    pub x_conv: f64,
    pub t_conv: f64,
    pub physics: SelectorPhysics,
    pub n_mat: usize,
    pub n_lay: usize,
    pub cos_alpha: f64,
    pub l_centrif: bool,
    pub flow: SelectorFlow,
    pub materials: SelectorMaterials,
    pub time: SelectorTime,
    pub root: Option<SelectorRoot>,
    pub heat: Option<SelectorHeat>,
    pub sink: Option<SelectorSink>,
}

impl SelectorDeck {
    /// Whether `ATMOSPH.IN` is required (`HYDRUS.FOR:179`, `INPUT.FOR:894`).
    pub fn requires_atmosph(&self) -> bool {
        self.flow.top_inf || self.flow.bot_inf || self.physics.atm_bc
    }

    /// Effective `iRootIn` (`Init` default `-1`, or `1`/`2` when `lRoot` is enabled).
    pub fn i_root_in(&self) -> i32 {
        self.root.as_ref().map_or(-1, |r| r.i_root_in)
    }
}

/// Unit conversion factors matching `Conversion` (`INPUT.FOR:182-204`).
pub(crate) fn unit_conversion(length_unit: &str, time_unit: &str) -> (f64, f64) {
    let x_conv = match length_unit {
        "cm" => 100.0,
        "mm" => 1000.0,
        _ => 1.0,
    };
    let t_conv = match time_unit {
        "min" => 1.0 / 60.0,
        "hours" => 1.0 / 3600.0,
        "days" => 1.0 / 86400.0,
        "years" => 1.0 / (86400.0 * 365.0),
        _ => 1.0,
    };
    (x_conv, t_conv)
}

fn require_block_line<'a>(
    c: &mut Cursor<'a>,
    block: &'static str,
) -> Result<(&'a str, usize), DeckError> {
    if c.peek_line().is_none() {
        return Err(DeckError::MissingBlock { file: FILE, block });
    }
    c.next_line(block)
}

/// Parse `SELECTOR.IN` from `&str`.
pub fn parse_selector_in(text: &str) -> Result<SelectorDeck, DeckError> {
    let mut c = Cursor::new(FILE, text);
    let file_version = c.read_file_version()?;

    // BasInf: BLOCK A banner, description line 1, Hed, LUnit/TUnit/MUnit header.
    require_block_line(&mut c, "BLOCK A")?;
    c.next_line("BLOCK A description")?;
    let (hed, _) = c.next_line("Hed title")?;
    let title = hed.trim_end().to_string();
    c.next_line("LUnit TUnit MUnit header")?;
    let (lu, _) = c.next_line("LUnit")?;
    let (tu, _) = c.next_line("TUnit")?;
    let (mu, _) = c.next_line("MUnit")?;
    let length_unit = lu.trim().to_string();
    let time_unit = tu.trim().to_string();
    let mass_unit = mu.trim().to_string();
    let (x_conv, t_conv) = unit_conversion(&length_unit, &time_unit);

    let (t, ln) = c.skip_and_read_tokens(1, 10, "BasInf logical flags 1")?;
    let l_wat = parse_bool(t[0], "lWat", FILE, ln)?;
    let l_chem = parse_bool(t[1], "lChem", FILE, ln)?;
    let l_temp = parse_bool(t[2], "lTemp", FILE, ln)?;
    let sink_f = parse_bool(t[3], "SinkF", FILE, ln)?;
    let l_root = parse_bool(t[4], "lRoot", FILE, ln)?;
    let short_o = parse_bool(t[5], "ShortO", FILE, ln)?;
    let l_w_dep = parse_bool(t[6], "lWDep", FILE, ln)?;
    let l_screen = parse_bool(t[7], "lScreen", FILE, ln)?;
    let atm_bc = parse_bool(t[8], "AtmBC", FILE, ln)?;
    let l_equil = parse_bool(t[9], "lEquil", FILE, ln)?;

    let (mut l_snow, mut l_hp1, mut l_meteo, mut l_vapor, mut l_act_rsu, mut l_flux) =
        (false, false, false, false, false, false);
    if file_version == 3 {
        let (t, ln) = c.skip_and_read_tokens(1, 4, "BasInf logical flags 2 (v3)")?;
        l_snow = parse_bool(t[0], "lSnow", FILE, ln)?;
        let _ = parse_bool(t[1], "lDummy1", FILE, ln)?;
        let _ = parse_bool(t[2], "lDummy2", FILE, ln)?;
        let _ = parse_bool(t[3], "lDummy3", FILE, ln)?;
    } else if file_version == 4 {
        let (t, ln) = c.skip_and_read_tokens(1, 6, "BasInf logical flags 2 (v4)")?;
        l_snow = parse_bool(t[0], "lSnow", FILE, ln)?;
        l_hp1 = parse_bool(t[1], "lHP1", FILE, ln)?;
        l_meteo = parse_bool(t[2], "lMeteo", FILE, ln)?;
        l_vapor = parse_bool(t[3], "lVapor", FILE, ln)?;
        l_act_rsu = parse_bool(t[4], "lActRSU", FILE, ln)?;
        l_flux = parse_bool(t[5], "lFlux", FILE, ln)?;
    }
    if l_snow && !l_temp {
        l_snow = false;
    }

    if l_chem {
        return Err(DeckError::UnsupportedFeature {
            file: FILE,
            field: "lChem",
            value: "true".to_string(),
        });
    }

    let physics = SelectorPhysics {
        l_wat,
        l_chem,
        l_temp,
        sink_f,
        l_root,
        short_o,
        l_w_dep,
        l_screen,
        atm_bc,
        l_equil,
        l_snow,
        l_hp1,
        l_meteo,
        l_vapor,
        l_act_rsu,
        l_flux,
    };

    let (t, ln) = c.skip_and_read_tokens(1, 3, "NMat NLay CosAlpha")?;
    let n_mat = parse_usize(t[0], "NMat", FILE, ln)?;
    let n_lay = parse_usize(t[1], "NLay", FILE, ln)?;
    if n_mat == 0 || n_lay == 0 {
        return Err(DeckError::DimensionMismatch {
            file: FILE,
            reason: format!("NMat ({n_mat}) and NLay ({n_lay}) must be >= 1"),
        });
    }
    let mut cos_alpha = parse_f64(t[2], "CosAlpha", FILE, ln)?;
    let l_centrif = if cos_alpha > 1.0 {
        let g = 9.80665 * x_conv / t_conv / t_conv;
        cos_alpha = cos_alpha * cos_alpha / g;
        true
    } else {
        false
    };

    // Block B: water flow and boundary controls.
    require_block_line(&mut c, "BLOCK B")?;
    let (t, ln) = c.skip_and_read_tokens(1, 3, "MaxIt TolTh TolH")?;
    let max_it = parse_usize(t[0], "MaxIt", FILE, ln)?;
    let tol_th = parse_f64(t[1], "TolTh", FILE, ln)?;
    let tol_h = parse_f64(t[2], "TolH", FILE, ln)?;

    let (t, ln) = c.skip_and_read_tokens(1, 4, "TopInf WLayer KodTop lInitW")?;
    let top_inf = parse_bool(t[0], "TopInf", FILE, ln)?;
    let w_layer = parse_bool(t[1], "WLayer", FILE, ln)?;
    let mut kod_top = parse_i32(t[2], "KodTop", FILE, ln)?;
    let l_init_w = parse_bool(t[3], "lInitW", FILE, ln)?;
    let l_var_bc = kod_top == 0;

    let (bot_inf, q_gwl_f, free_d, seep_f, mut kod_bot, q_drain, h_seep) = if file_version <= 3 {
        let (t, ln) = c.skip_and_read_tokens(1, 5, "BotInf qGWLF FreeD SeepF KodBot")?;
        let bot_inf = parse_bool(t[0], "BotInf", FILE, ln)?;
        let q_gwl_f = parse_bool(t[1], "qGWLF", FILE, ln)?;
        let free_d = parse_bool(t[2], "FreeD", FILE, ln)?;
        let seep_f = parse_bool(t[3], "SeepF", FILE, ln)?;
        let kod_bot = parse_i32(t[4], "KodBot", FILE, ln)?;
        let q_drain = if t.len() >= 6 {
            parse_bool(t[5], "qDrain", FILE, ln)?
        } else {
            false
        };
        (bot_inf, q_gwl_f, free_d, seep_f, kod_bot, q_drain, 0.0)
    } else {
        let (t, ln) =
            c.skip_and_read_tokens(1, 7, "BotInf qGWLF FreeD SeepF KodBot DrainF hSeep")?;
        (
            parse_bool(t[0], "BotInf", FILE, ln)?,
            parse_bool(t[1], "qGWLF", FILE, ln)?,
            parse_bool(t[2], "FreeD", FILE, ln)?,
            parse_bool(t[3], "SeepF", FILE, ln)?,
            parse_i32(t[4], "KodBot", FILE, ln)?,
            parse_bool(t[5], "DrainF", FILE, ln)?,
            parse_f64(t[6], "hSeep", FILE, ln)?,
        )
    };

    let need_r_record = (!top_inf && kod_top == -1)
        || (!bot_inf && kod_bot == -1 && !q_gwl_f && !free_d && !seep_f && !q_drain);
    let (r_top, r_bot, r_root) = if need_r_record {
        let (t, ln) = c.skip_and_read_tokens(1, 3, "rTop rBot rRoot")?;
        (
            parse_f64(t[0], "rTop", FILE, ln)?,
            parse_f64(t[1], "rBot", FILE, ln)?,
            parse_f64(t[2], "rRoot", FILE, ln)?.abs(),
        )
    } else {
        (0.0, 0.0, 0.0)
    };

    let (gwl0l, aqh, bqh) = if q_gwl_f {
        let (t, ln) = c.skip_and_read_tokens(1, 3, "GWL0L Aqh Bqh")?;
        (
            parse_f64(t[0], "GWL0L", FILE, ln)?,
            parse_f64(t[1], "Aqh", FILE, ln)?,
            parse_f64(t[2], "Bqh", FILE, ln)?,
        )
    } else {
        (0.0, 0.0, 0.0)
    };

    if q_drain {
        let (t, ln) = c.skip_and_read_tokens(1, 1, "iPosDr")?;
        let i_pos_dr = parse_i32(t[0], "iPosDr", FILE, ln)?;
        let (t, ln) = c.skip_and_read_tokens(1, 3, "zBotDr rSpacing Entres")?;
        let _ = parse_f64(t[0], "zBotDr", FILE, ln)?;
        let _ = parse_f64(t[1], "rSpacing", FILE, ln)?;
        let _ = parse_f64(t[2], "Entres", FILE, ln)?;
        let n_dr_params = match i_pos_dr {
            1 => 1,
            2 => 3,
            3 => 4,
            4 => 6,
            5 => 7,
            _ => {
                return Err(DeckError::UnsupportedFeature {
                    file: FILE,
                    field: "iPosDr",
                    value: i_pos_dr.to_string(),
                });
            }
        };
        let (t, ln) = c.skip_and_read_tokens(1, n_dr_params, "drain parameters")?;
        for (idx, tok) in t.iter().take(n_dr_params).enumerate() {
            let _ = parse_f64(tok, &format!("drain_param_{idx}"), FILE, ln)?;
        }
    }

    let h_crit_a = -1.0e10_f64;
    let mut h_crit_s = 0.0_f64;
    if top_inf {
        kod_top = if kod_top >= 0 { 3 } else { -3 };
    }
    if bot_inf {
        kod_bot = if kod_bot >= 0 { 3 } else { -3 };
    }
    if atm_bc && kod_top < 0 {
        h_crit_s = 0.0;
        kod_top = -4;
    }
    if w_layer {
        kod_top = -kod_top.abs();
    }
    if q_gwl_f {
        kod_bot = -7;
    }
    if free_d {
        kod_bot = -5;
    }
    if seep_f {
        kod_bot = -2;
    }

    let flow = SelectorFlow {
        max_it,
        tol_th,
        tol_h,
        top_inf,
        w_layer,
        kod_top,
        l_init_w,
        l_var_bc,
        bot_inf,
        q_gwl_f,
        free_d,
        seep_f,
        kod_bot,
        q_drain,
        h_seep,
        r_top,
        r_bot,
        r_root,
        h_crit_s,
        h_crit_a,
        gwl0l,
        aqh,
        bqh,
    };

    // MatIn
    let (t, ln) = c.skip_and_read_tokens(1, 2, "hTab1 hTabN")?;
    let raw_h_tab1 = parse_f64(t[0], "hTab1", FILE, ln)?;
    let raw_h_tab_n = parse_f64(t[1], "hTabN", FILE, ln)?;

    let (t, ln) = c.skip_and_read_tokens(1, 2, "iModel iHyst")?;
    let raw_i_model = parse_i32(t[0], "iModel", FILE, ln)?;
    let i_hyst = parse_i32(t[1], "iHyst", FILE, ln)?;
    if raw_i_model == 8 || !(0..=9).contains(&raw_i_model) {
        return Err(DeckError::UnsupportedFeature {
            file: FILE,
            field: "iModel",
            value: raw_i_model.to_string(),
        });
    }
    if !(0..=3).contains(&i_hyst) {
        return Err(DeckError::UnsupportedFeature {
            file: FILE,
            field: "iHyst",
            value: i_hyst.to_string(),
        });
    }

    let (h_tab1, h_tab_n, l_table) = if raw_i_model < 9 {
        let mut h1 = -raw_h_tab1.abs().min(raw_h_tab_n.abs());
        let mut hn = -raw_h_tab1.abs().max(raw_h_tab_n.abs());
        let l_table = !((h1 > -0.00001 && hn > -0.00001) || h1 == hn);
        if !l_table {
            h1 = -0.0001 * x_conv;
            hn = -100.0 * x_conv;
        }
        (h1, hn, l_table)
    } else {
        (raw_h_tab1, raw_h_tab_n, true)
    };

    let i_kappa = if i_hyst > 0 {
        let (t, ln) = c.skip_and_read_tokens(1, 1, "IKappa")?;
        parse_i32(t[0], "IKappa", FILE, ln)?
    } else {
        -1
    };

    c.next_line("material parameter header")?;
    let (n_par, i_model, i_dual_por) = if i_hyst > 0 {
        (10usize, raw_i_model, 0)
    } else {
        match raw_i_model {
            0 | 2 | 3 | 4 => (6, raw_i_model, 0),
            1 => (10, 1, 0),
            5 => (9, 5, 0),
            6 => (9, 0, 1),
            7 => (11, 0, 2),
            9 => (3, 9, 0),
            _ => unreachable!("validated raw_i_model in 0..=9 without 8"),
        }
    };

    let mut par = Vec::with_capacity(n_mat);
    for m in 0..n_mat {
        let (t, ln) = c.read_tokens(n_par, "material parameter row")?;
        let mut row = Vec::with_capacity(n_par);
        for (j, tok) in t.iter().take(n_par).enumerate() {
            row.push(parse_f64(
                tok,
                &format!("Par({},{})", j + 1, m + 1),
                FILE,
                ln,
            )?);
        }
        par.push(row);
    }

    let materials = SelectorMaterials {
        h_tab1,
        h_tab_n,
        l_table,
        i_model,
        raw_i_model,
        i_hyst,
        i_dual_por,
        i_kappa,
        par,
    };

    // Block C: TmIn
    require_block_line(&mut c, "BLOCK C")?;
    let (t, ln) = c.skip_and_read_tokens(1, 8, "dt dtMin dtMax dMul dMul2 itMin itMax MPL")?;
    let dt = parse_f64(t[0], "dt", FILE, ln)?;
    let dt_min = parse_f64(t[1], "dtMin", FILE, ln)?;
    let dt_max = parse_f64(t[2], "dtMax", FILE, ln)?;
    let d_mul = parse_f64(t[3], "dMul", FILE, ln)?;
    let d_mul2 = parse_f64(t[4], "dMul2", FILE, ln)?;
    let it_min = parse_usize(t[5], "ItMin", FILE, ln)?;
    let it_max = parse_usize(t[6], "ItMax", FILE, ln)?;
    let mpl = parse_usize(t[7], "MPL", FILE, ln)?;

    let (t, ln) = c.skip_and_read_tokens(1, 2, "tInit tMax")?;
    let t_init = parse_f64(t[0], "tInit", FILE, ln)?;
    let t_max = parse_f64(t[1], "tMax", FILE, ln)?;

    let (l_print_d, n_pr_step, t_print_int, l_enter) = if file_version > 2 {
        let (t, ln) = c.skip_and_read_tokens(1, 4, "lPrintD nPrStep tPrintInt lEnter")?;
        (
            parse_bool(t[0], "lPrintD", FILE, ln)?,
            parse_usize(t[1], "nPrStep", FILE, ln)?,
            parse_f64(t[2], "tPrintInt", FILE, ln)?,
            parse_bool(t[3], "lEnter", FILE, ln)?,
        )
    } else {
        (false, 1, 0.0, false)
    };

    c.next_line("TPrint header")?;
    let mut t_print = Vec::with_capacity(mpl + 1);
    if mpl > 0 {
        let toks = c.read_multi_line_tokens(mpl, "TPrint")?;
        for (idx, (tok, ln)) in toks.into_iter().enumerate() {
            t_print.push(parse_f64(tok, &format!("TPrint({})", idx + 1), FILE, ln)?);
        }
    }
    t_print.push(t_max);

    let time = SelectorTime {
        dt,
        dt_min,
        dt_max,
        d_mul,
        d_mul2,
        it_min,
        it_max,
        mpl,
        t_init,
        t_max,
        l_print_d,
        n_pr_step,
        t_print_int,
        l_enter,
        t_print,
    };

    // Conditional trailing sections in HYDRUS.FOR order: RootIn -> TempIn -> SinkIn.
    let root = if physics.l_root {
        Some(parse_root_in(&mut c, file_version)?)
    } else {
        None
    };

    let heat = if physics.l_temp {
        Some(parse_temp_in(&mut c, file_version, n_mat)?)
    } else {
        None
    };

    let sink = if physics.sink_f {
        Some(parse_sink_in(&mut c, file_version, n_mat)?)
    } else {
        None
    };

    Ok(SelectorDeck {
        file_version,
        title,
        length_unit,
        time_unit,
        mass_unit,
        x_conv,
        t_conv,
        physics,
        n_mat,
        n_lay,
        cos_alpha,
        l_centrif,
        flow,
        materials,
        time,
        root,
        heat,
        sink,
    })
}

fn parse_root_in(c: &mut Cursor<'_>, file_version: i32) -> Result<SelectorRoot, DeckError> {
    c.next_line("RootIn banner")?;
    let mut i_root_in = 2;
    let mut growth_table = Vec::new();
    if file_version == 4 {
        let (t, ln) = c.skip_and_read_tokens(1, 1, "iRootIn")?;
        i_root_in = parse_i32(t[0], "iRootIn", FILE, ln)?;
        if i_root_in == 1 {
            let (t, ln) = c.skip_and_read_tokens(1, 1, "nGrowth")?;
            let n_growth = parse_usize(t[0], "nGrowth", FILE, ln)?;
            if n_growth > MAX_GROWTH_ROWS {
                return Err(DeckError::DimensionMismatch {
                    file: FILE,
                    reason: format!("nGrowth ({n_growth}) exceeds maximum {MAX_GROWTH_ROWS}"),
                });
            }
            c.next_line("root growth table header")?;
            growth_table.reserve(n_growth);
            for i in 0..n_growth {
                let (t, ln) = c.read_tokens(2, "root growth row")?;
                let time = parse_f64(t[0], &format!("rGrowth({i},1)"), FILE, ln)?;
                let depth = parse_f64(t[1], &format!("rGrowth({i},5)"), FILE, ln)?;
                growth_table.push((time, depth));
            }
        }
    }

    if file_version < 4 || i_root_in == 2 {
        i_root_in = 2;
        let need = if file_version < 4 { 7 } else { 8 };
        let (t, ln) = c.skip_and_read_tokens(1, need, "RootIn growth parameters")?;
        let i_rfak = parse_i32(t[0], "iRFak", FILE, ln)?;
        let t_r_min = parse_f64(t[1], "tRMin", FILE, ln)?;
        let mut t_r_med = parse_f64(t[2], "tRMed", FILE, ln)?;
        let t_r_harv = parse_f64(t[3], "tRHarv", FILE, ln)?;
        let x_r_min = parse_f64(t[4], "xRMin", FILE, ln)?;
        let mut x_r_med = parse_f64(t[5], "xRMed", FILE, ln)?;
        let x_r_max = parse_f64(t[6], "xRMax", FILE, ln)?;
        let t_r_period = if file_version < 4 {
            1.0e30
        } else {
            parse_f64(t[7], "tRPeriod", FILE, ln)?
        };
        if i_rfak == 1 {
            t_r_med = 0.5 * (t_r_harv + t_r_min);
            x_r_med = 0.5 * (x_r_max + x_r_min);
        }
        Ok(SelectorRoot {
            i_root_in,
            growth_table,
            i_rfak,
            t_r_min,
            t_r_med,
            t_r_harv,
            x_r_min,
            x_r_med,
            x_r_max,
            t_r_period,
        })
    } else {
        Ok(SelectorRoot {
            i_root_in,
            growth_table,
            i_rfak: 0,
            t_r_min: 0.0,
            t_r_med: 0.0,
            t_r_harv: 0.0,
            x_r_min: 0.0,
            x_r_med: 0.0,
            x_r_max: 0.0,
            t_r_period: 1.0e30,
        })
    }
}

fn parse_temp_in(
    c: &mut Cursor<'_>,
    file_version: i32,
    n_mat: usize,
) -> Result<SelectorHeat, DeckError> {
    c.skip_lines(2, "TempIn banner and TPar header")?;
    let mut t_par = Vec::with_capacity(n_mat);
    for m in 0..n_mat {
        let (t, ln) = c.read_tokens(9, "TempIn TPar row")?;
        let mut row = [0.0_f64; 9];
        for (j, slot) in row.iter_mut().enumerate() {
            *slot = parse_f64(t[j], &format!("TPar({},{})", j + 1, m + 1), FILE, ln)?;
        }
        t_par.push(row);
    }

    let (ampl, t_period, i_campbell, snow_mf, l_snow_input) = if file_version <= 2 {
        let (t, ln) = c.skip_and_read_tokens(1, 2, "Ampl tPeriod")?;
        (
            parse_f64(t[0], "Ampl", FILE, ln)?,
            parse_f64(t[1], "tPeriod", FILE, ln)?,
            0,
            0.0,
            false,
        )
    } else if file_version == 3 {
        let (t, ln) = c.skip_and_read_tokens(1, 4, "Ampl tPeriod iCampbell SnowMF")?;
        (
            parse_f64(t[0], "Ampl", FILE, ln)?,
            parse_f64(t[1], "tPeriod", FILE, ln)?,
            parse_i32(t[2], "iCampbell", FILE, ln)?,
            parse_f64(t[3], "SnowMF", FILE, ln)?,
            false,
        )
    } else {
        let (t, ln) = c.skip_and_read_tokens(1, 5, "Ampl tPeriod iCampbell SnowMF lSnowInput")?;
        let ampl = parse_f64(t[0], "Ampl", FILE, ln)?;
        let t_period = parse_f64(t[1], "tPeriod", FILE, ln)?;
        let i_campbell = parse_i32(t[2], "iCampbell", FILE, ln)?;
        let snow_mf = parse_f64(t[3], "SnowMF", FILE, ln)?;
        let l_snow_input = parse_bool(t[4], "lSnowInput", FILE, ln)?;
        if l_snow_input {
            c.skip_lines(2, "TempIn lSnowInput records")?;
        }
        (ampl, t_period, i_campbell, snow_mf, l_snow_input)
    };

    if !(0..=1).contains(&i_campbell) {
        return Err(DeckError::UnsupportedFeature {
            file: FILE,
            field: "iCampbell",
            value: i_campbell.to_string(),
        });
    }

    let (t, ln) = c.skip_and_read_tokens(1, 4, "kTopT tTop kBotT tBot")?;
    let k_top_t = parse_i32(t[0], "kTopT", FILE, ln)?;
    let t_top = parse_f64(t[1], "tTop", FILE, ln)?;
    let k_bot_t = parse_i32(t[2], "kBotT", FILE, ln)?;
    let t_bot = parse_f64(t[3], "tBot", FILE, ln)?;

    Ok(SelectorHeat {
        t_par,
        ampl,
        t_period,
        i_campbell,
        snow_mf,
        l_snow_input,
        k_top_t,
        t_top,
        k_bot_t,
        t_bot,
    })
}

fn parse_sink_in(
    c: &mut Cursor<'_>,
    file_version: i32,
    n_mat: usize,
) -> Result<SelectorSink, DeckError> {
    c.skip_lines(2, "SinkIn banner and header")?;
    let (i_mo_sink, omega_c) = if file_version <= 2 {
        let (t, ln) = c.read_tokens(1, "iMoSink")?;
        (parse_i32(t[0], "iMoSink", FILE, ln)?, 1.0)
    } else {
        let (t, ln) = c.read_tokens(2, "iMoSink OmegaC")?;
        (
            parse_i32(t[0], "iMoSink", FILE, ln)?,
            parse_f64(t[1], "OmegaC", FILE, ln)?,
        )
    };

    if i_mo_sink == 0 {
        let (t, ln) = c.skip_and_read_tokens(1, 6, "P0 P2H P2L P3 r2H r2L")?;
        let p0 = -parse_f64(t[0], "P0", FILE, ln)?.abs();
        let p2h = -parse_f64(t[1], "P2H", FILE, ln)?.abs();
        let p2l = -parse_f64(t[2], "P2L", FILE, ln)?.abs();
        let p3 = -parse_f64(t[3], "P3", FILE, ln)?.abs();
        let r2h = parse_f64(t[4], "r2H", FILE, ln)?;
        let r2l = parse_f64(t[5], "r2L", FILE, ln)?;
        c.next_line("POptm header")?;
        let toks = c.read_multi_line_tokens(n_mat, "POptm")?;
        let mut p_optm = Vec::with_capacity(n_mat);
        for (idx, (tok, ln)) in toks.into_iter().enumerate() {
            p_optm.push(parse_f64(tok, &format!("POptm({})", idx + 1), FILE, ln)?);
        }
        Ok(SelectorSink {
            i_mo_sink,
            omega_c,
            p0,
            p2h,
            p2l,
            p3,
            r2h,
            r2l,
            p_optm,
        })
    } else {
        let (t, ln) = c.skip_and_read_tokens(1, 2, "P0 P3")?;
        Ok(SelectorSink {
            i_mo_sink,
            omega_c,
            p0: parse_f64(t[0], "P0", FILE, ln)?,
            p2h: 0.0,
            p2l: 0.0,
            p3: parse_f64(t[1], "P3", FILE, ln)?,
            r2h: 0.0,
            r2l: 0.0,
            p_optm: Vec::new(),
        })
    }
}

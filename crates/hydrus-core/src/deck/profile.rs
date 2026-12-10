//! `PROFILE.DAT` parser (`NodInf`, `INPUT.FOR:208-365`).
//!
//! Legacy `PROFILE.DAT` stores nodes top-first (`n = 1` at the surface, `n = NumNP` at the bottom).
//! [`parse_profile_dat`] reverses node arrays and observation node indices into **bottom-first**
//! order (`0` = deepest node, `num_np - 1` = surface node) matching `Mesh1D` and `WaterState`.

use super::{parse_f64, parse_i32, parse_usize, Cursor, DeckError};

const FILE: &str = "PROFILE.DAT";

/// Parsing options derived from `SELECTOR.IN` physics flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileParseOptions {
    pub l_chem: bool,
    pub l_temp: bool,
    pub l_equil: bool,
    pub ns: usize,
}

/// Parsed `PROFILE.DAT` in bottom-first node order (`0` = bottom, `num_np - 1` = surface).
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileDeck {
    pub file_version: i32,
    pub num_np: usize,
    pub ns: usize,
    pub x: Vec<f64>,
    pub h_old: Vec<f64>,
    /// 0-based material indices.
    pub mat_num: Vec<usize>,
    /// 0-based layer indices.
    pub lay_num: Vec<usize>,
    pub beta: Vec<f64>,
    pub ah: Vec<f64>,
    pub ak: Vec<f64>,
    pub ath: Vec<f64>,
    pub temp_o: Vec<f64>,
    pub n_obs: usize,
    /// 0-based bottom-first observation node indices.
    pub node_obs: Vec<usize>,
}

/// Parse `PROFILE.DAT` from `&str`.
pub fn parse_profile_dat(
    text: &str,
    options: ProfileParseOptions,
) -> Result<ProfileDeck, DeckError> {
    if options.l_chem || options.ns > 0 {
        return Err(DeckError::UnsupportedFeature {
            file: FILE,
            field: "lChem",
            value: "true".to_string(),
        });
    }

    let mut c = Cursor::new(FILE, text);
    let file_version = c.read_file_version()?;

    let (t, ln) = c.read_tokens(1, "header line count")?;
    let n_headers = parse_usize(t[0], "n_headers", FILE, ln)?;
    c.skip_lines(n_headers, "PROFILE.DAT title headers")?;

    let (t, ln) = c.read_tokens(3, "NumNP ii NS")?;
    let num_np = parse_usize(t[0], "NumNP", FILE, ln)?;
    let _ii = parse_i32(t[1], "ii", FILE, ln)?;
    let ns = parse_usize(t[2], "NS", FILE, ln)?;
    if num_np == 0 {
        return Err(DeckError::DimensionMismatch {
            file: FILE,
            reason: "NumNP must be >= 1".to_string(),
        });
    }

    let mut x = vec![0.0_f64; num_np];
    let mut h_old = vec![0.0_f64; num_np];
    let mut mat_num = vec![0_usize; num_np];
    let mut lay_num = vec![0_usize; num_np];
    let mut beta = vec![0.0_f64; num_np];
    let mut ah = vec![0.0_f64; num_np];
    let mut ak = vec![0.0_f64; num_np];
    let mut ath = vec![0.0_f64; num_np];
    let mut temp_o = vec![20.0_f64; num_np];

    let min_cols = if options.l_temp { 10 } else { 9 };
    for row_idx in 0..num_np {
        let expected_orig_n = row_idx + 1;
        let (t, ln) = c.read_tokens(min_cols, "profile node row")?;
        let orig_n = parse_usize(t[0], "n", FILE, ln)?;
        if orig_n > expected_orig_n && orig_n <= num_np {
            return Err(DeckError::UnsupportedFeature {
                file: FILE,
                field: "sparse_nodes",
                value: format!("omitted node(s) before {orig_n}"),
            });
        }
        if orig_n != expected_orig_n {
            return Err(DeckError::InvalidSyntax {
                file: FILE,
                line: ln,
                reason: format!("expected node {expected_orig_n}, found {orig_n}"),
            });
        }

        let idx = num_np - orig_n;
        x[idx] = parse_f64(t[1], "x", FILE, ln)?;
        h_old[idx] = parse_f64(t[2], "h", FILE, ln)?;
        let mat_1b = parse_usize(t[3], "Mat", FILE, ln)?;
        let lay_1b = parse_usize(t[4], "Lay", FILE, ln)?;
        if mat_1b == 0 || lay_1b == 0 {
            return Err(DeckError::InvalidSyntax {
                file: FILE,
                line: ln,
                reason: format!("1-based Mat ({mat_1b}) and Lay ({lay_1b}) must be >= 1"),
            });
        }
        mat_num[idx] = mat_1b - 1;
        lay_num[idx] = lay_1b - 1;
        beta[idx] = parse_f64(t[5], "Beta", FILE, ln)?;
        ah[idx] = parse_f64(t[6], "Axz", FILE, ln)?;
        ak[idx] = parse_f64(t[7], "Bxz", FILE, ln)?;
        ath[idx] = parse_f64(t[8], "Dxz", FILE, ln)?;
        if options.l_temp {
            temp_o[idx] = parse_f64(t[9], "Temp", FILE, ln)?;
        }
    }

    // Root uptake trapezoidal normalization (`INPUT.FOR:312-323`).
    if num_np >= 2 {
        let mut s_beta = 0.0_f64;
        if beta[num_np - 1] > 0.0 {
            s_beta = beta[num_np - 1] * (x[num_np - 1] - x[num_np - 2]) / 2.0;
        }
        for i in 1..(num_np - 1) {
            if beta[i] > 0.0 {
                s_beta += beta[i] * (x[i + 1] - x[i - 1]) / 2.0;
            }
        }
        for b in beta.iter_mut().skip(1) {
            if s_beta > 0.0 {
                *b /= s_beta;
            } else {
                *b = 0.0;
            }
        }
    }

    let (t, ln) = c.read_tokens(1, "NObs")?;
    let n_obs = parse_usize(t[0], "NObs", FILE, ln)?;
    let mut node_obs = Vec::with_capacity(n_obs);
    if n_obs > 0 {
        let toks = c.read_multi_line_tokens(n_obs, "observation nodes")?;
        for (idx, (tok, ln)) in toks.into_iter().enumerate() {
            let node_1b = parse_usize(tok, &format!("Node({})", idx + 1), FILE, ln)?;
            if node_1b == 0 || node_1b > num_np {
                return Err(DeckError::DimensionMismatch {
                    file: FILE,
                    reason: format!("observation node {node_1b} out of range 1..={num_np}"),
                });
            }
            node_obs.push(num_np - node_1b);
        }
    }

    Ok(ProfileDeck {
        file_version,
        num_np,
        ns,
        x,
        h_old,
        mat_num,
        lay_num,
        beta,
        ah,
        ak,
        ath,
        temp_o,
        n_obs,
        node_obs,
    })
}

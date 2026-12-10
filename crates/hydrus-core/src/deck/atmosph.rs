//! `ATMOSPH.IN` parser (`TmIn` header `INPUT.FOR:894-919` and `SetBC` records `TIME.FOR:59-100`).

use super::{parse_bool, parse_f64, parse_usize, tokens, Cursor, DeckError};

const FILE: &str = "ATMOSPH.IN";

/// Parsing options derived from `SELECTOR.IN`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtmosphParseOptions {
    pub l_temp: bool,
    pub l_chem: bool,
    pub ns: usize,
    pub i_root_in: i32,
}

/// One atmospheric boundary record from `ATMOSPH.IN` (raw parsed values).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtmosphRow {
    pub t_atm: f64,
    pub prec: f64,
    pub r_soil: f64,
    pub r_root: f64,
    pub h_crit_a: f64,
    pub r_b: f64,
    pub h_b: f64,
    pub h_t: f64,
    pub t_top: Option<f64>,
    pub t_bot: Option<f64>,
    pub ampl: Option<f64>,
    pub x_root: Option<f64>,
}

/// Parsed `ATMOSPH.IN` deck.
#[derive(Clone, Debug, PartialEq)]
pub struct AtmosphDeck {
    pub file_version: i32,
    pub max_al: usize,
    pub l_day_var: bool,
    pub l_sin_prec: bool,
    pub l_lai: bool,
    pub l_bc_cycles: bool,
    pub l_interc: bool,
    pub r_extinct: Option<f64>,
    pub n_cycles: Option<usize>,
    pub a_interc: Option<f64>,
    pub h_crit_s: f64,
    pub rows: Vec<AtmosphRow>,
}

/// Parse `ATMOSPH.IN` from `&str`.
pub fn parse_atmosph_in(
    text: &str,
    options: AtmosphParseOptions,
) -> Result<AtmosphDeck, DeckError> {
    if options.l_chem || options.ns > 0 {
        return Err(DeckError::UnsupportedFeature {
            file: FILE,
            field: "lChem",
            value: "true".to_string(),
        });
    }

    let mut c = Cursor::new(FILE, text);
    let file_version = c.read_file_version()?;

    if c.peek_line().is_none() {
        return Err(DeckError::MissingBlock {
            file: FILE,
            block: "BLOCK I",
        });
    }
    let (t, ln) = c.skip_and_read_tokens(2, 1, "MaxAL")?;
    let max_al = parse_usize(t[0], "MaxAL", FILE, ln)?;

    let (l_day_var, l_sin_prec, l_lai, l_bc_cycles, l_interc) = if file_version == 4 {
        let (t, ln) = c.skip_and_read_tokens(1, 5, "lDayVar lSinPrec lLAI lBCCycles lInterc")?;
        let l_day_var = parse_bool(t[0], "lDayVar", FILE, ln)?;
        let l_sin_prec = parse_bool(t[1], "lSinPrec", FILE, ln)?;
        let l_lai = parse_bool(t[2], "lLAI", FILE, ln)?;
        let l_bc_cycles = parse_bool(t[3], "lBCCycles", FILE, ln)?;
        let l_interc = parse_bool(t[4], "lInterc", FILE, ln)?;
        for (field, flag) in [
            ("lDayVar", l_day_var),
            ("lSinPrec", l_sin_prec),
            ("lLAI", l_lai),
            ("lBCCycles", l_bc_cycles),
            ("lInterc", l_interc),
        ] {
            if flag {
                return Err(DeckError::UnsupportedFeature {
                    file: FILE,
                    field,
                    value: "true".to_string(),
                });
            }
        }
        (l_day_var, l_sin_prec, l_lai, l_bc_cycles, l_interc)
    } else {
        (false, false, false, false, false)
    };

    let (t, ln) = c.skip_and_read_tokens(1, 1, "hCritS")?;
    let h_crit_s = parse_f64(t[0], "hCritS", FILE, ln)?;

    c.next_line("ATMOSPH.IN record column header")?;

    let base_cols = if options.l_temp { 11 } else { 8 };
    let need_cols = base_cols + usize::from(options.i_root_in == 0);
    let mut rows = Vec::new();
    let mut terminated = false;

    while let Some(line) = c.peek_line() {
        if line.trim_start().to_ascii_lowercase().starts_with("end") {
            let _ = c.next_line("end")?;
            terminated = true;
            break;
        }
        let (_, ln) = c.next_line("atmospheric record")?;
        let t = tokens(line);
        if t.len() < need_cols {
            return Err(DeckError::InvalidSyntax {
                file: FILE,
                line: ln,
                reason: format!(
                    "atmospheric record: expected at least {need_cols} values, found {}",
                    t.len()
                ),
            });
        }

        let t_atm = parse_f64(t[0], "tAtm", FILE, ln)?;
        let prec = parse_f64(t[1], "Prec", FILE, ln)?;
        let r_soil = parse_f64(t[2], "rSoil", FILE, ln)?;
        let r_root = parse_f64(t[3], "rRoot", FILE, ln)?;
        let h_crit_a = parse_f64(t[4], "hCritA", FILE, ln)?;
        let r_b = parse_f64(t[5], "rB", FILE, ln)?;
        let h_b = parse_f64(t[6], "hB", FILE, ln)?;
        let h_t = parse_f64(t[7], "hT", FILE, ln)?;
        let (t_top, t_bot, ampl) = if options.l_temp {
            (
                Some(parse_f64(t[8], "tTop", FILE, ln)?),
                Some(parse_f64(t[9], "tBot", FILE, ln)?),
                Some(parse_f64(t[10], "Ampl", FILE, ln)?),
            )
        } else {
            (None, None, None)
        };
        let x_root = if options.i_root_in == 0 {
            Some(parse_f64(t[base_cols], "xRoot", FILE, ln)?)
        } else {
            None
        };

        rows.push(AtmosphRow {
            t_atm,
            prec,
            r_soil,
            r_root,
            h_crit_a,
            r_b,
            h_b,
            h_t,
            t_top,
            t_bot,
            ampl,
            x_root,
        });
    }

    if !terminated {
        return Err(DeckError::InvalidSyntax {
            file: FILE,
            line: c.current_line_no(),
            reason: "missing 'end' terminator after atmospheric records".to_string(),
        });
    }
    if rows.is_empty() {
        return Err(DeckError::InvalidSyntax {
            file: FILE,
            line: c.current_line_no(),
            reason: "no atmospheric records found before 'end'".to_string(),
        });
    }

    Ok(AtmosphDeck {
        file_version,
        max_al,
        l_day_var,
        l_sin_prec,
        l_lai,
        l_bc_cycles,
        l_interc,
        r_extinct: None,
        n_cycles: None,
        a_interc: None,
        h_crit_s,
        rows,
    })
}

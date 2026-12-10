//! Filesystem-free `&str` parsers for legacy HYDRUS-1D input decks (`INPUT.FOR`, `TIME.FOR`).
//!
//! Covers `SELECTOR.IN`, `PROFILE.DAT`, `ATMOSPH.IN`, and delegates `Meteo.in` to
//! [`crate::meteo::parse_meteo_deck`]. Solute transport (`lChem = true`) is rejected cleanly
//! with [`DeckError::UnsupportedFeature`] so M5 solute stays isolated in
//! `solute_fortran_compat`.

pub mod atmosph;
pub mod profile;
pub mod selector;

use core::fmt;

pub use atmosph::{parse_atmosph_in, AtmosphDeck, AtmosphParseOptions, AtmosphRow};
pub use profile::{parse_profile_dat, ProfileDeck, ProfileParseOptions};
pub use selector::{
    parse_selector_in, SelectorDeck, SelectorFlow, SelectorHeat, SelectorMaterials,
    SelectorPhysics, SelectorRoot, SelectorSink, SelectorTime,
};

use crate::meteo::{parse_meteo_deck, MeteoConfig, MeteoError, MeteoRecord};

/// Raw `&str` contents of a legacy HYDRUS-1D case directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaseDeckTexts<'a> {
    pub selector_in: &'a str,
    pub profile_dat: &'a str,
    pub atmosph_in: Option<&'a str>,
    pub meteo_in: Option<&'a str>,
}

/// Parsed representation of a legacy HYDRUS-1D case deck bundle.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedCaseDeck {
    pub selector: SelectorDeck,
    pub profile: ProfileDeck,
    pub atmosph: Option<AtmosphDeck>,
    pub meteo: Option<(MeteoConfig, Vec<MeteoRecord>)>,
}

/// Typed errors raised while parsing or cross-validating legacy HYDRUS-1D decks.
#[derive(Clone, Debug, PartialEq)]
pub enum DeckError {
    InvalidSyntax {
        file: &'static str,
        line: usize,
        reason: String,
    },
    MissingBlock {
        file: &'static str,
        block: &'static str,
    },
    MissingRequiredFile {
        file: &'static str,
        reason: &'static str,
    },
    UnsupportedFeature {
        file: &'static str,
        field: &'static str,
        value: String,
    },
    DimensionMismatch {
        file: &'static str,
        reason: String,
    },
    Meteo(MeteoError),
}

impl fmt::Display for DeckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSyntax { file, line, reason } => {
                write!(f, "{file}:{line}: invalid syntax: {reason}")
            }
            Self::MissingBlock { file, block } => {
                write!(f, "{file}: missing required block '{block}'")
            }
            Self::MissingRequiredFile { file, reason } => {
                write!(f, "missing required file {file}: {reason}")
            }
            Self::UnsupportedFeature { file, field, value } => {
                write!(f, "{file}: unsupported {field}={value}")
            }
            Self::DimensionMismatch { file, reason } => {
                write!(f, "{file}: dimension mismatch: {reason}")
            }
            Self::Meteo(err) => write!(f, "Meteo.in: {err}"),
        }
    }
}

impl std::error::Error for DeckError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Meteo(err) => Some(err),
            _ => None,
        }
    }
}

/// Parse and cross-validate a legacy HYDRUS-1D deck bundle from `&str` slices.
pub fn parse_case_decks(texts: CaseDeckTexts<'_>) -> Result<ParsedCaseDeck, DeckError> {
    let selector = parse_selector_in(texts.selector_in)?;
    if selector.physics.l_chem {
        return Err(DeckError::UnsupportedFeature {
            file: "SELECTOR.IN",
            field: "lChem",
            value: "true".to_string(),
        });
    }

    let profile = parse_profile_dat(
        texts.profile_dat,
        ProfileParseOptions {
            l_chem: false,
            l_temp: selector.physics.l_temp,
            l_equil: selector.physics.l_equil,
            ns: 0,
        },
    )?;

    for (idx, &mat) in profile.mat_num.iter().enumerate() {
        if mat >= selector.n_mat {
            return Err(DeckError::DimensionMismatch {
                file: "PROFILE.DAT",
                reason: format!(
                    "node {} references material index {} (0-based), expected < n_mat ({})",
                    idx + 1,
                    mat,
                    selector.n_mat
                ),
            });
        }
    }

    let atmosph = if selector.requires_atmosph() {
        let atm_text = texts.atmosph_in.ok_or(DeckError::MissingRequiredFile {
            file: "ATMOSPH.IN",
            reason: "required when TopInf, BotInf, or AtmBC is true",
        })?;
        Some(parse_atmosph_in(
            atm_text,
            AtmosphParseOptions {
                l_temp: selector.physics.l_temp,
                l_chem: false,
                ns: 0,
                i_root_in: selector.i_root_in(),
            },
        )?)
    } else {
        None
    };

    let meteo = if selector.physics.l_meteo {
        let meteo_text = texts.meteo_in.ok_or(DeckError::MissingRequiredFile {
            file: "Meteo.in",
            reason: "required when lMeteo is true",
        })?;
        Some(parse_meteo_deck(meteo_text, "Meteo.in").map_err(DeckError::Meteo)?)
    } else {
        None
    };

    Ok(ParsedCaseDeck {
        selector,
        profile,
        atmosph,
        meteo,
    })
}

/// Line cursor reproducing Fortran list-directed `read(unit, *)` traversal.
pub(crate) struct Cursor<'a> {
    pub(crate) file: &'static str,
    lines: Vec<&'a str>,
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(file: &'static str, text: &'a str) -> Self {
        Self {
            file,
            lines: text.lines().collect(),
            pos: 0,
        }
    }

    pub(crate) fn current_line_no(&self) -> usize {
        self.pos + 1
    }

    pub(crate) fn peek_line(&self) -> Option<&'a str> {
        self.lines.get(self.pos).copied()
    }

    pub(crate) fn next_line(&mut self, what: &str) -> Result<(&'a str, usize), DeckError> {
        let line_no = self.pos + 1;
        let line = self
            .lines
            .get(self.pos)
            .copied()
            .ok_or_else(|| DeckError::InvalidSyntax {
                file: self.file,
                line: line_no,
                reason: format!("unexpected end of file while reading {what}"),
            })?;
        self.pos += 1;
        Ok((line, line_no))
    }

    pub(crate) fn skip_lines(&mut self, count: usize, what: &str) -> Result<(), DeckError> {
        for _ in 0..count {
            self.next_line(what)?;
        }
        Ok(())
    }

    /// Read optional `Pcp_File_Version=N` on line 1 (`iGetFileVersion`, `INPUT.FOR:1498-1538`).
    /// Rewinds (leaves `pos == 0`) if line 1 does not start with `Pcp_File_Version=`.
    pub(crate) fn read_file_version(&mut self) -> Result<i32, DeckError> {
        let Some(first) = self.peek_line() else {
            return Err(DeckError::InvalidSyntax {
                file: self.file,
                line: 1,
                reason: "empty input deck".to_string(),
            });
        };
        let trimmed = first.trim();
        if let Some(rest) = trimmed.strip_prefix("Pcp_File_Version=") {
            self.pos += 1;
            let ver = rest
                .trim()
                .parse::<i32>()
                .map_err(|_| DeckError::InvalidSyntax {
                    file: self.file,
                    line: 1,
                    reason: format!("invalid Pcp_File_Version value '{rest}'"),
                })?;
            if !(0..=4).contains(&ver) {
                return Err(DeckError::UnsupportedFeature {
                    file: self.file,
                    field: "Pcp_File_Version",
                    value: ver.to_string(),
                });
            }
            Ok(ver)
        } else {
            Ok(0)
        }
    }

    /// Read the next line and require at least `min_tokens` list-directed tokens.
    pub(crate) fn read_tokens(
        &mut self,
        min_tokens: usize,
        what: &str,
    ) -> Result<(Vec<&'a str>, usize), DeckError> {
        let (line, line_no) = self.next_line(what)?;
        let toks = tokens(line);
        if toks.len() < min_tokens {
            return Err(DeckError::InvalidSyntax {
                file: self.file,
                line: line_no,
                reason: format!(
                    "{what}: expected at least {min_tokens} values, found {}",
                    toks.len()
                ),
            });
        }
        Ok((toks, line_no))
    }

    /// Skip `header_lines` lines, then read a data line with at least `min_tokens` tokens.
    pub(crate) fn skip_and_read_tokens(
        &mut self,
        header_lines: usize,
        min_tokens: usize,
        what: &str,
    ) -> Result<(Vec<&'a str>, usize), DeckError> {
        self.skip_lines(header_lines, what)?;
        self.read_tokens(min_tokens, what)
    }

    /// Collect exactly `count` list-directed tokens across one or more lines.
    pub(crate) fn read_multi_line_tokens(
        &mut self,
        count: usize,
        what: &str,
    ) -> Result<Vec<(&'a str, usize)>, DeckError> {
        let mut out = Vec::with_capacity(count);
        while out.len() < count {
            let (line, line_no) = self.next_line(what)?;
            for tok in tokens(line) {
                out.push((tok, line_no));
                if out.len() == count {
                    break;
                }
            }
        }
        Ok(out)
    }
}

/// Split a Fortran list-directed record on whitespace and/or commas.
pub(crate) fn tokens(line: &str) -> Vec<&str> {
    line.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect()
}

pub(crate) fn parse_f64(
    tok: &str,
    name: &str,
    file: &'static str,
    line: usize,
) -> Result<f64, DeckError> {
    let norm = tok.replace(['d', 'D'], "e");
    match norm.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(DeckError::InvalidSyntax {
            file,
            line,
            reason: format!("cannot parse real {name} from '{tok}'"),
        }),
    }
}

pub(crate) fn parse_i32(
    tok: &str,
    name: &str,
    file: &'static str,
    line: usize,
) -> Result<i32, DeckError> {
    tok.parse::<i32>().map_err(|_| DeckError::InvalidSyntax {
        file,
        line,
        reason: format!("cannot parse integer {name} from '{tok}'"),
    })
}

pub(crate) fn parse_usize(
    tok: &str,
    name: &str,
    file: &'static str,
    line: usize,
) -> Result<usize, DeckError> {
    tok.parse::<usize>().map_err(|_| DeckError::InvalidSyntax {
        file,
        line,
        reason: format!("cannot parse unsigned integer {name} from '{tok}'"),
    })
}

pub(crate) fn parse_bool(
    tok: &str,
    name: &str,
    file: &'static str,
    line: usize,
) -> Result<bool, DeckError> {
    match tok.to_ascii_lowercase().as_str() {
        "t" | "true" | ".true." => Ok(true),
        "f" | "false" | ".false." => Ok(false),
        _ => Err(DeckError::InvalidSyntax {
            file,
            line,
            reason: format!("cannot parse Fortran logical {name} from '{tok}'"),
        }),
    }
}

//! Case directory reader, preflight validator, solver dispatch, and output collector.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use hydrus_core::atmospheric::advance_atmospheric_step_with_runoff;
use hydrus_core::deck::{parse_case_decks, CaseDeckTexts, DeckError, ParsedCaseDeck, SelectorDeck};
use hydrus_core::heat::capacity::TempMaterial;
use hydrus_core::heat::config::{HeatConfig, HeatConfigError, HeatConfigInput};
use hydrus_core::heat::driver::{CoupledHeatInput, HeatDriverError, HeatWaterDriver};
use hydrus_core::heat::vapor::driver::{
    VaporDriverError, VaporStepReport, VaporTimestepController, VaporWaterHeatDriver,
};
use hydrus_core::heat::vapor::output::{
    observe_step, observe_vapor, t_level_fluxes_for_step, VaporObservationInput,
};
use hydrus_core::heat::vapor::state::VaporStateInput;
use hydrus_core::heat::vapor::{
    VaporConfig, VaporConfigInput, VaporError, VaporPrimitiveInput, VaporSourceMaterial,
};
use hydrus_core::hydraulics::{
    evaluate_kool_parker_node, evaluate_lenhard_node, init_dual_por_equilibrium,
    init_total_water_split, BoundaryRow, DualPorosityMaterial, DualPorosityParameters, Evaluation,
    FaceAveraging, HydraulicDerivatives, HydraulicModel, HydraulicTables, HysteresisMode,
    HysteresisState, HystereticVanGenuchtenModel, HystereticVanGenuchtenParameters, Mesh1D,
    UnitSymbol, VanGenuchtenModel, VanGenuchtenParameters,
};
use hydrus_core::meteo::{AtmosphericRecord, MetForcing, MetForcingError, MeteoError};
use hydrus_core::{
    advance_atmospheric_step, advance_water_step, AtmosphericRates, ForcingEvent, ForcingSchedule,
    ForcingUnits, HydraulicError, LowerBoundaryMode, UpperBoundary, WaterState, WaterStepError,
    WaterStepInput, WaterStepPolicy, WaterWorkspace,
};

use crate::output::{
    BalanceSummary, DomainSummary, EnergyBalanceSummary, FinalStateSummary, NonFiniteOutputError,
    PrintTimeSummary, ProfileTableRow, RunOutput, RunSummary, SimulationMode, TLevelTableRow,
    TimeSummary, TimestepMode, UnitsSummary,
};

const MINIMUM_PIVOT: f64 = 1e-12;
const TIME_EPS: f64 = 1e-11;

/// Options controlling a CLI simulation run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunOptions {
    pub timestep_mode: TimestepMode,
    pub max_steps: Option<usize>,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            timestep_mode: TimestepMode::Adaptive,
            max_steps: None,
        }
    }
}

/// Typed CLI runner error mapped to documented nonzero exit codes.
#[derive(Clone, Debug, PartialEq)]
pub enum CliError {
    Io {
        path: PathBuf,
        message: String,
    },
    Deck(DeckError),
    Forcing(MetForcingError),
    UnsupportedFlag {
        file: &'static str,
        field: &'static str,
        value: String,
    },
    UnsupportedCombination {
        reason: String,
    },
    UnsupportedCore {
        reason: String,
    },
    Solver {
        reason: String,
    },
    NonFiniteOutput(NonFiniteOutputError),
}

impl CliError {
    /// Exit code per `M10_DECK_CLI_CONTRACT.md` §3.1 (`3`..=`6`).
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Io { .. } => 3,
            Self::Deck(DeckError::UnsupportedFeature { .. }) => 5,
            Self::Deck(DeckError::Meteo(err)) => {
                if is_unsupported_meteo_error(err) {
                    5
                } else if matches!(err, MeteoError::EnergyBalanceWaterRetryUnsupported { .. }) {
                    6
                } else {
                    4
                }
            }
            Self::Deck(_) | Self::Forcing(_) => 4,
            Self::UnsupportedFlag { .. }
            | Self::UnsupportedCombination { .. }
            | Self::UnsupportedCore { .. } => 5,
            Self::Solver { .. } | Self::NonFiniteOutput(_) => 6,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => write!(f, "I/O error ({}): {message}", path.display()),
            Self::Deck(err) => write!(f, "deck error: {err}"),
            Self::Forcing(err) => write!(f, "forcing error: {err}"),
            Self::UnsupportedFlag { file, field, value } => {
                write!(f, "{file}: unsupported flag {field}={value}")
            }
            Self::UnsupportedCombination { reason } => {
                write!(f, "unsupported configuration: {reason}")
            }
            Self::UnsupportedCore { reason } => write!(f, "unsupported feature: {reason}"),
            Self::Solver { reason } => write!(f, "solver failure: {reason}"),
            Self::NonFiniteOutput(err) => write!(f, "non-finite simulation output: {err}"),
        }
    }
}

impl std::error::Error for CliError {}

fn is_unsupported_meteo_error(err: &MeteoError) -> bool {
    matches!(
        err,
        MeteoError::EnergyBalanceDailyMeteoUnsupported
            | MeteoError::EnergyBalanceRadiationUnsupported { .. }
            | MeteoError::EnergyBalanceSunshineUnsupported { .. }
            | MeteoError::EnergyBalanceHourlyRadiationUnsupported { .. }
            | MeteoError::EnergyBalanceSinusoidalAirTemperatureUnsupported { .. }
            | MeteoError::EnergyBalanceNonzeroStartUnsupported { .. }
            | MeteoError::UnsupportedRadiationMode { .. }
            | MeteoError::UnsupportedSunshineMode { .. }
            | MeteoError::UnsupportedRelativeHumidityMode { .. }
            | MeteoError::UnsupportedMeteoSelection { .. }
    )
}

impl From<DeckError> for CliError {
    fn from(err: DeckError) -> Self {
        Self::Deck(err)
    }
}

impl From<MetForcingError> for CliError {
    fn from(err: MetForcingError) -> Self {
        Self::Forcing(err)
    }
}

impl From<NonFiniteOutputError> for CliError {
    fn from(err: NonFiniteOutputError) -> Self {
        Self::NonFiniteOutput(err)
    }
}

impl From<HydraulicError> for CliError {
    fn from(err: HydraulicError) -> Self {
        match err {
            HydraulicError::UnsupportedSelector { .. }
            | HydraulicError::UnsupportedBoundary { .. } => Self::UnsupportedCore {
                reason: err.to_string(),
            },
            _ => Self::Solver {
                reason: err.to_string(),
            },
        }
    }
}

impl From<WaterStepError> for CliError {
    fn from(err: WaterStepError) -> Self {
        match err {
            WaterStepError::UnsupportedConfiguration { .. }
            | WaterStepError::UnsupportedLowerBoundary { .. }
            | WaterStepError::UnsupportedRootUptake { .. } => Self::UnsupportedCore {
                reason: err.to_string(),
            },
            WaterStepError::Vapor(v) => CliError::from(v),
            WaterStepError::Hydraulic(h) => CliError::from(h),
            _ => Self::Solver {
                reason: format!("{err:?}"),
            },
        }
    }
}

impl From<HeatConfigError> for CliError {
    fn from(err: HeatConfigError) -> Self {
        Self::UnsupportedCore {
            reason: err.to_string(),
        }
    }
}

impl From<VaporError> for CliError {
    fn from(err: VaporError) -> Self {
        match err {
            VaporError::Heat(h) => CliError::from(h),
            VaporError::UnsupportedBoolean { .. } | VaporError::UnsupportedInteger { .. } => {
                Self::UnsupportedCore {
                    reason: err.to_string(),
                }
            }
            _ => Self::Solver {
                reason: format!("{err:?}"),
            },
        }
    }
}

impl From<HeatDriverError> for CliError {
    fn from(err: HeatDriverError) -> Self {
        match err {
            HeatDriverError::Config(c) => CliError::from(c),
            HeatDriverError::Water { source } => CliError::from(source),
            HeatDriverError::Preflight { reason } => Self::UnsupportedCombination {
                reason: reason.to_string(),
            },
            HeatDriverError::State(s) => Self::Solver {
                reason: format!("{s:?}"),
            },
            HeatDriverError::HeatAfterWaterAccepted {
                accepted_water_time,
                source,
            } => Self::Solver {
                reason: format!("heat failed at t={accepted_water_time}: {source:?}"),
            },
        }
    }
}

impl From<VaporDriverError> for CliError {
    fn from(err: VaporDriverError) -> Self {
        match err {
            VaporDriverError::Vapor(v) => CliError::from(v),
            VaporDriverError::Water(w) => CliError::from(w),
            VaporDriverError::Meteo { pass, source } => {
                if is_unsupported_meteo_error(&source) {
                    Self::UnsupportedCore {
                        reason: format!("pass {pass}: {source}"),
                    }
                } else {
                    Self::Solver {
                        reason: format!("pass {pass}: {source}"),
                    }
                }
            }
            VaporDriverError::Preflight { reason } => Self::UnsupportedCombination {
                reason: reason.to_string(),
            },
            VaporDriverError::Heat { pass, source } => Self::Solver {
                reason: format!("heat pass {pass}: {source:?}"),
            },
            VaporDriverError::State(e) => Self::Solver {
                reason: format!("vapor state: {e:?}"),
            },
            VaporDriverError::Atmospheric { pass, source } => Self::Solver {
                reason: format!("atmospheric pass {pass}: {source:?}"),
            },
        }
    }
}

struct SpanModel<'a> {
    table: &'a HydraulicTables,
    analytic: &'a VanGenuchtenModel,
}

impl SpanModel<'_> {
    fn inside(&self, head: f64) -> bool {
        head >= self.table.heads()[0] && head <= *self.table.heads().last().unwrap()
    }
}

impl HydraulicModel for SpanModel<'_> {
    fn evaluate(&self, head: f64) -> Result<Evaluation, HydraulicError> {
        if self.inside(head) {
            self.table.evaluate(head)
        } else {
            self.analytic.evaluate(head)
        }
    }

    fn derivatives(&self, head: f64) -> Result<HydraulicDerivatives, HydraulicError> {
        if self.inside(head) {
            self.table.derivatives(head)
        } else {
            self.analytic.derivatives(head)
        }
    }
}

fn read_case_file_required(case_dir: &Path, canonical: &str) -> Result<String, CliError> {
    let direct = case_dir.join(canonical);
    if direct.is_file() {
        return fs::read_to_string(&direct).map_err(|e| CliError::Io {
            path: direct,
            message: e.to_string(),
        });
    }
    if let Some(found) = find_case_insensitive_file(case_dir, canonical)? {
        return fs::read_to_string(&found).map_err(|e| CliError::Io {
            path: found,
            message: e.to_string(),
        });
    }
    Err(CliError::Io {
        path: direct,
        message: "required input file not found".to_string(),
    })
}

fn read_case_file_optional(case_dir: &Path, canonical: &str) -> Result<Option<String>, CliError> {
    let direct = case_dir.join(canonical);
    if direct.is_file() {
        return fs::read_to_string(&direct)
            .map(Some)
            .map_err(|e| CliError::Io {
                path: direct,
                message: e.to_string(),
            });
    }
    if let Some(found) = find_case_insensitive_file(case_dir, canonical)? {
        return fs::read_to_string(&found)
            .map(Some)
            .map_err(|e| CliError::Io {
                path: found,
                message: e.to_string(),
            });
    }
    Ok(None)
}

fn find_case_insensitive_file(case_dir: &Path, target: &str) -> Result<Option<PathBuf>, CliError> {
    let entries = fs::read_dir(case_dir).map_err(|e| CliError::Io {
        path: case_dir.to_path_buf(),
        message: e.to_string(),
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| CliError::Io {
            path: case_dir.to_path_buf(),
            message: e.to_string(),
        })?;
        let name = entry.file_name();
        if let Some(name_str) = name.to_str() {
            if name_str.eq_ignore_ascii_case(target) && entry.path().is_file() {
                return Ok(Some(entry.path()));
            }
        }
    }
    Ok(None)
}

/// Read, validate, and run a legacy HYDRUS-1D case directory end to end.
pub fn run_case_dir(case_dir: &Path, options: RunOptions) -> Result<RunOutput, CliError> {
    if !case_dir.is_dir() {
        return Err(CliError::Io {
            path: case_dir.to_path_buf(),
            message: "case path is not a directory".to_string(),
        });
    }

    let selector_in = read_case_file_required(case_dir, "SELECTOR.IN")?;
    let profile_dat = read_case_file_required(case_dir, "PROFILE.DAT")?;
    let atmosph_in = read_case_file_optional(case_dir, "ATMOSPH.IN")?;
    let meteo_in = read_case_file_optional(case_dir, "Meteo.in")?;

    let deck = parse_case_decks(CaseDeckTexts {
        selector_in: &selector_in,
        profile_dat: &profile_dat,
        atmosph_in: atmosph_in.as_deref(),
        meteo_in: meteo_in.as_deref(),
    })?;

    run_parsed_deck(&deck, options)
}

/// Validate and run an already-parsed HYDRUS-1D deck bundle.
pub fn run_parsed_deck(deck: &ParsedCaseDeck, options: RunOptions) -> Result<RunOutput, CliError> {
    let mode = preflight_and_classify(deck)?;
    let out = if matches!(
        mode,
        SimulationMode::WaterOnly
            | SimulationMode::WaterHysteresis
            | SimulationMode::WaterDualPorosity
    ) {
        run_water_family(deck, mode, options)?
    } else {
        let sel = &deck.selector;
        let prof = &deck.profile;
        let n = prof.num_np;

        let vg_par = &sel.materials.par[0];
        let analytic = VanGenuchtenModel::new(VanGenuchtenParameters::new(
            vg_par[0], vg_par[1], vg_par[2], vg_par[3], vg_par[4],
        )?)?;
        let (length_unit, time_unit) = deck_unit_strings(sel);
        let tables = build_hydraulic_table(&analytic, sel, length_unit, time_unit)?;
        let span = SpanModel {
            table: &tables,
            analytic: &analytic,
        };
        let mesh = Mesh1D::new(
            prof.x.clone(),
            prof.mat_num.clone(),
            None,
            sel.n_mat,
            0,
            sel.cos_alpha,
        )?;

        let print_targets = build_print_targets(sel);
        let initial_evals: Vec<Evaluation> = prof
            .h_old
            .iter()
            .map(|&h| span.evaluate(h))
            .collect::<Result<_, _>>()?;
        let theta0: Vec<f64> = initial_evals.iter().map(|e| e.theta).collect();
        let k0: Vec<f64> = initial_evals.iter().map(|e| e.conductivity).collect();
        let cap0: Vec<f64> = initial_evals.iter().map(|e| e.capacity).collect();

        let ctx = CommonRunContext {
            deck,
            mode,
            options,
            analytic: &analytic,
            tables: &tables,
            span: &span,
            mesh: &mesh,
            print_targets: &print_targets,
            theta0: &theta0,
            k0: &k0,
            cap0: &cap0,
            n,
        };

        match mode {
            SimulationMode::HeatOnly => run_heat_only(&ctx)?,
            SimulationMode::VaporCoupled => run_vapor_coupled(&ctx)?,
            SimulationMode::VaporMet | SimulationMode::VaporMetEnbal => run_vapor_met(&ctx)?,
            SimulationMode::WaterOnly
            | SimulationMode::WaterHysteresis
            | SimulationMode::WaterDualPorosity => unreachable!(),
        }
    };

    // Validate all output numbers are finite before returning.
    let _ = crate::output::format_summary_json(&out.summary)?;
    let _ = crate::output::format_profile_table(
        out.summary.time.final_time,
        &out.summary.units.time,
        &out.profile_rows,
    )?;
    let _ = crate::output::format_tlevel_table(&out.tlevel_rows)?;
    Ok(out)
}

fn deck_unit_strings(sel: &SelectorDeck) -> (&str, &str) {
    let length_unit = if sel.length_unit.trim().is_empty() {
        "m"
    } else {
        sel.length_unit.trim()
    };
    let time_unit = if sel.time_unit.trim().is_empty() {
        "s"
    } else {
        sel.time_unit.trim()
    };
    (length_unit, time_unit)
}

fn build_hydraulic_table(
    analytic: &VanGenuchtenModel,
    sel: &SelectorDeck,
    length_unit: &str,
    time_unit: &str,
) -> Result<HydraulicTables, CliError> {
    Ok(HydraulicTables::new(
        analytic,
        sel.materials.h_tab_n,
        sel.materials.h_tab1,
        100,
        UnitSymbol::new(length_unit)?,
        UnitSymbol::new(format!("{length_unit}/{time_unit}"))?,
        UnitSymbol::new(format!("1/{length_unit}"))?,
    )?)
}

fn preflight_and_classify(deck: &ParsedCaseDeck) -> Result<SimulationMode, CliError> {
    let sel = &deck.selector;
    let p = &sel.physics;

    if !p.l_wat {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "lWat",
            value: "false".to_string(),
        });
    }
    if p.l_chem {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "lChem",
            value: "true".to_string(),
        });
    }
    if p.l_snow {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "lSnow",
            value: "true".to_string(),
        });
    }
    if p.l_w_dep {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "lWDep",
            value: "true".to_string(),
        });
    }
    if p.l_root {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "lRoot",
            value: "true".to_string(),
        });
    }
    if p.sink_f {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "SinkF",
            value: "true".to_string(),
        });
    }
    if sel.n_mat == 0 {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "NMat",
            value: "0".to_string(),
        });
    }
    if sel.l_centrif {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "CosAlpha",
            value: sel.cos_alpha.to_string(),
        });
    }
    if sel.flow.w_layer {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "WLayer",
            value: "true".to_string(),
        });
    }
    if sel.flow.l_var_bc || sel.flow.kod_top == 0 {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "KodTop",
            value: sel.flow.kod_top.to_string(),
        });
    }
    if sel.flow.q_drain {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "DrainF",
            value: "true".to_string(),
        });
    }
    if !(0..=2).contains(&sel.materials.i_dual_por) {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "iDualPor",
            value: sel.materials.i_dual_por.to_string(),
        });
    }
    if sel.materials.i_model != 0 {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "iModel",
            value: sel.materials.raw_i_model.to_string(),
        });
    }
    if !(0..=3).contains(&sel.materials.i_hyst) {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "iHyst",
            value: sel.materials.i_hyst.to_string(),
        });
    }
    if sel.materials.i_hyst != 0 && sel.materials.i_kappa != -1 && sel.materials.i_kappa != 1 {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "IKappa",
            value: sel.materials.i_kappa.to_string(),
        });
    }
    if sel.materials.i_hyst != 0 && sel.materials.i_dual_por != 0 {
        return Err(CliError::UnsupportedCombination {
            reason: "hysteresis cannot be combined with dual-porosity".to_string(),
        });
    }
    if deck.profile.num_np < 3 {
        return Err(CliError::UnsupportedCombination {
            reason: format!(
                "PROFILE.DAT has {} nodes; solver requires at least 3 nodes",
                deck.profile.num_np
            ),
        });
    }
    if deck
        .profile
        .ah
        .iter()
        .chain(deck.profile.ak.iter())
        .chain(deck.profile.ath.iter())
        .any(|&s| (s - 1.0).abs() > 1e-12)
    {
        return Err(CliError::UnsupportedCombination {
            reason: "PROFILE.DAT nodal scaling factors (Axz/Bxz/Dxz != 1.0) are not supported"
                .to_string(),
        });
    }
    if sel.time.dt <= 0.0 || sel.time.dt_min <= 0.0 || sel.time.dt_max <= 0.0 {
        return Err(CliError::Deck(DeckError::InvalidSyntax {
            file: "SELECTOR.IN",
            line: 1,
            reason: "dt, dtMin, and dtMax must be positive".to_string(),
        }));
    }
    if sel.time.t_max < sel.time.t_init {
        return Err(CliError::Deck(DeckError::InvalidSyntax {
            file: "SELECTOR.IN",
            line: 1,
            reason: "tMax must be >= tInit".to_string(),
        }));
    }

    if p.l_meteo && !p.l_vapor {
        return Err(CliError::UnsupportedCombination {
            reason: "lMeteo=true requires lVapor=true".to_string(),
        });
    }

    if !p.l_temp {
        if p.l_vapor {
            return Err(CliError::UnsupportedCombination {
                reason: "lVapor=true requires lTemp=true".to_string(),
            });
        }
        return Ok(if sel.materials.i_hyst != 0 {
            SimulationMode::WaterHysteresis
        } else if sel.materials.i_dual_por != 0 {
            SimulationMode::WaterDualPorosity
        } else {
            SimulationMode::WaterOnly
        });
    }

    if sel.n_mat != 1 {
        return Err(CliError::UnsupportedFlag {
            file: "SELECTOR.IN",
            field: "NMat",
            value: sel.n_mat.to_string(),
        });
    }
    if sel.materials.i_hyst != 0 {
        return Err(CliError::UnsupportedCombination {
            reason: "hysteresis is only supported in water-only mode".to_string(),
        });
    }
    if sel.materials.i_dual_por != 0 {
        return Err(CliError::UnsupportedCombination {
            reason: "dual-porosity is only supported in water-only mode".to_string(),
        });
    }

    if !p.l_meteo {
        if p.atm_bc || sel.flow.top_inf || sel.flow.bot_inf {
            return Err(CliError::UnsupportedCombination {
                reason: "lTemp=true without lMeteo=true does not support AtmBC/TopInf/BotInf"
                    .to_string(),
            });
        }
        if p.l_vapor {
            Ok(SimulationMode::VaporCoupled)
        } else {
            Ok(SimulationMode::HeatOnly)
        }
    } else {
        if !p.atm_bc || !sel.flow.top_inf || sel.flow.bot_inf {
            return Err(CliError::UnsupportedCombination {
                reason: "lMeteo=true requires AtmBC=true, TopInf=true, and BotInf=false"
                    .to_string(),
            });
        }
        let (meteo_cfg, _) = deck.meteo.as_ref().ok_or(DeckError::MissingRequiredFile {
            file: "Meteo.in",
            reason: "required when lMeteo is true",
        })?;
        if meteo_cfg.l_en_bal {
            Ok(SimulationMode::VaporMetEnbal)
        } else {
            Ok(SimulationMode::VaporMet)
        }
    }
}

struct CommonRunContext<'a> {
    deck: &'a ParsedCaseDeck,
    mode: SimulationMode,
    options: RunOptions,
    analytic: &'a VanGenuchtenModel,
    tables: &'a HydraulicTables,
    span: &'a SpanModel<'a>,
    mesh: &'a Mesh1D,
    print_targets: &'a [f64],
    theta0: &'a [f64],
    k0: &'a [f64],
    cap0: &'a [f64],
    n: usize,
}

fn build_print_targets(sel: &SelectorDeck) -> Vec<f64> {
    let mut targets = Vec::with_capacity(sel.time.t_print.len());
    let mut prev = sel.time.t_init;
    for &t in &sel.time.t_print {
        if t > prev + TIME_EPS {
            targets.push(t);
            prev = t;
        }
    }
    if targets.is_empty() && sel.time.t_max > sel.time.t_init + TIME_EPS {
        targets.push(sel.time.t_max);
    }
    targets
}

fn placeholder_row(rhs: f64) -> BoundaryRow {
    BoundaryRow {
        lower: 0.0,
        diagonal: 1.0,
        upper: 0.0,
        rhs,
    }
}

#[allow(clippy::too_many_arguments)]
fn richards_upper_flux_row(
    x_top: f64,
    x_prev: f64,
    head_top: f64,
    k_top: f64,
    k_prev: f64,
    cap_top: f64,
    dt: f64,
    cos_alpha: f64,
    sink_top: f64,
) -> BoundaryRow {
    let dx_a = x_top - x_prev;
    let dx = dx_a / 2.0;
    let k_face = 0.5 * (k_top + k_prev);
    let storage = cap_top * dx / dt;
    BoundaryRow {
        lower: -k_face / dx_a,
        diagonal: k_face / dx_a + storage,
        upper: 0.0,
        rhs: storage * head_top - k_face * cos_alpha - sink_top * dx,
    }
}

fn static_lower_boundary(sel: &SelectorDeck, bottom_head: f64) -> LowerBoundaryMode {
    let f = &sel.flow;
    if f.q_gwl_f || f.kod_bot == -7 {
        LowerBoundaryMode::Unsupported(hydrus_core::UnsupportedLowerBoundaryMode::WaterTable)
    } else if f.seep_f || f.kod_bot == -2 {
        LowerBoundaryMode::Unsupported(hydrus_core::UnsupportedLowerBoundaryMode::SeepageFace)
    } else if f.free_d || f.kod_bot == -5 {
        LowerBoundaryMode::FreeDrainage
    } else if f.kod_bot < 0 {
        LowerBoundaryMode::PrescribedFlux { flux: f.r_bot }
    } else {
        LowerBoundaryMode::FixedHead {
            head: bottom_head,
            row: placeholder_row(bottom_head),
            flux: 0.0,
        }
    }
}

fn nodal_darcy_velocities(x: &[f64], head: &[f64], k: &[f64], g: f64) -> Vec<f64> {
    let n = x.len();
    let mut v = vec![0.0; n];
    for i in 1..n - 1 {
        let dxa = x[i + 1] - x[i];
        let dxb = x[i] - x[i - 1];
        let va = -(k[i] + k[i + 1]) / 2.0 * ((head[i + 1] - head[i]) / dxa + g);
        let vb = -(k[i] + k[i - 1]) / 2.0 * ((head[i] - head[i - 1]) / dxb + g);
        v[i] = (va * dxb + vb * dxa) / (dxa + dxb);
    }
    let dx1 = x[1] - x[0];
    v[0] = -(k[0] + k[1]) / 2.0 * ((head[1] - head[0]) / dx1 + g);
    let dxn = x[n - 1] - x[n - 2];
    v[n - 1] = -(k[n - 1] + k[n - 2]) / 2.0 * ((head[n - 1] - head[n - 2]) / dxn + g);
    v
}

fn make_controller(sel: &SelectorDeck) -> VaporTimestepController {
    let t = &sel.time;
    VaporTimestepController::new(
        t.dt, t.dt_min, t.dt_max, t.d_mul, t.d_mul2, t.it_min, t.it_max,
    )
}

fn next_step_window(
    t_cur: f64,
    t_fix: f64,
    requested_dt: f64,
    timestep_mode: TimestepMode,
    dt_initial: f64,
) -> (f64, f64) {
    let remaining = t_fix - t_cur;
    let raw_dt = match timestep_mode {
        TimestepMode::Adaptive => requested_dt.min(remaining),
        TimestepMode::Fixed => dt_initial.min(remaining),
    };
    if remaining - raw_dt <= TIME_EPS {
        (t_fix, remaining)
    } else {
        (t_cur + raw_dt, raw_dt)
    }
}

fn min_max(values: &[f64]) -> (f64, f64) {
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for &v in values {
        if v < min_v {
            min_v = v;
        }
        if v > max_v {
            max_v = v;
        }
    }
    (min_v, max_v)
}

#[allow(clippy::too_many_arguments)]
fn build_summary_parts(
    deck: &ParsedCaseDeck,
    mode: SimulationMode,
    options: RunOptions,
    water: &WaterState,
    temps: Option<&[f64]>,
    retries: u64,
    balance: BalanceSummary,
    print_times: Vec<PrintTimeSummary>,
    energy_balance: Option<EnergyBalanceSummary>,
) -> RunSummary {
    let sel = &deck.selector;
    let prof = &deck.profile;
    let n = prof.num_np;
    let (head_min, head_max) = min_max(water.heads());
    let (theta_min, theta_max) = min_max(water.water_contents());
    let (temp_min_c, temp_max_c) = match temps {
        Some(t) => {
            let (lo, hi) = min_max(t);
            (Some(lo), Some(hi))
        }
        None => (None, None),
    };

    RunSummary {
        mode,
        units: UnitsSummary {
            length: sel.length_unit.clone(),
            time: sel.time_unit.clone(),
            mass: sel.mass_unit.clone(),
            x_conv: sel.x_conv,
            t_conv: sel.t_conv,
        },
        domain: DomainSummary {
            node_count: n,
            material_count: sel.n_mat,
            z_bottom: prof.x[0],
            z_top: prof.x[n - 1],
        },
        time: TimeSummary {
            t_init: sel.time.t_init,
            t_max: sel.time.t_max,
            final_time: water.time(),
            timestep_mode: options.timestep_mode,
            accepted_steps: water.accounting().accepted_steps,
            cumulative_iterations: water.accounting().cumulative_iterations,
            retries,
        },
        balance,
        final_state: FinalStateSummary {
            head_min,
            head_max,
            theta_min,
            theta_max,
            temp_min_c,
            temp_max_c,
        },
        print_times,
        energy_balance,
    }
}

fn build_summary(
    ctx: &CommonRunContext<'_>,
    water: &WaterState,
    temps: Option<&[f64]>,
    retries: u64,
    balance: BalanceSummary,
    print_times: Vec<PrintTimeSummary>,
    energy_balance: Option<EnergyBalanceSummary>,
) -> RunSummary {
    build_summary_parts(
        ctx.deck,
        ctx.mode,
        ctx.options,
        water,
        temps,
        retries,
        balance,
        print_times,
        energy_balance,
    )
}

fn build_profile_rows(
    x: &[f64],
    heads: &[f64],
    theta: &[f64],
    temps: Option<&[f64]>,
    v_total: &[f64],
) -> Vec<ProfileTableRow> {
    let n = x.len();
    let z_surface = x[n - 1];
    (0..n)
        .map(|top_idx| {
            let rust_idx = n - 1 - top_idx;
            ProfileTableRow {
                node: top_idx + 1,
                depth: x[rust_idx] - z_surface,
                head: heads[rust_idx],
                theta: theta[rust_idx],
                temp_c: temps.map(|t| t[rust_idx]),
                v_total: v_total[rust_idx],
            }
        })
        .collect()
}

fn retry_factor_non_vapor(sel: &SelectorDeck) -> f64 {
    let d2 = sel.time.d_mul2;
    if d2 > 0.0 && d2 < 1.0 {
        1.0 / d2
    } else {
        3.0
    }
}

fn water_policy(sel: &SelectorDeck, retry_factor: f64) -> WaterStepPolicy {
    WaterStepPolicy {
        max_iterations: sel.flow.max_it,
        head_tolerance: sel.flow.tol_h,
        water_tolerance: sel.flow.tol_th,
        minimum_timestep: sel.time.dt_min,
        retry_factor,
        minimum_pivot: MINIMUM_PIVOT,
    }
}

fn build_water_forcing_schedule<'a>(
    sel: &'a SelectorDeck,
    rows: &[hydrus_core::deck::AtmosphRow],
) -> Result<ForcingSchedule<'a>, CliError> {
    if rows.is_empty() {
        return Err(CliError::Deck(DeckError::InvalidSyntax {
            file: "ATMOSPH.IN",
            line: 1,
            reason: "ATMOSPH.IN has no records".to_string(),
        }));
    }
    if rows[0].t_atm <= sel.time.t_init {
        return Err(CliError::Deck(DeckError::InvalidSyntax {
            file: "ATMOSPH.IN",
            line: 1,
            reason: format!(
                "first tAtm ({}) must be greater than tInit ({})",
                rows[0].t_atm, sel.time.t_init
            ),
        }));
    }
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
    let units = ForcingUnits {
        time: if sel.time_unit.trim().is_empty() {
            "s"
        } else {
            sel.time_unit.trim()
        },
        water_depth_rate: if sel.length_unit.trim().is_empty() {
            "m/s"
        } else {
            sel.length_unit.trim()
        },
    };
    Ok(ForcingSchedule::new(initial, events, units)?)
}

enum WaterMaterials {
    Standard {
        models: Vec<VanGenuchtenModel>,
        tables: Vec<HydraulicTables>,
    },
    Hysteresis {
        params: Vec<HystereticVanGenuchtenParameters>,
        models: Vec<HystereticVanGenuchtenModel>,
    },
    DualPorosity {
        materials: Vec<DualPorosityMaterial>,
    },
}

impl WaterMaterials {
    fn evaluate_node(
        &self,
        mat_idx: usize,
        node_idx: usize,
        head: f64,
        water: Option<&WaterState>,
    ) -> Result<Evaluation, CliError> {
        match self {
            Self::Standard { models, tables } => {
                let span = SpanModel {
                    table: &tables[mat_idx],
                    analytic: &models[mat_idx],
                };
                Ok(span.evaluate(head)?)
            }
            Self::Hysteresis { params, models } => match water.and_then(WaterState::hysteresis) {
                Some(HysteresisState::KoolParker(kp)) => Ok(evaluate_kool_parker_node(
                    &params[mat_idx],
                    kp.mode(),
                    kp.kappa()[node_idx],
                    kp.a_th_s()[node_idx],
                    kp.th_rr()[node_idx],
                    kp.a_ks()[node_idx],
                    kp.con_r()[node_idx],
                    head,
                    head,
                )?),
                Some(HysteresisState::Lenhard(len)) => {
                    let node = len.node(node_idx).ok_or_else(|| CliError::Solver {
                        reason: format!("missing Lenhard state for node {node_idx}"),
                    })?;
                    Ok(evaluate_lenhard_node(&params[mat_idx], &node, head, head)?.evaluation)
                }
                None => Ok(models[mat_idx].evaluate(head)?),
            },
            Self::DualPorosity { materials } => Ok(materials[mat_idx].evaluate(head)?),
        }
    }
}

fn init_water_family(
    deck: &ParsedCaseDeck,
    mode: SimulationMode,
) -> Result<(WaterMaterials, WaterState, WaterWorkspace), CliError> {
    let sel = &deck.selector;
    let prof = &deck.profile;
    let n = prof.num_np;
    let transition_cap = if sel.physics.atm_bc {
        sel.flow.max_it.max(1)
    } else {
        0
    };

    match mode {
        SimulationMode::WaterOnly => {
            let _ = hydrus_core::WaterProductConfig::new(sel.materials.i_model, 1)?;
            let (length_unit, time_unit) = deck_unit_strings(sel);
            let mut models = Vec::with_capacity(sel.n_mat);
            let mut tables = Vec::with_capacity(sel.n_mat);
            for row in &sel.materials.par {
                let mut vg_params =
                    VanGenuchtenParameters::new(row[0], row[1], row[2], row[3], row[4])?;
                if row.len() >= 6 {
                    vg_params = vg_params.with_pore_connectivity(row[5])?;
                }
                let analytic = VanGenuchtenModel::new(vg_params)?;
                let table = build_hydraulic_table(&analytic, sel, length_unit, time_unit)?;
                models.push(analytic);
                tables.push(table);
            }
            let heads: Vec<f64> = if sel.flow.l_init_w {
                prof.h_old
                    .iter()
                    .enumerate()
                    .map(|(i, &th)| models[prof.mat_num[i]].head(th))
                    .collect::<Result<_, _>>()?
            } else {
                prof.h_old.clone()
            };
            let mats = WaterMaterials::Standard { models, tables };
            let theta0: Vec<f64> = heads
                .iter()
                .enumerate()
                .map(|(i, &h)| {
                    mats.evaluate_node(prof.mat_num[i], i, h, None)
                        .map(|e| e.theta)
                })
                .collect::<Result<_, _>>()?;
            let water = WaterState::new(sel.time.t_init, heads, theta0)?;
            let workspace = WaterWorkspace::with_transition_capacity(n, transition_cap)?;
            Ok((mats, water, workspace))
        }
        SimulationMode::WaterHysteresis => {
            let cfg = hydrus_core::WaterProductConfig::new_with_hysteresis(
                sel.materials.i_model,
                1,
                sel.materials.i_hyst,
                sel.materials.i_kappa,
            )?
            .with_cross_physics(
                sel.physics.l_chem,
                sel.physics.l_temp,
                sel.physics.l_vapor,
                sel.physics.l_meteo,
                sel.materials.i_dual_por,
            )?;
            let hyst_mode = cfg.hysteresis_mode().unwrap();
            let branch = cfg.initial_branch().unwrap();

            let mut params = Vec::with_capacity(sel.n_mat);
            let mut models = Vec::with_capacity(sel.n_mat);
            for row in &sel.materials.par {
                let drying = VanGenuchtenParameters::new(row[0], row[1], row[2], row[3], row[4])?
                    .with_pore_connectivity(row[5])?;
                let hyst_par =
                    HystereticVanGenuchtenParameters::new(drying, row[7], row[8], row[9])?;
                let model = HystereticVanGenuchtenModel::new(hyst_par)?;
                params.push(hyst_par);
                models.push(model);
            }
            let heads: Vec<f64> = if sel.flow.l_init_w {
                prof.h_old
                    .iter()
                    .enumerate()
                    .map(|(i, &th)| {
                        let vg = match branch {
                            hydrus_core::hydraulics::InitialBranch::Drying => {
                                *params[prof.mat_num[i]].drying()
                            }
                            hydrus_core::hydraulics::InitialBranch::Wetting => {
                                params[prof.mat_num[i]].wetting_van_genuchten()
                            }
                        };
                        let init_model = VanGenuchtenModel::new(vg)?;
                        init_model.head(th)
                    })
                    .collect::<Result<_, _>>()?
            } else {
                prof.h_old.clone()
            };

            let param_refs: Vec<&HystereticVanGenuchtenParameters> = params.iter().collect();
            let (hyst_state, theta0) = match hyst_mode {
                HysteresisMode::KoolParkerRetention
                | HysteresisMode::KoolParkerRetentionAndConductivity => {
                    let kp = HysteresisState::new_kool_parker(
                        hyst_mode,
                        branch,
                        &heads,
                        &prof.mat_num,
                        &param_refs,
                    )?;
                    let mut th = Vec::with_capacity(n);
                    if let HysteresisState::KoolParker(ref inner) = kp {
                        for (i, &h) in heads.iter().enumerate() {
                            let ev = evaluate_kool_parker_node(
                                &params[prof.mat_num[i]],
                                hyst_mode,
                                inner.kappa()[i],
                                inner.a_th_s()[i],
                                inner.th_rr()[i],
                                inner.a_ks()[i],
                                inner.con_r()[i],
                                h,
                                h,
                            )?;
                            th.push(ev.theta);
                        }
                    }
                    (kp, th)
                }
                HysteresisMode::LenhardEntrappedAir => {
                    HysteresisState::new_lenhard_with_initial_theta(
                        branch,
                        &heads,
                        &prof.mat_num,
                        &param_refs,
                    )?
                }
            };
            let water =
                WaterState::new(sel.time.t_init, heads, theta0)?.with_hysteresis(hyst_state)?;
            let workspace = WaterWorkspace::with_transition_capacity(n, transition_cap)?;
            let mut workspace = workspace;
            workspace.enable_hysteresis(hyst_mode)?;
            Ok((
                WaterMaterials::Hysteresis { params, models },
                water,
                workspace,
            ))
        }
        SimulationMode::WaterDualPorosity => {
            let cfg = hydrus_core::WaterProductConfig::new_with_dual_porosity(
                sel.materials.i_model,
                1,
                sel.materials.i_dual_por,
            )?
            .with_dual_porosity_physics_flags(false, sel.l_centrif, false, 0.0)?
            .with_cross_physics(
                sel.physics.l_chem,
                sel.physics.l_temp,
                sel.physics.l_vapor,
                sel.physics.l_meteo,
                sel.materials.i_dual_por,
            )?;
            let dp_mode = cfg.dual_porosity_mode().unwrap();

            let dp_mats: Vec<DualPorosityMaterial> = sel
                .materials
                .par
                .iter()
                .map(|row| {
                    let p = DualPorosityParameters::from_par_row(dp_mode, row)?;
                    Ok(DualPorosityMaterial::new(p)?)
                })
                .collect::<Result<_, CliError>>()?;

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
                )?;
            } else {
                heads.copy_from_slice(&prof.h_old);
                for (i, &h) in heads.iter().enumerate() {
                    theta_mobile[i] = dp_mats[prof.mat_num[i]].evaluate(h)?.theta;
                }
                init_dual_por_equilibrium(
                    dp_mode,
                    &dp_mats,
                    &prof.mat_num,
                    &heads,
                    &theta_mobile,
                    &mut theta_immobile,
                )?;
            }

            let water = WaterState::new_dual_porosity(
                sel.time.t_init,
                heads,
                theta_mobile,
                theta_immobile,
            )?;
            let workspace = WaterWorkspace::new_dual_porosity(n, transition_cap)?;
            Ok((
                WaterMaterials::DualPorosity { materials: dp_mats },
                water,
                workspace,
            ))
        }
        _ => unreachable!("non-water-family mode dispatched to init_water_family"),
    }
}

fn run_water_family(
    deck: &ParsedCaseDeck,
    mode: SimulationMode,
    options: RunOptions,
) -> Result<RunOutput, CliError> {
    let sel = &deck.selector;
    let prof = &deck.profile;
    let n = prof.num_np;

    let mesh = Mesh1D::new(
        prof.x.clone(),
        prof.mat_num.clone(),
        None,
        sel.n_mat,
        0,
        sel.cos_alpha,
    )?;
    let print_targets = build_print_targets(sel);
    let policy = water_policy(sel, retry_factor_non_vapor(sel));
    let sink = vec![0.0; n];

    let (materials, mut water, mut workspace) = init_water_family(deck, mode)?;
    let initial_bottom_head = water.heads()[0];
    let initial_top_head = water.heads()[n - 1];

    let spans: Vec<SpanModel<'_>> = match &materials {
        WaterMaterials::Standard { models, tables } => models
            .iter()
            .zip(tables.iter())
            .map(|(analytic, table)| SpanModel { table, analytic })
            .collect(),
        _ => Vec::new(),
    };
    let model_refs: Vec<&dyn HydraulicModel> = match &materials {
        WaterMaterials::Standard { .. } => spans.iter().map(|s| s as &dyn HydraulicModel).collect(),
        WaterMaterials::Hysteresis { models, .. } => {
            models.iter().map(|m| m as &dyn HydraulicModel).collect()
        }
        WaterMaterials::DualPorosity { materials: dp_mats } => {
            dp_mats.iter().map(|m| m as &dyn HydraulicModel).collect()
        }
    };

    let atm_deck = deck.atmosph.as_ref();
    let atm_rows = atm_deck.map(|a| a.rows.as_slice());
    let schedule = if sel.physics.atm_bc {
        let rows = atm_rows.ok_or(DeckError::MissingRequiredFile {
            file: "ATMOSPH.IN",
            reason: "required when AtmBC is true",
        })?;
        Some(build_water_forcing_schedule(sel, rows)?)
    } else {
        None
    };

    if !sel.physics.atm_bc && (sel.flow.top_inf || sel.flow.bot_inf) {
        let rows = atm_rows.ok_or(DeckError::MissingRequiredFile {
            file: "ATMOSPH.IN",
            reason: "required when TopInf or BotInf is true",
        })?;
        if let Some(first) = rows.first() {
            if first.t_atm <= sel.time.t_init {
                return Err(CliError::Deck(DeckError::InvalidSyntax {
                    file: "ATMOSPH.IN",
                    line: 1,
                    reason: "first tAtm must be greater than tInit".to_string(),
                }));
            }
        }
        for w in rows.windows(2) {
            if w[1].t_atm <= w[0].t_atm {
                return Err(CliError::Deck(DeckError::InvalidSyntax {
                    file: "ATMOSPH.IN",
                    line: 1,
                    reason: "tAtm must be strictly increasing".to_string(),
                }));
            }
        }
    }

    let mut controller = make_controller(sel);
    let mut current_dt = sel.time.dt;
    let mut next_print_idx = 0usize;
    let mut non_atm_event_cursor = 0usize;
    let mut steps_taken = 0usize;
    let mut retries = 0u64;
    let mut last_abs_res = 0.0;
    let mut last_norm_res = 0.0;
    let mut print_times = Vec::with_capacity(print_targets.len());
    let mut tlevel_rows = Vec::with_capacity(print_targets.len());

    while next_print_idx < print_targets.len() {
        if options.max_steps.is_some_and(|m| steps_taken >= m) {
            break;
        }
        let t_cur = water.time();
        let next_print = print_targets[next_print_idx];

        let active_cursor = if sel.physics.atm_bc {
            water.atmospheric().event_cursor
        } else {
            non_atm_event_cursor
        };
        let next_event_time = if let Some(sched) = &schedule {
            sched.events().get(active_cursor).map(|e| e.time)
        } else if sel.flow.top_inf || sel.flow.bot_inf {
            atm_rows.and_then(|rows| rows.get(active_cursor).map(|r| r.t_atm))
        } else {
            None
        };
        let t_fix = next_event_time
            .filter(|&et| et > t_cur + TIME_EPS)
            .map_or(next_print, |et| next_print.min(et));

        let (target_time, step_dt) =
            next_step_window(t_cur, t_fix, current_dt, options.timestep_mode, sel.time.dt);

        let lower = if sel.flow.bot_inf {
            let rows = atm_rows.unwrap();
            let row = &rows[active_cursor.min(rows.len() - 1)];
            if sel.flow.kod_bot > 0 {
                LowerBoundaryMode::FixedHead {
                    head: row.h_b,
                    row: placeholder_row(row.h_b),
                    flux: 0.0,
                }
            } else {
                LowerBoundaryMode::PrescribedFlux { flux: row.r_b }
            }
        } else {
            static_lower_boundary(sel, initial_bottom_head)
        };

        let upper = if sel.physics.atm_bc {
            let atm = atm_deck.unwrap();
            let row = &atm.rows[active_cursor.min(atm.rows.len() - 1)];
            let demand = row.prec.abs() - row.r_soil.abs();
            let critical_head = if demand >= 0.0 {
                atm.h_crit_s
            } else {
                -row.h_crit_a.abs()
            };
            UpperBoundary::Atmospheric { critical_head }
        } else if sel.flow.top_inf {
            let rows = atm_rows.unwrap();
            let row = &rows[active_cursor.min(rows.len() - 1)];
            if sel.flow.kod_top > 0 {
                UpperBoundary::Head {
                    head: row.h_t,
                    row: placeholder_row(row.h_t),
                    flux: 0.0,
                }
            } else {
                let top_row = water_upper_flux_row(deck, &materials, &water, step_dt, sink[n - 1])?;
                UpperBoundary::Flux {
                    flux: row.prec.abs() - row.r_soil.abs(),
                    row: top_row,
                }
            }
        } else if sel.flow.kod_top > 0 {
            UpperBoundary::Head {
                head: initial_top_head,
                row: placeholder_row(initial_top_head),
                flux: 0.0,
            }
        } else {
            let top_row = water_upper_flux_row(deck, &materials, &water, step_dt, sink[n - 1])?;
            UpperBoundary::Flux {
                flux: -sel.flow.r_top,
                row: top_row,
            }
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

        let step_res = if let Some(sched) = &schedule {
            if sel.flow.w_layer {
                advance_atmospheric_step(&mut water, &mut workspace, input, policy, sched)
            } else {
                advance_atmospheric_step_with_runoff(
                    &mut water,
                    &mut workspace,
                    input,
                    policy,
                    sched,
                    sel.x_conv,
                )
            }
        } else {
            advance_water_step(&mut water, &mut workspace, input, policy)
        };
        let report = match step_res {
            Ok(report) => report,
            Err(err @ WaterStepError::Linear(_))
                if options.timestep_mode == TimestepMode::Adaptive
                    && policy.retry_factor > 1.0
                    && step_dt / policy.retry_factor >= sel.time.dt_min =>
            {
                let next_dt = (step_dt / policy.retry_factor).max(sel.time.dt_min);
                let (_, next_effective_dt) =
                    next_step_window(t_cur, t_fix, next_dt, options.timestep_mode, sel.time.dt);
                if next_effective_dt < step_dt {
                    current_dt = next_dt;
                    retries += 1;
                    continue;
                }
                return Err(err.into());
            }
            Err(err) => return Err(err.into()),
        };
        steps_taken += 1;
        retries += report.retries as u64;
        last_abs_res = report.balance.absolute_residual;
        last_norm_res = report.balance.normalized_residual;

        let accepted_time = report.accepted_time;
        let accepted_dt = report.timestep;
        let step_iters = report.iterations;
        let step_retries = report.retries;
        let v_bot = report.face_fluxes[0];
        let v_top = report.face_fluxes[n];
        let storage_chg = report.balance.storage_change;

        if !sel.physics.atm_bc && (sel.flow.top_inf || sel.flow.bot_inf) {
            if let Some(rows) = atm_rows {
                while non_atm_event_cursor + 1 < rows.len()
                    && accepted_time >= rows[non_atm_event_cursor].t_atm - TIME_EPS
                {
                    non_atm_event_cursor += 1;
                }
            }
        }

        let kod_top = if sel.physics.atm_bc {
            match water.atmospheric().upper_mode {
                hydrus_core::UpperBoundaryMode::AtmosphericFlux => -4,
                hydrus_core::UpperBoundaryMode::PondedHead => 4,
            }
        } else {
            sel.flow.kod_top
        };

        while next_print_idx < print_targets.len()
            && accepted_time >= print_targets[next_print_idx] - TIME_EPS
        {
            print_times.push(PrintTimeSummary {
                time: accepted_time,
                top_head: water.heads()[n - 1],
                bottom_head: water.heads()[0],
                top_theta: water.water_contents()[n - 1],
                bottom_theta: water.water_contents()[0],
                top_temp_c: None,
                bottom_temp_c: None,
                v_top,
                v_bot,
            });
            tlevel_rows.push(TLevelTableRow {
                time: accepted_time,
                dt: accepted_dt,
                iterations: step_iters as u64,
                kod_top,
                h_top: water.heads()[n - 1],
                v_top,
                v_bot,
                storage_chg,
            });
            next_print_idx += 1;
        }

        if next_print_idx < print_targets.len() && options.timestep_mode == TimestepMode::Adaptive {
            let next_p = print_targets[next_print_idx];
            let c_cursor = if sel.physics.atm_bc {
                water.atmospheric().event_cursor
            } else {
                non_atm_event_cursor
            };
            let next_ev = if let Some(sched) = &schedule {
                sched.events().get(c_cursor).map(|e| e.time)
            } else if sel.flow.top_inf || sel.flow.bot_inf {
                atm_rows.and_then(|rows| rows.get(c_cursor).map(|r| r.t_atm))
            } else {
                None
            };
            let next_t_fix = next_ev
                .filter(|&et| et > accepted_time + TIME_EPS)
                .map_or(next_p, |et| next_p.min(et));
            current_dt = controller.next_timestep(
                accepted_dt,
                step_retries,
                step_iters,
                accepted_time,
                next_t_fix,
            );
        }
    }

    let final_k: Vec<f64> = water
        .heads()
        .iter()
        .enumerate()
        .map(|(i, &h)| {
            materials
                .evaluate_node(prof.mat_num[i], i, h, Some(&water))
                .map(|e| e.conductivity)
        })
        .collect::<Result<_, _>>()?;
    let final_v = nodal_darcy_velocities(prof.x.as_slice(), water.heads(), &final_k, sel.cos_alpha);
    let profile_rows = build_profile_rows(
        &prof.x,
        water.heads(),
        water.water_contents(),
        None,
        &final_v,
    );

    let acc = water.accounting();
    let balance = BalanceSummary {
        cumulative_storage_change: acc.cumulative_storage_change,
        cumulative_boundary_flux: acc.cumulative_boundary_flux,
        cumulative_sink: acc.cumulative_sink,
        final_absolute_residual: last_abs_res,
        final_normalized_residual: last_norm_res,
    };
    let summary = build_summary_parts(
        deck,
        mode,
        options,
        &water,
        None,
        retries,
        balance,
        print_times,
        None,
    );
    Ok(RunOutput {
        summary,
        profile_rows,
        tlevel_rows,
    })
}

fn water_upper_flux_row(
    deck: &ParsedCaseDeck,
    materials: &WaterMaterials,
    water: &WaterState,
    dt: f64,
    sink_top: f64,
) -> Result<BoundaryRow, CliError> {
    let prof = &deck.profile;
    let n = prof.num_np;
    let h_top = water.heads()[n - 1];
    let h_prev = water.heads()[n - 2];
    let eval_top = materials.evaluate_node(prof.mat_num[n - 1], n - 1, h_top, Some(water))?;
    let eval_prev = materials.evaluate_node(prof.mat_num[n - 2], n - 2, h_prev, Some(water))?;
    let mut combined_sink_top = sink_top;
    if let (WaterMaterials::DualPorosity { materials: dp_mats }, Some(th_im)) =
        (materials, water.immobile_water_contents())
    {
        let dp_mode = hydrus_core::hydraulics::DualPorosityMode::from_legacy_model(
            deck.selector.materials.raw_i_model,
        )?;
        let mut imm_sink = [0.0];
        let mut imm_th = [0.0];
        hydrus_core::hydraulics::evaluate_dual_porosity_into(
            dp_mode,
            std::slice::from_ref(&dp_mats[prof.mat_num[n - 1]]),
            &[0],
            &[prof.x[n - 1]],
            &[water.water_contents()[n - 1]],
            &[th_im[n - 1]],
            &[h_top],
            dt,
            None,
            &mut imm_sink,
            &mut imm_th,
        )?;
        combined_sink_top += imm_sink[0];
    }
    Ok(richards_upper_flux_row(
        prof.x[n - 1],
        prof.x[n - 2],
        h_top,
        eval_top.conductivity,
        eval_prev.conductivity,
        eval_top.capacity,
        dt,
        deck.selector.cos_alpha,
        combined_sink_top,
    ))
}

fn current_upper_flux_row(
    ctx: &CommonRunContext<'_>,
    water: &WaterState,
    dt: f64,
    sink_top: f64,
) -> Result<BoundaryRow, CliError> {
    let n = ctx.n;
    let h_top = water.heads()[n - 1];
    let h_prev = water.heads()[n - 2];
    let eval_top = ctx.span.evaluate(h_top)?;
    let eval_prev = ctx.span.evaluate(h_prev)?;
    Ok(richards_upper_flux_row(
        ctx.deck.profile.x[n - 1],
        ctx.deck.profile.x[n - 2],
        h_top,
        eval_top.conductivity,
        eval_prev.conductivity,
        eval_top.capacity,
        dt,
        ctx.deck.selector.cos_alpha,
        sink_top,
    ))
}

fn parse_heat_config_input(
    sel: &SelectorDeck,
) -> Result<(HeatConfigInput, &hydrus_core::deck::SelectorHeat), CliError> {
    let heat = sel
        .heat
        .as_ref()
        .ok_or(CliError::Deck(DeckError::MissingBlock {
            file: "SELECTOR.IN",
            block: "TempIn",
        }))?;
    if heat.i_campbell != 0 && heat.i_campbell != 1 {
        return Err(CliError::Deck(DeckError::UnsupportedFeature {
            file: "SELECTOR.IN",
            field: "iCampbell",
            value: heat.i_campbell.to_string(),
        }));
    }
    let input = HeatConfigInput {
        l_vapor: sel.physics.l_vapor,
        l_en_bal: false,
        i_dual_por: sel.materials.i_dual_por,
        l_w_dep: sel.physics.l_w_dep,
        i_model: sel.materials.i_model,
        domain_count: sel.n_mat,
        k_top_t: heat.k_top_t,
        t_period: heat.t_period,
        k_bot_t: heat.k_bot_t,
        campbell: heat.i_campbell == 1,
    };
    Ok((input, heat))
}

fn run_heat_only(ctx: &CommonRunContext<'_>) -> Result<RunOutput, CliError> {
    let sel = &ctx.deck.selector;
    let prof = &ctx.deck.profile;
    let n = ctx.n;
    let (heat_input, heat) = parse_heat_config_input(sel)?;
    let material = TempMaterial::from_tpar(heat.t_par[0]);
    let velocity0 = nodal_darcy_velocities(&prof.x, &prof.h_old, ctx.k0, sel.cos_alpha);

    let mut driver = HeatWaterDriver::new(
        heat_input,
        &prof.x,
        &prof.mat_num,
        &[material],
        sel.time.t_init,
        prof.temp_o.clone(),
        &velocity0,
    )?;

    let policy = water_policy(sel, retry_factor_non_vapor(sel));
    let models: [&dyn HydraulicModel; 1] = [ctx.span];
    let sink = vec![0.0; n];
    let mut water = WaterState::new(sel.time.t_init, prof.h_old.clone(), ctx.theta0.to_vec())?;
    let mut workspace = WaterWorkspace::new(n)?;
    let lower = static_lower_boundary(sel, prof.h_old[0]);
    let coupled = CoupledHeatInput {
        top_temperature: heat.t_top,
        bottom_temperature: heat.t_bot,
        x_conv: sel.x_conv,
        t_conv: sel.t_conv,
        minimum_pivot: MINIMUM_PIVOT,
    };

    let mut controller = make_controller(sel);
    let mut current_dt = sel.time.dt;
    let mut next_print_idx = 0usize;
    let mut steps_taken = 0usize;
    let mut retries = 0u64;
    let mut last_abs_res = 0.0;
    let mut last_norm_res = 0.0;
    let mut print_times = Vec::with_capacity(ctx.print_targets.len());
    let mut tlevel_rows = Vec::with_capacity(ctx.print_targets.len());

    while next_print_idx < ctx.print_targets.len() {
        if ctx.options.max_steps.is_some_and(|m| steps_taken >= m) {
            break;
        }
        let t_cur = water.time();
        let next_print = ctx.print_targets[next_print_idx];
        let (target_time, step_dt) = next_step_window(
            t_cur,
            next_print,
            current_dt,
            ctx.options.timestep_mode,
            sel.time.dt,
        );

        let upper = if sel.flow.kod_top > 0 {
            UpperBoundary::Head {
                head: prof.h_old[n - 1],
                row: placeholder_row(prof.h_old[n - 1]),
                flux: 0.0,
            }
        } else {
            let top_row = current_upper_flux_row(ctx, &water, step_dt, sink[n - 1])?;
            UpperBoundary::Flux {
                flux: -sel.flow.r_top,
                row: top_row,
            }
        };

        let prev_acc = water.accounting();
        let report = driver.step(
            &mut water,
            &mut workspace,
            WaterStepInput {
                mesh: ctx.mesh,
                materials: &models,
                sink: &sink,
                root_uptake: None,
                timestep: step_dt,
                target_time,
                face_averaging: FaceAveraging::Arithmetic,
                lower,
                upper,
            },
            policy,
            coupled,
        )?;
        steps_taken += 1;
        retries += report.water_retries as u64;

        let new_acc = water.accounting();
        let step_storage = new_acc.cumulative_storage_change - prev_acc.cumulative_storage_change;
        let step_bflux = new_acc.cumulative_boundary_flux - prev_acc.cumulative_boundary_flux;
        let step_sink = new_acc.cumulative_sink - prev_acc.cumulative_sink;
        last_abs_res = (step_storage - (step_bflux - step_sink)).abs();
        let scale = step_storage
            .abs()
            .max(step_bflux.abs())
            .max(step_sink.abs());
        last_norm_res = if scale == 0.0 {
            last_abs_res
        } else {
            last_abs_res / scale
        };

        if next_print_idx < ctx.print_targets.len()
            && report.accepted_time >= ctx.print_targets[next_print_idx] - TIME_EPS
        {
            let cur_k: Vec<f64> = water
                .heads()
                .iter()
                .map(|&h| ctx.span.evaluate(h).map(|e| e.conductivity))
                .collect::<Result<_, _>>()?;
            let cur_v = nodal_darcy_velocities(&prof.x, water.heads(), &cur_k, sel.cos_alpha);
            let v_bot = cur_v[0];
            let v_top = cur_v[n - 1];
            let temps = driver.state().temperatures();

            while next_print_idx < ctx.print_targets.len()
                && report.accepted_time >= ctx.print_targets[next_print_idx] - TIME_EPS
            {
                print_times.push(PrintTimeSummary {
                    time: report.accepted_time,
                    top_head: water.heads()[n - 1],
                    bottom_head: water.heads()[0],
                    top_theta: water.water_contents()[n - 1],
                    bottom_theta: water.water_contents()[0],
                    top_temp_c: Some(temps[n - 1]),
                    bottom_temp_c: Some(temps[0]),
                    v_top,
                    v_bot,
                });
                tlevel_rows.push(TLevelTableRow {
                    time: report.accepted_time,
                    dt: report.timestep,
                    iterations: report.water_iterations as u64,
                    kod_top: sel.flow.kod_top,
                    h_top: water.heads()[n - 1],
                    v_top,
                    v_bot,
                    storage_chg: step_storage,
                });
                next_print_idx += 1;
            }
        }

        if next_print_idx < ctx.print_targets.len()
            && ctx.options.timestep_mode == TimestepMode::Adaptive
        {
            current_dt = controller.next_timestep(
                report.timestep,
                report.water_retries,
                report.water_iterations,
                report.accepted_time,
                ctx.print_targets[next_print_idx],
            );
        }
    }

    let final_k: Vec<f64> = water
        .heads()
        .iter()
        .map(|&h| ctx.span.evaluate(h).map(|e| e.conductivity))
        .collect::<Result<_, _>>()?;
    let final_v = nodal_darcy_velocities(&prof.x, water.heads(), &final_k, sel.cos_alpha);
    let temps = driver.state().temperatures();
    let profile_rows = build_profile_rows(
        &prof.x,
        water.heads(),
        water.water_contents(),
        Some(temps),
        &final_v,
    );

    let acc = water.accounting();
    let balance = BalanceSummary {
        cumulative_storage_change: acc.cumulative_storage_change,
        cumulative_boundary_flux: acc.cumulative_boundary_flux,
        cumulative_sink: acc.cumulative_sink,
        final_absolute_residual: last_abs_res,
        final_normalized_residual: last_norm_res,
    };
    let summary = build_summary(
        ctx,
        &water,
        Some(temps),
        retries,
        balance,
        print_times,
        None,
    );
    Ok(RunOutput {
        summary,
        profile_rows,
        tlevel_rows,
    })
}

fn vapor_step_balance(x: &[f64], step: &VaporStepReport) -> (f64, f64, f64, f64) {
    let n = x.len();
    let mut storage_change = 0.0;
    for i in 0..n {
        let dx = if i == 0 {
            0.5 * (x[1] - x[0])
        } else if i == n - 1 {
            0.5 * (x[n - 1] - x[n - 2])
        } else {
            0.5 * (x[i + 1] - x[i - 1])
        };
        let d_liq = step.liquid_contents_new[i] - step.liquid_contents_old[i];
        let d_vap = step.vapor_contents_new[i] - step.vapor_contents_old[i];
        storage_change += dx * (d_liq + d_vap);
    }
    let boundary_flux = (step.total_face_fluxes[0] - step.total_face_fluxes[n]) * step.timestep;
    let abs_res = (storage_change - boundary_flux).abs();
    let scale = storage_change.abs().max(boundary_flux.abs());
    let norm_res = if scale == 0.0 {
        abs_res
    } else {
        abs_res / scale
    };
    (storage_change, boundary_flux, abs_res, norm_res)
}

fn build_vapor_driver<'a>(
    ctx: &CommonRunContext<'a>,
    top_temperature: f64,
    bottom_temperature: f64,
) -> Result<(VaporWaterHeatDriver, CoupledHeatInput), CliError> {
    let sel = &ctx.deck.selector;
    let prof = &ctx.deck.profile;
    let (heat_input, heat) = parse_heat_config_input(sel)?;
    let material = TempMaterial::from_tpar(heat.t_par[0]);
    let vg_par = &sel.materials.par[0];

    let config = VaporConfig::new(VaporConfigInput {
        heat: heat_input,
        water_enabled: true,
        heat_enabled: true,
        i_enhanc: 1,
        hysteresis: sel.materials.i_hyst,
        chemistry: sel.physics.l_chem,
        density_coupling: false,
        centrifugal: sel.l_centrif,
        top_temperature,
        bottom_temperature,
        x_conv: sel.x_conv,
        t_conv: sel.t_conv,
    })?;

    let primitive = VaporPrimitiveInput {
        heads: &prof.h_old,
        temperatures: &prof.temp_o,
        liquid_water_contents: ctx.theta0,
        liquid_conductivities: ctx.k0,
        liquid_capacities: ctx.cap0,
        material_indices: &prof.mat_num,
        saturated_water_contents: &[vg_par[1]],
        x_conv: sel.x_conv,
        t_conv: sel.t_conv,
    };

    let driver = VaporWaterHeatDriver::new(
        config,
        VaporStateInput {
            primitive,
            coordinates: &prof.x,
            gravity: sel.cos_alpha,
            initial_head_predictor: &prof.h_old,
            initialization_timestep: sel.time.dt,
            time: sel.time.t_init,
        },
        &prof.mat_num,
        &[material],
    )?;

    let coupled = CoupledHeatInput {
        top_temperature,
        bottom_temperature,
        x_conv: sel.x_conv,
        t_conv: sel.t_conv,
        minimum_pivot: MINIMUM_PIVOT,
    };

    Ok((driver, coupled))
}

fn vapor_initial_velocities(ctx: &CommonRunContext<'_>) -> Result<Vec<f64>, CliError> {
    let sel = &ctx.deck.selector;
    let prof = &ctx.deck.profile;
    let n = ctx.n;
    let vg_par = &sel.materials.par[0];
    let primitive = VaporPrimitiveInput {
        heads: &prof.h_old,
        temperatures: &prof.temp_o,
        liquid_water_contents: ctx.theta0,
        liquid_conductivities: ctx.k0,
        liquid_capacities: ctx.cap0,
        material_indices: &prof.mat_num,
        saturated_water_contents: &[vg_par[1]],
        x_conv: sel.x_conv,
        t_conv: sel.t_conv,
    };
    let props = hydrus_core::heat::vapor::kernels::evaluate(&primitive)?;
    let obs = observe_vapor(&VaporObservationInput {
        time: sel.time.t_init,
        coordinates: &prof.x,
        heads: &prof.h_old,
        temperatures: &prof.temp_o,
        liquid_conductivities: ctx.k0,
        liquid_thermal_conductivities: &props.liquid_thermal_conductivities,
        vapor_head_conductivities: &props.vapor_head_conductivities,
        vapor_thermal_conductivities: &props.vapor_thermal_conductivities,
        top_liquid_new: ctx.theta0[n - 1],
        top_liquid_old: ctx.theta0[n - 1],
        top_sink: 0.0,
        timestep: sel.time.dt,
        gravity: sel.cos_alpha,
    })?;
    let mut v_total = vec![0.0; n];
    for row in obs.rows {
        v_total[row.rust_index] = row.v_total;
    }
    Ok(v_total)
}

fn run_vapor_coupled(ctx: &CommonRunContext<'_>) -> Result<RunOutput, CliError> {
    let sel = &ctx.deck.selector;
    let prof = &ctx.deck.profile;
    let n = ctx.n;
    let heat = sel.heat.as_ref().unwrap();

    let (mut driver, coupled) = build_vapor_driver(ctx, heat.t_top, heat.t_bot)?;
    let policy = water_policy(sel, 3.0);
    let models: [&dyn HydraulicModel; 1] = [ctx.span];
    let source = [VaporSourceMaterial {
        model: ctx.analytic,
        table: Some(ctx.tables),
    }];
    let sink = vec![0.0; n];
    let mut water = WaterState::new(sel.time.t_init, prof.h_old.clone(), ctx.theta0.to_vec())?;
    let mut workspace = WaterWorkspace::new(n)?;
    let lower = static_lower_boundary(sel, prof.h_old[0]);

    let mut controller = make_controller(sel);
    let mut current_dt = sel.time.dt;
    let mut next_print_idx = 0usize;
    let mut steps_taken = 0usize;
    let mut retries = 0u64;
    let mut cum_storage = 0.0;
    let mut cum_bflux = 0.0;
    let mut last_abs_res = 0.0;
    let mut last_norm_res = 0.0;
    let mut last_step: Option<VaporStepReport> = None;
    let mut print_times = Vec::with_capacity(ctx.print_targets.len());
    let mut tlevel_rows = Vec::with_capacity(ctx.print_targets.len());

    while next_print_idx < ctx.print_targets.len() {
        if ctx.options.max_steps.is_some_and(|m| steps_taken >= m) {
            break;
        }
        let t_cur = water.time();
        let next_print = ctx.print_targets[next_print_idx];
        let (target_time, step_dt) = next_step_window(
            t_cur,
            next_print,
            current_dt,
            ctx.options.timestep_mode,
            sel.time.dt,
        );
        let upper = if sel.flow.kod_top > 0 {
            UpperBoundary::Head {
                head: prof.h_old[n - 1],
                row: placeholder_row(prof.h_old[n - 1]),
                flux: 0.0,
            }
        } else {
            UpperBoundary::Flux {
                flux: -sel.flow.r_top,
                row: placeholder_row(0.0),
            }
        };

        let report = driver.step(
            &mut water,
            &mut workspace,
            WaterStepInput {
                mesh: ctx.mesh,
                materials: &models,
                sink: &sink,
                root_uptake: None,
                timestep: step_dt,
                target_time,
                face_averaging: FaceAveraging::Arithmetic,
                lower,
                upper,
            },
            policy,
            &source,
            coupled,
        )?;
        steps_taken += 1;
        retries += report.restarts as u64;
        let (step_storage, step_bflux, abs_res, norm_res) = vapor_step_balance(&prof.x, &report);
        cum_storage += step_storage;
        cum_bflux += step_bflux;
        last_abs_res = abs_res;
        last_norm_res = norm_res;

        if next_print_idx < ctx.print_targets.len()
            && report.accepted_time >= ctx.print_targets[next_print_idx] - TIME_EPS
        {
            let fluxes =
                t_level_fluxes_for_step(driver.state(), &report, &prof.x, &sink, sel.cos_alpha)?;
            let temps = driver.state().snapshot().temperatures;
            let iters = report.passes[1].iterations as u64;
            while next_print_idx < ctx.print_targets.len()
                && report.accepted_time >= ctx.print_targets[next_print_idx] - TIME_EPS
            {
                print_times.push(PrintTimeSummary {
                    time: report.accepted_time,
                    top_head: water.heads()[n - 1],
                    bottom_head: water.heads()[0],
                    top_theta: water.water_contents()[n - 1],
                    bottom_theta: water.water_contents()[0],
                    top_temp_c: Some(temps[n - 1]),
                    bottom_temp_c: Some(temps[0]),
                    v_top: fluxes.v_top,
                    v_bot: fluxes.v_bot,
                });
                tlevel_rows.push(TLevelTableRow {
                    time: report.accepted_time,
                    dt: report.timestep,
                    iterations: iters,
                    kod_top: sel.flow.kod_top,
                    h_top: water.heads()[n - 1],
                    v_top: fluxes.v_top,
                    v_bot: fluxes.v_bot,
                    storage_chg: step_storage,
                });
                next_print_idx += 1;
            }
        }

        let accepted_dt = report.timestep;
        let accepted_time = report.accepted_time;
        let step_retries = report.restarts;
        let step_iters = report.passes[1].iterations;
        last_step = Some(report);

        if next_print_idx < ctx.print_targets.len()
            && ctx.options.timestep_mode == TimestepMode::Adaptive
        {
            current_dt = controller.next_timestep(
                accepted_dt,
                step_retries,
                step_iters,
                accepted_time,
                ctx.print_targets[next_print_idx],
            );
        }
    }

    let final_v = if let Some(step) = &last_step {
        let obs = observe_step(driver.state(), step, &prof.x, &sink, sel.cos_alpha)?;
        let mut v_total = vec![0.0; n];
        for row in obs.rows {
            v_total[row.rust_index] = row.v_total;
        }
        v_total
    } else {
        vapor_initial_velocities(ctx)?
    };
    let temps = driver.state().snapshot().temperatures;
    let profile_rows = build_profile_rows(
        &prof.x,
        water.heads(),
        water.water_contents(),
        Some(temps),
        &final_v,
    );
    let balance = BalanceSummary {
        cumulative_storage_change: cum_storage,
        cumulative_boundary_flux: cum_bflux,
        cumulative_sink: 0.0,
        final_absolute_residual: last_abs_res,
        final_normalized_residual: last_norm_res,
    };
    let summary = build_summary(
        ctx,
        &water,
        Some(temps),
        retries,
        balance,
        print_times,
        None,
    );
    Ok(RunOutput {
        summary,
        profile_rows,
        tlevel_rows,
    })
}

fn run_vapor_met(ctx: &CommonRunContext<'_>) -> Result<RunOutput, CliError> {
    let sel = &ctx.deck.selector;
    let prof = &ctx.deck.profile;
    let n = ctx.n;

    let atm_deck = ctx
        .deck
        .atmosph
        .as_ref()
        .ok_or(DeckError::MissingRequiredFile {
            file: "ATMOSPH.IN",
            reason: "required when lMeteo/AtmBC is true",
        })?;
    let (meteo_config, meteo_records) =
        ctx.deck
            .meteo
            .as_ref()
            .ok_or(DeckError::MissingRequiredFile {
                file: "Meteo.in",
                reason: "required when lMeteo is true",
            })?;

    let atm_records: Vec<AtmosphericRecord> = atm_deck
        .rows
        .iter()
        .map(|r| AtmosphericRecord {
            t_atm: r.t_atm,
            precipitation: r.prec,
        })
        .collect();
    let forcing = MetForcing::new(
        meteo_config,
        meteo_records,
        &atm_records,
        sel.x_conv,
        sel.t_conv,
    )?;
    let rate_unit = format!("{}/{}", sel.length_unit, sel.time_unit);
    let schedule = forcing.schedule(ForcingUnits {
        time: if sel.time_unit.trim().is_empty() {
            "h"
        } else {
            sel.time_unit.trim()
        },
        water_depth_rate: &rate_unit,
    })?;

    let (heat_input, heat) = parse_heat_config_input(sel)?;
    let energy_heat = if meteo_config.l_en_bal {
        Some(HeatConfig::new_energy_balance(HeatConfigInput {
            l_en_bal: true,
            ..heat_input
        })?)
    } else {
        None
    };

    let top_temperatures = forcing.top_temperatures();
    let (mut driver, base_coupled) = build_vapor_driver(ctx, top_temperatures[0], heat.t_bot)?;
    let policy = water_policy(sel, 3.0);
    let models: [&dyn HydraulicModel; 1] = [ctx.span];
    let source = [VaporSourceMaterial {
        model: ctx.analytic,
        table: Some(ctx.tables),
    }];
    let sink = vec![0.0; n];
    let mut water = WaterState::new(sel.time.t_init, prof.h_old.clone(), ctx.theta0.to_vec())?;
    let mut workspace = WaterWorkspace::new(n)?;
    let lower = static_lower_boundary(sel, prof.h_old[0]);
    let coupling = hydrus_core::forcing::VaporAtmosphericCoupling::new(sel.x_conv)?;
    let mut atmo = hydrus_core::atmospheric::VaporAtmosphericState::new();

    let mut controller = make_controller(sel);
    let base_dt_max = sel.time.dt_max;
    let mut current_dt = sel.time.dt;
    let mut next_print_idx = 0usize;
    let mut steps_taken = 0usize;
    let mut retries = 0u64;
    let mut cum_storage = 0.0;
    let mut cum_bflux = 0.0;
    let mut last_abs_res = 0.0;
    let mut last_norm_res = 0.0;
    let mut last_step: Option<VaporStepReport> = None;
    let mut last_enbal: Option<EnergyBalanceSummary> = None;
    let mut print_times = Vec::with_capacity(ctx.print_targets.len());
    let mut tlevel_rows = Vec::with_capacity(ctx.print_targets.len());

    while next_print_idx < ctx.print_targets.len() {
        if ctx.options.max_steps.is_some_and(|m| steps_taken >= m) {
            break;
        }
        let t_cur = water.time();
        let next_print = ctx.print_targets[next_print_idx];
        let next_event = schedule.events().get(atmo.event_cursor).map(|e| e.time);
        let t_fix = next_event
            .filter(|&et| et > t_cur + TIME_EPS)
            .map_or(next_print, |et| next_print.min(et));

        let (target_time, step_dt) = next_step_window(
            t_cur,
            t_fix,
            current_dt,
            ctx.options.timestep_mode,
            sel.time.dt,
        );
        let active_row = &atm_deck.rows[atmo.event_cursor.min(atm_deck.rows.len() - 1)];
        let h_crit_a = -active_row.h_crit_a.abs();
        let t_top = top_temperatures[atmo.event_cursor];
        let coupled = CoupledHeatInput {
            top_temperature: t_top,
            ..base_coupled
        };
        let input = WaterStepInput {
            mesh: ctx.mesh,
            materials: &models,
            sink: &sink,
            root_uptake: None,
            timestep: step_dt,
            target_time,
            face_averaging: FaceAveraging::Arithmetic,
            lower,
            upper: UpperBoundary::Atmospheric {
                critical_head: h_crit_a,
            },
        };

        let report = if let Some(enbal_heat) = energy_heat {
            driver.step_atmospheric_energy_balance(
                &mut water,
                &mut workspace,
                input,
                policy,
                &schedule,
                atmo,
                coupling,
                t_top,
                &source,
                coupled,
                hydrus_core::heat::vapor::driver::EnergyBalanceInput {
                    forcing: &forcing,
                    meteo: meteo_config,
                    heat: enbal_heat,
                    t_init: sel.time.t_init,
                },
            )?
        } else {
            driver.step_atmospheric(
                &mut water,
                &mut workspace,
                input,
                policy,
                &schedule,
                atmo,
                coupling,
                t_top,
                &source,
                coupled,
            )?
        };

        steps_taken += 1;
        atmo = report.state;
        let step = report.step;
        retries += step.restarts as u64;
        let (step_storage, step_bflux, abs_res, norm_res) = vapor_step_balance(&prof.x, &step);
        cum_storage += step_storage;
        cum_bflux += step_bflux;
        last_abs_res = abs_res;
        last_norm_res = norm_res;

        if let Some(eb) = report.energy_balance {
            let row = eb.meteo_out;
            last_enbal = Some(EnergyBalanceSummary {
                last_rns: f64::from(row.rns),
                last_rnl: f64::from(row.rnl),
                last_rn: f64::from(row.rn),
                last_sens_flux: f64::from(row.sens_flux),
                last_lat_evap: f64::from(row.lat_evap),
                last_heat_fl: f64::from(row.heat_fl),
                last_balance: f64::from(row.balance),
            });
            let dt_max_t = f64::from(eb.dt_max_t[1]);
            if dt_max_t.is_finite() && dt_max_t > 0.0 {
                controller.dt_max = base_dt_max.min(dt_max_t).max(controller.dt_min);
            }
        }

        if next_print_idx < ctx.print_targets.len()
            && step.accepted_time >= ctx.print_targets[next_print_idx] - TIME_EPS
        {
            let fluxes =
                t_level_fluxes_for_step(driver.state(), &step, &prof.x, &sink, sel.cos_alpha)?;
            let temps = driver.state().snapshot().temperatures;
            let iters = step.passes[1].iterations as u64;
            while next_print_idx < ctx.print_targets.len()
                && step.accepted_time >= ctx.print_targets[next_print_idx] - TIME_EPS
            {
                print_times.push(PrintTimeSummary {
                    time: step.accepted_time,
                    top_head: water.heads()[n - 1],
                    bottom_head: water.heads()[0],
                    top_theta: water.water_contents()[n - 1],
                    bottom_theta: water.water_contents()[0],
                    top_temp_c: Some(temps[n - 1]),
                    bottom_temp_c: Some(temps[0]),
                    v_top: fluxes.v_top,
                    v_bot: fluxes.v_bot,
                });
                tlevel_rows.push(TLevelTableRow {
                    time: step.accepted_time,
                    dt: step.timestep,
                    iterations: iters,
                    kod_top: i32::from(atmo.kod_top),
                    h_top: water.heads()[n - 1],
                    v_top: fluxes.v_top,
                    v_bot: fluxes.v_bot,
                    storage_chg: step_storage,
                });
                next_print_idx += 1;
            }
        }

        let accepted_dt = step.timestep;
        let accepted_time = step.accepted_time;
        let step_retries = step.restarts;
        let step_iters = step.passes[1].iterations;
        last_step = Some(step);

        if next_print_idx < ctx.print_targets.len()
            && ctx.options.timestep_mode == TimestepMode::Adaptive
        {
            let next_p = ctx.print_targets[next_print_idx];
            let next_ev = schedule.events().get(atmo.event_cursor).map(|e| e.time);
            let next_t_fix = next_ev
                .filter(|&et| et > accepted_time + TIME_EPS)
                .map_or(next_p, |et| next_p.min(et));
            current_dt = controller.next_timestep(
                accepted_dt,
                step_retries,
                step_iters,
                accepted_time,
                next_t_fix,
            );
        }
    }

    let final_v = if let Some(step) = &last_step {
        let obs = observe_step(driver.state(), step, &prof.x, &sink, sel.cos_alpha)?;
        let mut v_total = vec![0.0; n];
        for row in obs.rows {
            v_total[row.rust_index] = row.v_total;
        }
        v_total
    } else {
        vapor_initial_velocities(ctx)?
    };
    let temps = driver.state().snapshot().temperatures;
    let profile_rows = build_profile_rows(
        &prof.x,
        water.heads(),
        water.water_contents(),
        Some(temps),
        &final_v,
    );
    let balance = BalanceSummary {
        cumulative_storage_change: cum_storage,
        cumulative_boundary_flux: cum_bflux,
        cumulative_sink: 0.0,
        final_absolute_residual: last_abs_res,
        final_normalized_residual: last_norm_res,
    };
    let summary = build_summary(
        ctx,
        &water,
        Some(temps),
        retries,
        balance,
        print_times,
        last_enbal,
    );
    Ok(RunOutput {
        summary,
        profile_rows,
        tlevel_rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("hydrus_cli_test_{tag}_{nanos}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn base_water_selector(extra_flags: &str) -> String {
        format!(
            "\
Pcp_File_Version=4
*** BLOCK A: BASIC INFORMATION *****************************************
test water deck
unit test
LUnit TUnit MUnit
cm
hours
kg
lWat lChem lTemp SinkF lRoot ShortO lWDep lScreen AtmBC lEquil
{extra_flags}
lSnow lHP1 lMeteo lVapor lActiveU lFluxes
f f f f f f
NMat NLay CosAlpha
1 1 1
*** BLOCK B: WATER FLOW INFORMATION ************************************
MaxIt TolTh TolH
20 0.001 1
TopInf WLayer KodTop InitCond
f f 1 f
BotInf qGWLF FreeD SeepF KodBot DrainF hSeep
f f f f 1 f 0
hTab1 hTabN
0.0001 100
Model Hysteresis
0 0
thr ths Alfa n Ks l
0.08 0.43 0.015 1.875 0.43 0.5
*** BLOCK C: TIME INFORMATION ******************************************
dt dtMin dtMax DMul DMul2 ItMin ItMax MPL
0.1 0.01 0.5 1.2 0.5 1 20 1
tInit tMax
0 0.2
lPrintD nPrintSteps tPrintInterval lEnter
f 1 0.2 f
TPrint(1...MPL)
0.2
*** END OF INPUT FILE 'SELECTOR.IN' ************************************
"
        )
    }

    fn base_water_profile() -> &'static str {
        "\
Pcp_File_Version=4
1
test profile
3 0 0 1 x h Mat Lay Beta Axz Bxz Dxz
1 0.0 -10.0 1 1 0.0 1.0 1.0 1.0
2 -1.0 -10.0 1 1 0.0 1.0 1.0 1.0
3 -2.0 -10.0 1 1 0.0 1.0 1.0 1.0
0
"
    }

    #[test]
    fn water_only_synthetic_case_runs_end_to_end() {
        let dir = temp_dir("water_only");
        fs::write(
            dir.join("SELECTOR.IN"),
            base_water_selector("t f f f f f f f f f"),
        )
        .unwrap();
        fs::write(dir.join("PROFILE.DAT"), base_water_profile()).unwrap();

        let out = run_case_dir(&dir, RunOptions::default()).unwrap();
        assert_eq!(out.summary.mode, SimulationMode::WaterOnly);
        assert_eq!(out.summary.domain.node_count, 3);
        assert!((out.summary.time.final_time - 0.2).abs() < 1e-12);
        assert_eq!(out.summary.print_times.len(), 1);
        assert!(out.summary.final_state.temp_min_c.is_none());
        assert!(out.summary.energy_balance.is_none());
        assert_eq!(out.profile_rows.len(), 3);
        assert_eq!(out.tlevel_rows.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preflight_rejects_unsupported_flags_with_exit_code_5() {
        let dir = temp_dir("reject_flags");
        fs::write(
            dir.join("SELECTOR.IN"),
            base_water_selector("f f f f f f f f f f"),
        )
        .unwrap();
        fs::write(dir.join("PROFILE.DAT"), base_water_profile()).unwrap();

        let err = run_case_dir(&dir, RunOptions::default()).unwrap_err();
        assert_eq!(err.exit_code(), 5);
        assert!(err.to_string().contains("lWat=false"));

        // lChem = true -> DeckError::UnsupportedFeature -> exit code 5
        fs::write(
            dir.join("SELECTOR.IN"),
            base_water_selector("t t f f f f f f f f"),
        )
        .unwrap();
        let err_chem = run_case_dir(&dir, RunOptions::default()).unwrap_err();
        assert_eq!(err_chem.exit_code(), 5);
        assert!(err_chem.to_string().contains("lChem"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_dir_and_bad_syntax_map_to_exit_codes_3_and_4() {
        let missing = Path::new("/tmp/definitely_missing_hydrus_cli_case_dir_9999");
        let err = run_case_dir(missing, RunOptions::default()).unwrap_err();
        assert_eq!(err.exit_code(), 3);

        let dir = temp_dir("bad_syntax");
        fs::write(dir.join("SELECTOR.IN"), "not a valid selector").unwrap();
        fs::write(dir.join("PROFILE.DAT"), base_water_profile()).unwrap();
        let err_parse = run_case_dir(&dir, RunOptions::default()).unwrap_err();
        assert_eq!(err_parse.exit_code(), 4);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn next_step_window_clips_cleanly() {
        let (t, dt) = next_step_window(0.0, 0.2, 0.5, TimestepMode::Adaptive, 0.1);
        assert!((t - 0.2).abs() < 1e-12);
        assert!((dt - 0.2).abs() < 1e-12);

        let (t2, dt2) = next_step_window(0.1, 0.2, 0.5, TimestepMode::Fixed, 0.05);
        assert!((t2 - 0.15).abs() < 1e-12);
        assert!((dt2 - 0.05).abs() < 1e-12);
    }

    #[test]
    fn water_only_atmospheric_and_flux_free_drainage_run_cleanly() {
        let dir = temp_dir("water_atm");
        let selector_atm = "\
Pcp_File_Version=4
*** BLOCK A: BASIC INFORMATION *****************************************
test atm
unit test
LUnit TUnit MUnit
cm
hours
kg
lWat lChem lTemp SinkF lRoot ShortO lWDep lScreen AtmBC lEquil
t f f f f f f f t f
lSnow lHP1 lMeteo lVapor lActiveU lFluxes
f f f f f f
NMat NLay CosAlpha
1 1 1
*** BLOCK B: WATER FLOW INFORMATION ************************************
MaxIt TolTh TolH
20 0.001 1
TopInf WLayer KodTop InitCond
t f -4 f
BotInf qGWLF FreeD SeepF KodBot DrainF hSeep
f f t f -5 f 0
hTab1 hTabN
0.0001 100
Model Hysteresis
0 0
thr ths Alfa n Ks l
0.08 0.43 0.015 1.875 0.43 0.5
*** BLOCK C: TIME INFORMATION ******************************************
dt dtMin dtMax DMul DMul2 ItMin ItMax MPL
0.05 0.005 0.1 1.2 0.5 1 20 1
tInit tMax
0 0.2
lPrintD nPrintSteps tPrintInterval lEnter
f 1 0.2 f
TPrint(1...MPL)
0.2
*** END OF INPUT FILE 'SELECTOR.IN' ************************************
";
        let atmosph = "\
Pcp_File_Version=4
*** BLOCK I: ATMOSPHERIC INFORMATION ***********************************
MaxAL
2
DailyVar SinusVar lLAI lBCCycles lInterc
f f f f f
hCritS
0
tAtm Prec rSoil rRoot hCritA rB hB ht
0.1 0.01 0.0 0.0 10000 0 0 0
0.2 0.0 0.005 0.0 10000 0 0 0
end
";
        let atm_profile = "\
Pcp_File_Version=4
1
test profile
3 0 0 1 x h Mat Lay Beta Axz Bxz Dxz
1 0.0 -100.0 1 1 0.0 1.0 1.0 1.0
2 -5.0 -100.0 1 1 0.0 1.0 1.0 1.0
3 -10.0 -100.0 1 1 0.0 1.0 1.0 1.0
0
";
        fs::write(dir.join("SELECTOR.IN"), selector_atm).unwrap();
        fs::write(dir.join("PROFILE.DAT"), atm_profile).unwrap();
        fs::write(dir.join("ATMOSPH.IN"), atmosph).unwrap();

        let out = run_case_dir(&dir, RunOptions::default()).unwrap();
        assert_eq!(out.summary.mode, SimulationMode::WaterOnly);
        assert!((out.summary.time.final_time - 0.2).abs() < 1e-12);
        assert!(out.summary.time.accepted_steps >= 2);
        assert!(matches!(out.tlevel_rows[0].kod_top, -4 | 4));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn max_steps_zero_and_case_insensitive_filenames_work() {
        let dir = temp_dir("max_steps_zero");
        fs::write(
            dir.join("selector.in"),
            base_water_selector("t f f f f f f f f f"),
        )
        .unwrap();
        fs::write(dir.join("profile.dat"), base_water_profile()).unwrap();

        let out = run_case_dir(
            &dir,
            RunOptions {
                timestep_mode: TimestepMode::Fixed,
                max_steps: Some(0),
            },
        )
        .unwrap();
        assert_eq!(out.summary.time.accepted_steps, 0);
        assert!((out.summary.time.final_time - 0.0).abs() < 1e-12);
        assert!(out.summary.print_times.is_empty());
        assert_eq!(out.profile_rows.len(), 3);
        assert!(out.tlevel_rows.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsupported_lower_boundary_returns_exit_code_5() {
        let dir = temp_dir("unsupported_lower");
        let sel_seep = base_water_selector("t f f f f f f f f f").replace(
            "BotInf qGWLF FreeD SeepF KodBot DrainF hSeep\nf f f f 1 f 0",
            "BotInf qGWLF FreeD SeepF KodBot DrainF hSeep\nf f f t -2 f 0",
        );
        fs::write(dir.join("SELECTOR.IN"), sel_seep).unwrap();
        fs::write(dir.join("PROFILE.DAT"), base_water_profile()).unwrap();

        let err = run_case_dir(&dir, RunOptions::default()).unwrap_err();
        assert_eq!(err.exit_code(), 5);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn water_hysteresis_and_dual_porosity_synthetic_cases_run() {
        // 1. WaterHysteresis (iHyst=1 Kool-Parker and iHyst=3 Lenhard)
        for (tag, i_hyst, i_kappa) in [("hyst_i1", 1, -1), ("hyst_i3", 3, 1)] {
            let dir = temp_dir(tag);
            let sel = base_water_selector("t f f f f f f f f f")
                .replace("TopInf WLayer KodTop InitCond\nf f 1 f", "TopInf WLayer KodTop InitCond\nf f -1 f")
                .replace("hTab1 hTabN", "rTop rBot rRoot\n0.0 0.0 0.0\nhTab1 hTabN")
                .replace(
                    "Model Hysteresis\n0 0\nthr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 0.43 0.5",
                    &format!(
                        "Model Hysteresis\n0 {i_hyst}\nIKappa\n{i_kappa}\nthr thsD AlfaD n Ks l thsM thsW AlfaW KsW\n0.08 0.43 0.025 1.8 1.5 0.5 0.43 0.36 0.05 0.9"
                    ),
                );
            fs::write(dir.join("SELECTOR.IN"), sel).unwrap();
            fs::write(dir.join("PROFILE.DAT"), base_water_profile()).unwrap();

            let out = run_case_dir(&dir, RunOptions::default()).unwrap();
            assert_eq!(out.summary.mode, SimulationMode::WaterHysteresis);
            assert!(out.summary.final_state.temp_min_c.is_none());
            assert!(out.summary.energy_balance.is_none());
            assert!((out.summary.time.final_time - 0.2).abs() < 1e-12);
            let _ = fs::remove_dir_all(&dir);
        }

        // 2. WaterDualPorosity (iModel=6 and iModel=7)
        for (tag, model_block) in [
            (
                "dp_m6",
                "Model Hysteresis\n6 0\nthr ths Alfa n Ks l QrIm QsIm Omega\n0.08 0.43 0.015 1.875 0.43 0.5 0.05 0.25 0.1",
            ),
            (
                "dp_m7",
                "Model Hysteresis\n7 0\nthr ths Alfa n Ks l QrIm QsIm Alfa2 n2 KsIm\n0.08 0.43 0.015 1.875 0.43 0.5 0.01 0.15 0.02 1.4 0.05",
            ),
        ] {
            let dir = temp_dir(tag);
            let sel = base_water_selector("t f f f f f f f f f").replace(
                "Model Hysteresis\n0 0\nthr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 0.43 0.5",
                model_block,
            );
            fs::write(dir.join("SELECTOR.IN"), sel).unwrap();
            fs::write(dir.join("PROFILE.DAT"), base_water_profile()).unwrap();

            let out = run_case_dir(&dir, RunOptions::default()).unwrap();
            assert_eq!(out.summary.mode, SimulationMode::WaterDualPorosity);
            assert!(out.summary.final_state.temp_min_c.is_none());
            assert!(out.summary.energy_balance.is_none());
            assert!((out.summary.time.final_time - 0.2).abs() < 1e-12);
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn water_only_nmat_2_with_l_init_w_runs_and_heat_nmat_2_rejects() {
        let dir = temp_dir("water_nmat2_initw");
        let sel = base_water_selector("t f f f f f f f f f")
            .replace("NMat NLay CosAlpha\n1 1 1", "NMat NLay CosAlpha\n2 2 1")
            .replace(
                "TopInf WLayer KodTop InitCond\nf f 1 f",
                "TopInf WLayer KodTop InitCond\nf f -1 t",
            )
            .replace("hTab1 hTabN", "rTop rBot rRoot\n0.0 0.0 0.0\nhTab1 hTabN")
            .replace(
                "thr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 0.43 0.5",
                "thr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 0.43 0.5\n0.05 0.38 0.020 1.600 0.20 0.5",
            );
        let prof = "\
Pcp_File_Version=4
1
2-material initW profile
4 0 0 1 x h Mat Lay Beta Axz Bxz Dxz
1 0.0 0.25 1 1 0.0 1.0 1.0 1.0
2 -5.0 0.25 1 1 0.0 1.0 1.0 1.0
3 -10.0 0.22 2 2 0.0 1.0 1.0 1.0
4 -15.0 0.22 2 2 0.0 1.0 1.0 1.0
0
";
        fs::write(dir.join("SELECTOR.IN"), sel).unwrap();
        fs::write(dir.join("PROFILE.DAT"), prof).unwrap();

        let out = run_case_dir(&dir, RunOptions::default()).unwrap();
        assert_eq!(out.summary.mode, SimulationMode::WaterOnly);
        assert_eq!(out.summary.domain.material_count, 2);
        assert!(out.summary.final_state.head_max < 0.0);

        // NMat=2 with lTemp=t must still reject with exit code 5.
        let sel_heat_nmat2 = "\
Pcp_File_Version=4
*** BLOCK A: BASIC INFORMATION *****************************************
heat nmat2
unit test
LUnit TUnit MUnit
cm
hours
kg
lWat lChem lTemp SinkF lRoot ShortO lWDep lScreen AtmBC lEquil
t f t f f f f f f f
lSnow lHP1 lMeteo lVapor lActiveU lFluxes
f f f f f f
NMat NLay CosAlpha
2 2 1
*** BLOCK B: WATER FLOW INFORMATION ************************************
MaxIt TolTh TolH
20 0.001 1
TopInf WLayer KodTop InitCond
f f 1 f
BotInf qGWLF FreeD SeepF KodBot DrainF hSeep
f f f f 1 f 0
hTab1 hTabN
0.0001 100
Model Hysteresis
0 0
thr ths Alfa n Ks l
0.08 0.43 0.015 1.875 0.43 0.5
0.05 0.38 0.020 1.600 0.20 0.5
*** BLOCK C: TIME INFORMATION ******************************************
dt dtMin dtMax DMul DMul2 ItMin ItMax MPL
0.1 0.01 0.5 1.2 0.5 1 20 1
tInit tMax
0 0.2
lPrintD nPrintSteps tPrintInterval lEnter
f 1 0.2 f
TPrint(1...MPL)
0.2
*** BLOCK E: HEAT TRANSPORT INFORMATION ********************************
Qn Qo Disper B1 B2 B3 Cn Ca Cw
0.5 0.0 5.0 0.1 0.2 0.3 1.0 0.0 4.18
0.5 0.0 5.0 0.1 0.2 0.3 1.0 0.0 4.18
Ampl tPeriod iCampbell SnowMF lSnowInput
0 24 0 0 f
kTopT tTop kBotT tBot
1 20 1 20
*** END OF INPUT FILE 'SELECTOR.IN' ************************************
";
        let prof_temp = "\
Pcp_File_Version=4
1
2-material temp profile
4 0 0 1 x h Mat Lay Beta Axz Bxz Dxz Temp
1 0.0 -10.0 1 1 0.0 1.0 1.0 1.0 20.0
2 -5.0 -10.0 1 1 0.0 1.0 1.0 1.0 20.0
3 -10.0 -10.0 2 2 0.0 1.0 1.0 1.0 20.0
4 -15.0 -10.0 2 2 0.0 1.0 1.0 1.0 20.0
0
";
        fs::write(dir.join("SELECTOR.IN"), sel_heat_nmat2).unwrap();
        fs::write(dir.join("PROFILE.DAT"), prof_temp).unwrap();
        let err = run_case_dir(&dir, RunOptions::default()).unwrap_err();
        assert_eq!(err.exit_code(), 5);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn m7_m8_cross_physics_and_imodel8_reject_with_exit_code_5() {
        let dir = temp_dir("m7_m8_rejects");
        fs::write(dir.join("PROFILE.DAT"), base_water_profile()).unwrap();

        // 1. iModel=6 + iHyst=1 (hysteresis + dual-porosity)
        let hyst_dp = base_water_selector("t f f f f f f f f f").replace(
            "Model Hysteresis\n0 0\nthr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 0.43 0.5",
            "Model Hysteresis\n6 1\nIKappa\n-1\nthr thsD AlfaD n Ks l thsM thsW AlfaW KsW\n0.08 0.43 0.025 1.8 1.5 0.5 0.43 0.36 0.05 0.9",
        );
        fs::write(dir.join("SELECTOR.IN"), hyst_dp).unwrap();
        assert_eq!(
            run_case_dir(&dir, RunOptions::default())
                .unwrap_err()
                .exit_code(),
            5
        );

        // 2. iModel=8 (dual-permeability)
        let imodel8 = base_water_selector("t f f f f f f f f f")
            .replace("Model Hysteresis\n0 0", "Model Hysteresis\n8 0");
        fs::write(dir.join("SELECTOR.IN"), imodel8).unwrap();
        assert_eq!(
            run_case_dir(&dir, RunOptions::default())
                .unwrap_err()
                .exit_code(),
            5
        );

        // 3. Hysteresis + Heat (lTemp=t) and Dual-Porosity + Heat (lTemp=t)
        let heat_profile = "\
Pcp_File_Version=4
1
temp profile
3 0 0 1 x h Mat Lay Beta Axz Bxz Dxz Temp
1 0.0 -10.0 1 1 0.0 1.0 1.0 1.0 20.0
2 -1.0 -10.0 1 1 0.0 1.0 1.0 1.0 20.0
3 -2.0 -10.0 1 1 0.0 1.0 1.0 1.0 20.0
0
";
        fs::write(dir.join("PROFILE.DAT"), heat_profile).unwrap();
        let heat_tail = "\
*** BLOCK E: HEAT TRANSPORT INFORMATION ********************************
Qn Qo Disper B1 B2 B3 Cn Ca Cw
0.5 0.0 5.0 0.1 0.2 0.3 1.0 0.0 4.18
Ampl tPeriod iCampbell SnowMF lSnowInput
0 24 0 0 f
kTopT tTop kBotT tBot
1 20 1 20
*** END OF INPUT FILE 'SELECTOR.IN' ************************************
";
        let hyst_heat = base_water_selector("t f t f f f f f f f")
            .replace(
                "Model Hysteresis\n0 0\nthr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 0.43 0.5",
                "Model Hysteresis\n0 1\nIKappa\n-1\nthr thsD AlfaD n Ks l thsM thsW AlfaW KsW\n0.08 0.43 0.025 1.8 1.5 0.5 0.43 0.36 0.05 0.9",
            )
            .replace("*** END OF INPUT FILE 'SELECTOR.IN' ************************************", heat_tail);
        fs::write(dir.join("SELECTOR.IN"), hyst_heat).unwrap();
        assert_eq!(
            run_case_dir(&dir, RunOptions::default())
                .unwrap_err()
                .exit_code(),
            5
        );

        let dp_heat = base_water_selector("t f t f f f f f f f")
            .replace(
                "Model Hysteresis\n0 0\nthr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 0.43 0.5",
                "Model Hysteresis\n6 0\nthr ths Alfa n Ks l QrIm QsIm Omega\n0.08 0.43 0.015 1.875 0.43 0.5 0.05 0.25 0.1",
            )
            .replace("*** END OF INPUT FILE 'SELECTOR.IN' ************************************", heat_tail);
        fs::write(dir.join("SELECTOR.IN"), dp_heat).unwrap();
        assert_eq!(
            run_case_dir(&dir, RunOptions::default())
                .unwrap_err()
                .exit_code(),
            5
        );

        let _ = fs::remove_dir_all(&dir);
    }
}

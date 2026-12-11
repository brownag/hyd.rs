//! Minimal in-memory atmospheric boundary scheduling.
use crate::forcing::{AtmosphericRates, ForcingSchedule, VaporAtmosphericCoupling};
use crate::heat::vapor::water::{vapor_upper_flux_row, VaporWaterRowsInput};
use crate::heat::vapor::{VaporWaterContext, VaporWaterTrial};
use crate::hydraulics::{
    evaluate_kool_parker_node, evaluate_lenhard_node, BoundaryCondition, BoundaryRow, Evaluation,
    HysteresisState,
};
use crate::water_solver::solve_vapor_water_trial;
use crate::water_state::validate_finite;
use crate::UpperBoundary;
use crate::{
    WaterState, WaterStepError, WaterStepInput, WaterStepPolicy, WaterStepReport, WaterWorkspace,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UpperBoundaryMode {
    /// Apply the signed atmospheric demand directly as the upper soil flux.
    AtmosphericFlux,
    /// Constrain top head to the caller-declared critical head while supply or storage limits apply.
    PondedHead,
}

/// Trial state recorded when the atmospheric active set selects another mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtmosphericTransition {
    pub from_mode: UpperBoundaryMode,
    pub to_mode: UpperBoundaryMode,
    pub demand: f64,
    pub top_head: f64,
    pub soil_flux: f64,
    pub candidate_surface_storage: f64,
}

/// Accepted atmospheric history attached to a water simulation.
///
/// Candidate mode and surface storage remain local to one nonlinear trial and
/// are copied here only when that trial is accepted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtmosphericState {
    pub event_cursor: usize,
    pub ponded_depth: f64,
    pub upper_mode: UpperBoundaryMode,
}

impl Default for AtmosphericState {
    fn default() -> Self {
        Self {
            event_cursor: 0,
            ponded_depth: 0.0,
            upper_mode: UpperBoundaryMode::AtmosphericFlux,
        }
    }
}

/// Advances to the earlier of the requested target and next forcing event.
/// The schedule uses caller-declared time and depth-rate units without conversion.
/// `input.upper` must be `UpperBoundary::Atmospheric`; its `critical_head` is the
/// caller-declared critical head used by the upper flux/head switch. Its
/// physical interpretation for evaporation remains unresolved by available
/// source evidence.
pub fn advance_atmospheric_step<'a>(
    state: &mut WaterState,
    workspace: &'a mut WaterWorkspace,
    input: WaterStepInput<'_>,
    policy: WaterStepPolicy,
    schedule: &ForcingSchedule<'_>,
) -> Result<WaterStepReport<'a>, WaterStepError> {
    let (next_input, rates) = clip_to_next_event(
        state.atmospheric.event_cursor,
        state.time(),
        input,
        schedule,
    )?;
    let mut report = crate::water_solver::advance_atmospheric_inner(
        state, workspace, next_input, policy, rates,
    )?;
    while state.atmospheric.event_cursor < schedule.events().len()
        && state.time() >= schedule.events()[state.atmospheric.event_cursor].time
    {
        state.atmospheric.event_cursor += 1;
    }
    report.accepted_time = state.time();
    Ok(report)
}

/// Advances one atmospheric step without retaining a surface water layer (`WLayer = false`),
/// treating any excess positive surface storage as immediate runoff (`ponded_depth` is reset to `0.0`
/// after step acceptance) and applying the `SetBC` (`TIME.FOR:134-142`) unsaturated reset
/// (`-0.01 * x_conv`) when switching from positive-head infiltration ponding to evaporative demand.
pub fn advance_atmospheric_step_with_runoff<'a>(
    state: &mut WaterState,
    workspace: &'a mut WaterWorkspace,
    input: WaterStepInput<'_>,
    policy: WaterStepPolicy,
    schedule: &ForcingSchedule<'_>,
    x_conv: f64,
) -> Result<WaterStepReport<'a>, WaterStepError> {
    if !x_conv.is_finite() || x_conv <= 0.0 {
        return Err(WaterStepError::InvalidForcing {
            name: "x_conv",
            reason: "must be finite and positive",
        });
    }
    let (_, rates) = clip_to_next_event(
        state.atmospheric.event_cursor,
        state.time(),
        input,
        schedule,
    )?;
    let demand = net_flux(rates);
    let top = state.heads.len() - 1;
    let saved = if demand < 0.0
        && ((state.atmospheric.upper_mode == UpperBoundaryMode::PondedHead
            && state.heads[top] >= 0.0)
            || state.heads[top] > 0.0)
    {
        let prev = (
            state.heads[top],
            state.atmospheric.upper_mode,
            state.atmospheric.ponded_depth,
        );
        state.heads[top] = -0.01 * x_conv;
        state.atmospheric.upper_mode = UpperBoundaryMode::AtmosphericFlux;
        Some(prev)
    } else {
        None
    };

    match advance_atmospheric_step(state, workspace, input, policy, schedule) {
        Ok(mut report) => {
            state.atmospheric.ponded_depth = 0.0;
            report.accepted_time = state.time();
            Ok(report)
        }
        Err(err) => {
            if let Some((head, mode, ponded)) = saved {
                state.heads[top] = head;
                state.atmospheric.upper_mode = mode;
                state.atmospheric.ponded_depth = ponded;
            }
            Err(err)
        }
    }
}

/// Validates the forcing cursor, clips the target to the next event and picks the active rates.
fn clip_to_next_event<'a>(
    cursor: usize,
    time: f64,
    input: WaterStepInput<'a>,
    schedule: &ForcingSchedule<'_>,
) -> Result<(WaterStepInput<'a>, AtmosphericRates), WaterStepError> {
    if cursor > schedule.events().len() {
        return Err(WaterStepError::InvalidForcing {
            name: "event_cursor",
            reason: "cursor exceeds schedule length",
        });
    }
    if schedule.events()[cursor..]
        .iter()
        .any(|event| event.time <= time)
    {
        return Err(WaterStepError::InvalidForcing {
            name: "event_times",
            reason: "events must be later than the current accepted time",
        });
    }
    let mut next_input = input;
    if let Some(event) = schedule.events().get(cursor) {
        next_input.target_time = next_input.target_time.min(event.time);
    }
    let rates = if cursor == 0 {
        schedule.initial
    } else {
        schedule.events()[cursor - 1].rates
    };
    Ok((next_input, rates))
}

pub(crate) fn net_flux(rates: AtmosphericRates) -> f64 {
    rates.precipitation - rates.evaporation
}

/// Per-iteration upper-boundary inputs for an atmospheric trial.
#[derive(Clone, Copy)]
pub(crate) struct AtmosphericAssembly {
    pub(crate) rates: AtmosphericRates,
    pub(crate) upper_mode: UpperBoundaryMode,
    pub(crate) ponded_depth: f64,
}

/// Upper boundary condition, row and mode chosen for one assembly.
pub(crate) struct AtmosphericUpperPlan {
    pub(crate) condition: BoundaryCondition,
    pub(crate) row: BoundaryRow,
    pub(crate) mode: UpperBoundaryMode,
}

/// Soil flux, surface storage and active-set decision after a head update.
pub(crate) struct AtmosphericTransitionDecision {
    pub(crate) soil_flux: f64,
    pub(crate) ponded_depth: f64,
    pub(crate) atmospheric_exchange: f64,
    pub(crate) stable: bool,
}

impl AtmosphericAssembly {
    /// Chooses the upper mode, row and condition for the current trial heads.
    pub(crate) fn prepare_step(
        self,
        workspace: &WaterWorkspace,
        state: &WaterState,
        input: WaterStepInput<'_>,
        timestep: f64,
    ) -> Result<AtmosphericUpperPlan, WaterStepError> {
        let rates = self.rates;
        let current_upper_mode = self.upper_mode;
        let count = workspace.node_count();
        let head = workspace.trial_heads[count - 1];
        let demand = net_flux(rates);
        let flux = top_flux(workspace, state, input, timestep);
        let critical_head = input.upper.critical_head()?;
        let mode = select_mode(
            current_upper_mode,
            demand,
            head,
            critical_head,
            flux,
            self.ponded_depth,
        );
        let row = top_row(workspace, state, input, timestep)?;
        let condition = if mode == UpperBoundaryMode::PondedHead {
            BoundaryCondition::Dirichlet {
                value: critical_head,
            }
        } else {
            BoundaryCondition::Neumann { flux: demand }
        };
        Ok(AtmosphericUpperPlan {
            condition,
            row,
            mode,
        })
    }
}

/// Computes the soil flux and surface storage for the updated trial heads and
/// records a transition when the active set changes.
pub(crate) fn decide_transition(
    rates: AtmosphericRates,
    upper_mode: UpperBoundaryMode,
    workspace: &mut WaterWorkspace,
    state: &WaterState,
    input: WaterStepInput<'_>,
    timestep: f64,
) -> Result<AtmosphericTransitionDecision, WaterStepError> {
    let demand = net_flux(rates);
    let soil_flux = if upper_mode == UpperBoundaryMode::PondedHead {
        top_flux_for_heads(workspace, state, input, timestep)?
    } else {
        demand
    };
    let ponded_depth = (state.atmospheric.ponded_depth + (demand - soil_flux) * timestep).max(0.0);
    let atmospheric_exchange =
        soil_flux + (ponded_depth - state.atmospheric.ponded_depth) / timestep;
    let critical_head = input.upper.critical_head()?;
    let next_mode = select_mode(
        upper_mode,
        demand,
        workspace.trial_heads[workspace.node_count() - 1],
        critical_head,
        soil_flux,
        ponded_depth,
    );
    let stable = next_mode == upper_mode;
    if !stable {
        let transition_soil_flux = top_flux_for_heads(workspace, state, input, timestep)?;
        let transition_candidate_storage =
            (state.atmospheric.ponded_depth + (demand - transition_soil_flux) * timestep).max(0.0);
        workspace.atmospheric_transitions[workspace.atmospheric_transition_count] =
            AtmosphericTransition {
                from_mode: upper_mode,
                to_mode: next_mode,
                demand,
                top_head: workspace.trial_heads[workspace.node_count() - 1],
                soil_flux: transition_soil_flux,
                candidate_surface_storage: transition_candidate_storage,
            };
        workspace.atmospheric_transition_count += 1;
    }
    Ok(AtmosphericTransitionDecision {
        soil_flux,
        ponded_depth,
        atmospheric_exchange,
        stable,
    })
}

fn top_flux(
    workspace: &WaterWorkspace,
    state: &WaterState,
    input: WaterStepInput<'_>,
    timestep: f64,
) -> f64 {
    let top = workspace.node_count() - 1;
    let previous = top - 1;
    let dx = input.mesh.coordinates()[top] - input.mesh.coordinates()[previous];
    let conductivity =
        0.5 * (workspace.evaluated_conductivity[top] + workspace.evaluated_conductivity[previous]);
    conductivity
        * ((workspace.trial_heads[top] - workspace.trial_heads[previous]) / dx
            + input.mesh.inclination_cosine())
        + (workspace.evaluated_theta[top] - state.water_contents[top]) * dx / (2.0 * timestep)
        + workspace.trial_sink[top] * dx / 2.0
}

fn evaluate_node_for_top_flux(
    workspace: &WaterWorkspace,
    state: &WaterState,
    input: WaterStepInput<'_>,
    node: usize,
) -> Result<Evaluation, WaterStepError> {
    let mat_idx = input.mesh.material_indices()[node];
    let head = workspace.trial_heads[node];
    match state.hysteresis() {
        None => Ok(input.materials[mat_idx].evaluate(head)?),
        Some(HysteresisState::KoolParker(_)) => {
            let params = input.materials[mat_idx].hysteresis_parameters().ok_or(
                WaterStepError::InvalidState {
                    reason: "hysteretic water state requires hysteretic materials",
                },
            )?;
            let Some(HysteresisState::KoolParker(kp)) = workspace.trial_hysteresis.as_ref() else {
                return Err(WaterStepError::InvalidWorkspace {
                    reason: "expected Kool-Parker workspace buffers",
                });
            };
            Ok(evaluate_kool_parker_node(
                params,
                kp.mode(),
                kp.kappa()[node],
                kp.a_th_s()[node],
                kp.th_rr()[node],
                kp.a_ks()[node],
                kp.con_r()[node],
                workspace.pre_solve_heads[node],
                head,
            )?)
        }
        Some(HysteresisState::Lenhard(len)) => {
            let params = input.materials[mat_idx].hysteresis_parameters().ok_or(
                WaterStepError::InvalidState {
                    reason: "hysteretic water state requires hysteretic materials",
                },
            )?;
            let node_state = len.node(node).ok_or(WaterStepError::InvalidState {
                reason: "hysteresis node index out of bounds",
            })?;
            Ok(evaluate_lenhard_node(params, &node_state, head, state.heads[node])?.evaluation)
        }
    }
}

fn top_flux_for_heads(
    workspace: &WaterWorkspace,
    state: &WaterState,
    input: WaterStepInput<'_>,
    timestep: f64,
) -> Result<f64, WaterStepError> {
    let top = workspace.node_count() - 1;
    let previous = top - 1;
    let top_evaluation = evaluate_node_for_top_flux(workspace, state, input, top)?;
    let previous_evaluation = evaluate_node_for_top_flux(workspace, state, input, previous)?;
    if !top_evaluation.theta.is_finite()
        || !top_evaluation.conductivity.is_finite()
        || !previous_evaluation.conductivity.is_finite()
    {
        return Err(WaterStepError::NonFiniteDiagnostic);
    }
    let dx = input.mesh.coordinates()[top] - input.mesh.coordinates()[previous];
    let conductivity = 0.5 * (top_evaluation.conductivity + previous_evaluation.conductivity);
    Ok(conductivity
        * ((workspace.trial_heads[top] - workspace.trial_heads[previous]) / dx
            + input.mesh.inclination_cosine())
        + (top_evaluation.theta - state.water_contents[top]) * dx / (2.0 * timestep)
        + workspace.trial_sink[top] * dx / 2.0)
}

fn select_mode(
    current: UpperBoundaryMode,
    demand: f64,
    top_head: f64,
    critical_head: f64,
    soil_flux: f64,
    candidate_ponded_depth: f64,
) -> UpperBoundaryMode {
    if (demand >= 0.0 && top_head > critical_head) || (demand < 0.0 && top_head < critical_head) {
        return UpperBoundaryMode::PondedHead;
    }
    if current == UpperBoundaryMode::PondedHead {
        let supply_satisfies_demand = if demand >= 0.0 {
            soil_flux >= demand || (demand > 0.0 && soil_flux < 0.0)
        } else {
            soil_flux <= demand || soil_flux >= 0.0
        };
        if candidate_ponded_depth > 0.0 || !supply_satisfies_demand {
            return UpperBoundaryMode::PondedHead;
        }
    }
    UpperBoundaryMode::AtmosphericFlux
}

fn top_row(
    workspace: &WaterWorkspace,
    state: &WaterState,
    input: WaterStepInput<'_>,
    timestep: f64,
) -> Result<BoundaryRow, WaterStepError> {
    let top = workspace.node_count() - 1;
    let previous = top - 1;
    let dx_a = input.mesh.coordinates()[top] - input.mesh.coordinates()[previous];
    let dx = dx_a / 2.0;
    let conductivity =
        0.5 * (workspace.evaluated_conductivity[top] + workspace.evaluated_conductivity[previous]);
    let capacity = workspace.evaluated_capacity[top];
    let head = workspace.trial_heads[top];
    let theta_change = workspace.evaluated_theta[top] - state.water_contents[top];
    let row = BoundaryRow {
        lower: -conductivity / dx_a,
        diagonal: conductivity / dx_a + capacity * dx / timestep,
        upper: 0.0,
        rhs: capacity * dx / timestep * head
            - theta_change * dx / timestep
            - conductivity * input.mesh.inclination_cosine()
            - workspace.trial_sink[top] * dx,
    };
    validate_finite(
        "atmospheric top row",
        &[row.lower, row.diagonal, row.upper, row.rhs],
    )?;
    Ok(row)
}

// ---------------------------------------------------------------------------
// Vapor-aware atmospheric switching (D-10, ADR 0010)
// ---------------------------------------------------------------------------

/// Typed rejections of the vapor atmospheric step.
#[derive(Clone, Debug, PartialEq)]
pub enum VaporAtmosphericError {
    /// A surface water layer or `hCritS` was requested.
    SurfacePondingUnsupported,
    Water(WaterStepError),
}

impl std::fmt::Display for VaporAtmosphericError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SurfacePondingUnsupported => f.write_str(
                "surface ponding (WLayer/hCritS) with vapor: out of scope for G22.3 first fixture",
            ),
            Self::Water(error) => write!(f, "{error:?}"),
        }
    }
}

impl std::error::Error for VaporAtmosphericError {}

impl From<WaterStepError> for VaporAtmosphericError {
    fn from(error: WaterStepError) -> Self {
        Self::Water(error)
    }
}

/// Top-boundary memory carried between vapor atmospheric steps (Fortran `KodTop`,
/// `hTop`, `rTopOld`, `vTop`). Signs follow the source: `r_top` and `v_top` are positive
/// out of the soil. Kept apart from the pub `AtmosphericState`, which the water-only
/// path owns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VaporAtmosphericState {
    /// `-4` flux mode, `4` head mode.
    pub kod_top: i8,
    pub h_top: f64,
    pub r_top_old: f64,
    /// Current `rTop`, fixed over each forcing record; updated only at record boundaries.
    pub r_top: f64,
    /// Forcing record (event cursor) for which `r_top` was set; `None` before the first step.
    pub record_cursor: Option<usize>,
    /// Top-half-cell flux of the last accepted trial (the `vTop` of `Shift`).
    pub v_top: f64,
    pub event_cursor: usize,
}

impl VaporAtmosphericState {
    /// Source start state: flux mode (`INPUT.FOR:106-108`).
    pub fn new() -> Self {
        Self {
            kod_top: -4,
            h_top: 0.0,
            r_top_old: 0.0,
            r_top: 0.0,
            record_cursor: None,
            v_top: 0.0,
            event_cursor: 0,
        }
    }
}

impl Default for VaporAtmosphericState {
    fn default() -> Self {
        Self::new()
    }
}

/// Where a vapor-path switch was decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaporSwitchStage {
    /// `SetBC` rain reset (`TIME.FOR:133-141`).
    Reset,
    /// `Shift` on the start-of-step iterate (`WATFLOW.FOR:86`, iteration 1).
    PreSolve,
    /// `Shift` on the converged trial (stands in for iteration 2).
    PostSolve,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VaporSwitchRecord {
    pub stage: VaporSwitchStage,
    pub from_kod: i8,
    pub to_kod: i8,
    pub time: f64,
    pub top_head: f64,
    pub v_top: f64,
    /// The `Shift` test on the re-solved trial would flip the mode again. Expected on dry
    /// head-mode steps, where Fortran also flips in iteration 1 and back in iteration 2;
    /// the second result is kept. Not an error.
    pub second_shift_would_flip: bool,
}

/// Accepted-candidate result; the caller commits the vapor and water state.
#[derive(Clone, Debug)]
pub struct VaporAtmosphericStep {
    pub trial: VaporWaterTrial,
    pub state: VaporAtmosphericState,
    pub switches: Vec<VaporSwitchRecord>,
    /// The kept trial is in flux mode with top head below `hCritA` (clamp not applied).
    pub below_critical_head: bool,
    /// The `vTop` `WatFlow` last assigned, positive outward: the `UpdateEnergy` input (ADR 0024).
    ///
    /// Evaluated from the kept trial's start-of-last-iteration state (`pre_solve_heads`,
    /// `pre_solve_liquid_water_contents`, `properties`), not the converged heads, so it is
    /// not `trial_v_top`. Flux mode gives the `Reset` value `-ST*h[N-1]-RT*h[N]+PT`
    /// (`WATFLOW.FOR:293`, vapor storage included); head mode gives the `Shift` value
    /// (`:400-407`). Mode mapping: see `watflow_v_top`. Stored only; never fed back.
    ///
    /// Known difference: the source rounds with `sngl`/`real`; this is f64.
    pub watflow_v_top: f64,
}

/// Port of `Shift` top block (`WATFLOW.FOR:392-426`) with `TopInF` true, `WLayer` false.
/// Returns the new `(kod_top, h_top)`. `r_top`/`v_top` are positive outward.
pub(crate) fn fortran_top_switch(
    kod: i8,
    h_top: f64,
    r_top: f64,
    v_top: f64,
    top_head: f64,
    h_crit_a: f64,
) -> (i8, f64) {
    if kod.abs() != 4 {
        return (kod, h_top);
    }
    let mut kod = kod;
    let mut h_top = h_top;
    if kod > 0 {
        if v_top.abs() > r_top.abs() || v_top * r_top <= 0.0 {
            kod = -4;
        }
        if kod == 4 && top_head <= 0.99 * h_crit_a && r_top < 0.0 {
            kod = -4;
        }
    } else {
        if top_head > 0.0 {
            kod = 4;
            h_top = 0.0;
        }
        if top_head <= h_crit_a {
            kod = 4;
            h_top = h_crit_a;
        }
    }
    (kod, h_top)
}

const ZERO_ROW: BoundaryRow = BoundaryRow {
    lower: 0.0,
    diagonal: 1.0,
    upper: 0.0,
    rhs: 0.0,
};

fn upper_for(kod: i8, h_top: f64, rates: AtmosphericRates) -> UpperBoundary {
    if kod > 0 {
        UpperBoundary::Head {
            head: h_top,
            row: ZERO_ROW,
            flux: 0.0,
        }
    } else {
        UpperBoundary::Flux {
            flux: net_flux(rates),
            row: ZERO_ROW,
        }
    }
}

/// `vTop` of `Shift` (`WATFLOW.FOR:395-407`) from a trial: liquid plus vapor flux across
/// the top cell face, top half-cell storage and sink; positive outward.
fn trial_v_top(state: &WaterState, input: WaterStepInput<'_>, trial: &VaporWaterTrial) -> f64 {
    let n = trial.candidate.heads().len();
    let coordinates = input.mesh.coordinates();
    let dx = coordinates[n - 1] - coordinates[n - 2];
    trial.liquid_face_fluxes[n - 1] + trial.vapor_face_fluxes[n - 1]
        - (trial.candidate.water_contents()[n - 1] - state.water_contents()[n - 1]) * dx
            / 2.0
            / trial.timestep
        - input.sink[n - 1] * dx / 2.0
}

/// The `vTop` that `WatFlow` last assigned, rebuilt from the kept trial's stored
/// start-of-last-iteration state (`pre_solve_*`, `properties`); positive outward.
///
/// Mode mapping (audit section 4). The source value depends on `KodTop` at `Shift` entry of
/// the last iteration, which here is the mode the kept trial was solved with
/// (`solved_kod`; Rust holds one mode for all iterations of a solve):
/// - `solved_kod > 0` (head): the `Shift` expression (`WATFLOW.FOR:400-407`, no vapor
///   storage term). Audit row 2, and row 3 (flux flipped to `-4` by `Shift`; the value is
///   computed before the flip) is the same expression.
/// - `solved_kod < 0` (flux): the `Reset` value `-ST*h[N-1]-RT*h[N]+PT` before
///   `PT=PT-rTop` (`WATFLOW.FOR:293`), vapor storage included. Audit row 1, and row 4
///   (`Shift` `else` branch flips to head but assigns no `vTop`) is the same value.
///
/// A mode change between Picard iterations of one solve cannot be told apart in Rust and is
/// not represented.
fn watflow_v_top(
    state: &WaterState,
    input: WaterStepInput<'_>,
    context: &VaporWaterContext<'_>,
    trial: &VaporWaterTrial,
    solved_kod: i8,
) -> Result<f64, VaporAtmosphericError> {
    let n = trial.pre_solve_heads.len();
    let x = input.mesh.coordinates();
    let h = &trial.pre_solve_heads;
    let properties = &trial.properties;
    let rows_input = VaporWaterRowsInput {
        coordinates: x,
        gravity: input.mesh.inclination_cosine(),
        liquid_conductivities: &properties.liquid_conductivities,
        effective_capacities: &properties.effective_hydraulic_capacities,
        heads_new: h,
        liquid_water_old: state.water_contents(),
        liquid_water_new: &trial.pre_solve_liquid_water_contents,
        vapor_water_old: context.old.vapor_contents,
        vapor_water_new: &properties.vapor_contents,
        temperatures: context.temperature_estimate,
        sink: input.sink,
        timestep: trial.timestep,
        vapor: properties,
    };
    if solved_kod < 0 {
        let row = vapor_upper_flux_row(&rows_input, input.face_averaging)
            .map_err(WaterStepError::from)?;
        return Ok(-row.lower * h[n - 2] - row.diagonal * h[n - 1] + row.rhs);
    }
    let dx = x[n - 1] - x[n - 2];
    let dt = trial.timestep;
    let mean = |v: &[f64]| (v[n - 1] + v[n - 2]) / 2.0;
    let theta_new = trial.pre_solve_liquid_water_contents[n - 1];
    let theta_old = state.water_contents()[n - 1];
    let temperature = context.temperature_estimate;
    Ok(-mean(&properties.liquid_conductivities)
        * ((h[n - 1] - h[n - 2]) / dx + input.mesh.inclination_cosine())
        - (theta_new - theta_old) * dx / 2.0 / dt
        - input.sink[n - 1] * dx / 2.0
        - mean(&properties.vapor_head_conductivities) * (h[n - 1] - h[n - 2]) / dx
        - mean(&properties.vapor_thermal_conductivities)
            * (temperature[n - 1] - temperature[n - 2])
            / dx)
}

/// Vapor-coupled atmospheric step decomposed into the existing Flux/Head pairs.
///
/// Order, per `WATFLOW.FOR`/`TIME.FOR`: `SetBC` rain reset, `Shift` on the start-of-step
/// iterate (`context.initial_heads`, the driver's extrapolated predictor,
/// `Update` `WATFLOW.FOR:1097-1098`), solve under the selected pair, `Shift` on the
/// converged trial; a changed mode re-solves the step once from the old state. Fortran
/// switches inside the Picard loop, so this step-level re-solve is the D-10
/// approximation (one iteration of history differs); 31.4.1 decides whether it holds.
/// `input.upper` must be `Atmospheric { critical_head }` (`hCritA`, stored negative).
/// Does not mutate accepted state.
#[allow(clippy::too_many_arguments)]
pub fn advance_atmospheric_step_vapor(
    state: &WaterState,
    workspace: &WaterWorkspace,
    input: WaterStepInput<'_>,
    policy: WaterStepPolicy,
    schedule: &ForcingSchedule<'_>,
    vapor_state: VaporAtmosphericState,
    coupling: VaporAtmosphericCoupling,
    context: VaporWaterContext<'_>,
) -> Result<VaporAtmosphericStep, VaporAtmosphericError> {
    if coupling.surface_layer || coupling.ponding_threshold.is_some() {
        return Err(VaporAtmosphericError::SurfacePondingUnsupported);
    }
    let h_crit_a = -input.upper.critical_head()?.abs();
    let (step_input, rates) =
        clip_to_next_event(vapor_state.event_cursor, state.time(), input, schedule)?;
    let n = state.heads().len();
    let time = state.time();
    // rTop is piecewise constant over a forcing record (HYDRUS.FOR:573-628): at a record
    // boundary `SetBC` first sets rTop = -|Prec| (TIME.FOR:131, lMeteo) and runs the reset
    // below; the met update and HYDRUS.FOR:627-628 then set rTop = |rSoil| - |Prec|, for
    // either KodTop. Shift flips never change it mid-record.
    let at_boundary = vapor_state.record_cursor != Some(vapor_state.event_cursor);
    let r_top_old = if at_boundary {
        vapor_state.r_top
    } else {
        vapor_state.r_top_old
    };
    let r_top = if at_boundary {
        rates.evaporation - rates.precipitation
    } else {
        vapor_state.r_top
    };
    let r_top_setbc = -rates.precipitation.abs();
    let mut switches = Vec::new();
    let mut initial_heads = context.initial_heads.to_vec();
    let mut kod = vapor_state.kod_top;
    let mut h_top = vapor_state.h_top;

    // SetBC rain reset (TIME.FOR:133-141, iModel != 3, WLayer false). It reads the interim
    // rTop = -|Prec|, so under lMeteo it cannot fire; ported as written.
    if at_boundary && r_top_setbc > 0.0 && r_top_old < 0.0 {
        let mut x_limit = 0.0;
        if kod == 4 || initial_heads[n - 1] > x_limit {
            x_limit = -0.01 * coupling.x_conv;
            if kod != -4 {
                switches.push(VaporSwitchRecord {
                    stage: VaporSwitchStage::Reset,
                    from_kod: kod,
                    to_kod: -4,
                    time,
                    top_head: initial_heads[n - 1],
                    v_top: vapor_state.v_top,
                    second_shift_would_flip: false,
                });
            }
            initial_heads[n - 1] = x_limit;
            kod = -4;
        }
    }
    // Shift on the start-of-step iterate.
    let (pre_kod, pre_h) = fortran_top_switch(
        kod,
        h_top,
        r_top,
        vapor_state.v_top,
        initial_heads[n - 1],
        h_crit_a,
    );
    if pre_kod != kod {
        switches.push(VaporSwitchRecord {
            stage: VaporSwitchStage::PreSolve,
            from_kod: kod,
            to_kod: pre_kod,
            time,
            top_head: initial_heads[n - 1],
            v_top: vapor_state.v_top,
            second_shift_would_flip: false,
        });
    }
    kod = pre_kod;
    h_top = pre_h;

    let solve = |kod: i8, h_top: f64| -> Result<VaporWaterTrial, VaporAtmosphericError> {
        let mut trial_input = step_input;
        trial_input.upper = upper_for(kod, h_top, rates);
        let trial_context = VaporWaterContext {
            initial_heads: &initial_heads,
            ..context
        };
        Ok(solve_vapor_water_trial(
            state,
            workspace,
            trial_input,
            policy,
            trial_context,
        )?)
    };
    let mut trial = solve(kod, h_top)?;
    let mut v_top = trial_v_top(state, step_input, &trial);
    let (post_kod, post_h) = fortran_top_switch(
        kod,
        h_top,
        r_top,
        v_top,
        trial.candidate.heads()[n - 1],
        h_crit_a,
    );
    if post_kod != kod {
        switches.push(VaporSwitchRecord {
            stage: VaporSwitchStage::PostSolve,
            from_kod: kod,
            to_kod: post_kod,
            time,
            top_head: trial.candidate.heads()[n - 1],
            v_top,
            second_shift_would_flip: false,
        });
        kod = post_kod;
        h_top = post_h;
        trial = solve(kod, h_top)?;
        v_top = trial_v_top(state, step_input, &trial);
        let (again, _) = fortran_top_switch(
            kod,
            h_top,
            r_top,
            v_top,
            trial.candidate.heads()[n - 1],
            h_crit_a,
        );
        if again != kod {
            if let Some(last) = switches.last_mut() {
                last.second_shift_would_flip = true;
            }
        }
    }
    let top_head = trial.candidate.heads()[n - 1];
    let mut cursor = vapor_state.event_cursor;
    while cursor < schedule.events().len() && trial.accepted_time >= schedule.events()[cursor].time
    {
        cursor += 1;
    }
    let watflow_v_top = watflow_v_top(state, step_input, &context, &trial, kod)?;
    Ok(VaporAtmosphericStep {
        below_critical_head: kod < 0 && top_head < h_crit_a,
        state: VaporAtmosphericState {
            kod_top: kod,
            h_top,
            r_top_old,
            r_top,
            record_cursor: Some(vapor_state.event_cursor),
            v_top,
            event_cursor: cursor,
        },
        switches,
        watflow_v_top,
        trial,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hydraulics::{
        Evaluation, FaceAveraging, HydraulicDerivatives, HydraulicModel, Mesh1D,
    };
    use crate::{HydraulicError, LowerBoundaryMode, UpperBoundary};

    struct LinearModel;

    impl HydraulicModel for LinearModel {
        fn evaluate(&self, head: f64) -> Result<Evaluation, HydraulicError> {
            Ok(Evaluation {
                theta: 0.2 + 0.1 * head,
                conductivity: 1.0,
                capacity: 0.1,
            })
        }
        fn derivatives(&self, _head: f64) -> Result<HydraulicDerivatives, HydraulicError> {
            Ok(HydraulicDerivatives {
                dtheta_dhead: 0.1,
                dconductivity_dhead: 0.0,
                dcapacity_dhead: 0.0,
            })
        }
    }

    const ROW: BoundaryRow = BoundaryRow {
        lower: 0.0,
        diagonal: 1.0,
        upper: 0.0,
        rhs: 0.0,
    };

    fn input<'a>(
        mesh: &'a Mesh1D,
        materials: &'a [&'a dyn HydraulicModel],
        sink: &'a [f64],
        upper: UpperBoundary,
    ) -> WaterStepInput<'a> {
        WaterStepInput {
            mesh,
            materials,
            sink,
            root_uptake: None,
            timestep: 2.0,
            target_time: 2.0,
            face_averaging: FaceAveraging::Arithmetic,
            lower: LowerBoundaryMode::FixedHead {
                head: 0.0,
                row: ROW,
                flux: 0.0,
            },
            upper,
        }
    }

    fn mesh() -> Mesh1D {
        Mesh1D::new(vec![0.0, 1.0, 2.0], vec![0, 0, 0], None, 1, 1, 1.0).unwrap()
    }

    fn rates(precipitation: f64) -> AtmosphericRates {
        AtmosphericRates {
            precipitation,
            evaporation: 0.0,
        }
    }

    #[test]
    fn mode_switches_between_flux_and_head() {
        use UpperBoundaryMode::{AtmosphericFlux as Flux, PondedHead as Head};
        // Infiltration demand with top head above critical forces head control.
        assert_eq!(select_mode(Flux, 1.0, 0.5, 0.0, 1.0, 0.0), Head);
        // Evaporation demand with top head below critical forces head control.
        assert_eq!(select_mode(Flux, -1.0, -0.5, 0.0, -1.0, 0.0), Head);
        // Flux mode stays flux while the head is within bounds.
        assert_eq!(select_mode(Flux, 1.0, -0.5, 0.0, 1.0, 0.0), Flux);
        // Head mode returns to flux once supply meets demand and nothing is ponded.
        assert_eq!(select_mode(Head, 1.0, -0.5, 0.0, 1.0, 0.0), Flux);
        // Surface storage or unmet supply keeps head control.
        assert_eq!(select_mode(Head, 1.0, -0.5, 0.0, 1.0, 0.1), Head);
        assert_eq!(select_mode(Head, 1.0, -0.5, 0.0, 0.5, 0.0), Head);
        assert_eq!(select_mode(Head, -1.0, 0.5, 0.0, -0.5, 0.0), Head);
        // Opposite-direction flux (e.g. infiltration ponding ending as evaporation starts)
        // releases PondedHead back to AtmosphericFlux when nothing is ponded.
        assert_eq!(select_mode(Head, -0.14, 0.0, -1.0e5, 0.6, 0.0), Flux);
        assert_eq!(select_mode(Head, 0.2, -10.0, 0.0, -0.1, 0.0), Flux);
    }

    #[test]
    fn ponding_onset_and_drain_through_decide_transition() {
        use UpperBoundaryMode::{AtmosphericFlux as Flux, PondedHead as Head};
        let mesh = mesh();
        let model = LinearModel;
        let materials: [&dyn HydraulicModel; 1] = [&model];
        let sink = [0.0; 3];
        let input = input(
            &mesh,
            &materials,
            &sink,
            UpperBoundary::Atmospheric { critical_head: 0.0 },
        );
        // Onset: top head above critical under infiltration leaves flux mode.
        let state = WaterState::new(0.0, vec![0.0; 3], vec![0.2; 3]).unwrap();
        let mut workspace = WaterWorkspace::with_transition_capacity(3, 4).unwrap();
        workspace.trial_heads.copy_from_slice(&[0.0, 0.0, 5.0]);
        let decision =
            decide_transition(rates(1.0), Flux, &mut workspace, &state, input, 2.0).unwrap();
        assert!(!decision.stable);
        assert_eq!(decision.soil_flux, 1.0);
        assert_eq!(decision.ponded_depth, 0.0);
        assert_eq!(workspace.atmospheric_transition_count, 1);
        let recorded = workspace.atmospheric_transitions[0];
        assert_eq!((recorded.from_mode, recorded.to_mode), (Flux, Head));
        assert_eq!(recorded.top_head, 5.0);

        // Drain: ponded storage shrinks by the soil flux while head control holds.
        let mut state = WaterState::new(0.0, vec![0.0; 3], vec![0.0; 3]).unwrap();
        state.atmospheric.ponded_depth = 0.5;
        state.atmospheric.upper_mode = Head;
        let mut workspace = WaterWorkspace::with_transition_capacity(3, 4).unwrap();
        workspace.trial_heads.copy_from_slice(&[0.0, 0.0, -1.0]);
        let decision =
            decide_transition(rates(0.0), Head, &mut workspace, &state, input, 2.0).unwrap();
        assert!(decision.stable);
        assert!((decision.soil_flux - 0.025).abs() < 1e-15);
        assert!((decision.ponded_depth - 0.45).abs() < 1e-15);
        assert_eq!(workspace.atmospheric_transition_count, 0);

        // Fully drained storage clamps at zero and releases head control.
        state.atmospheric.ponded_depth = 0.01;
        let decision =
            decide_transition(rates(0.0), Head, &mut workspace, &state, input, 2.0).unwrap();
        assert!(!decision.stable);
        assert_eq!(decision.ponded_depth, 0.0);
        let recorded = workspace.atmospheric_transitions[0];
        assert_eq!((recorded.from_mode, recorded.to_mode), (Head, Flux));
    }

    #[test]
    fn prepare_step_requires_atmospheric_and_picks_condition() {
        use UpperBoundaryMode::{AtmosphericFlux as Flux, PondedHead as Head};
        let mesh = mesh();
        let model = LinearModel;
        let materials: [&dyn HydraulicModel; 1] = [&model];
        let sink = [0.0; 3];
        let state = WaterState::new(0.0, vec![0.0; 3], vec![0.2; 3]).unwrap();
        let mut workspace = WaterWorkspace::new(3).unwrap();
        workspace.evaluated_conductivity.fill(1.0);
        workspace.evaluated_capacity.fill(0.1);
        workspace.evaluated_theta.fill(0.2);
        let assembly = |upper_mode| AtmosphericAssembly {
            rates: rates(0.5),
            upper_mode,
            ponded_depth: 0.0,
        };

        let neumann = input(
            &mesh,
            &materials,
            &sink,
            UpperBoundary::Flux {
                flux: 0.0,
                row: ROW,
            },
        );
        let result = assembly(Flux).prepare_step(&workspace, &state, neumann, 2.0);
        assert!(matches!(
            result,
            Err(WaterStepError::InvalidUpperBoundary { .. })
        ));

        let dirichlet = input(
            &mesh,
            &materials,
            &sink,
            UpperBoundary::Atmospheric {
                critical_head: -3.0,
            },
        );
        workspace.trial_heads.copy_from_slice(&[0.0, 0.0, -4.0]);
        let plan = assembly(Flux)
            .prepare_step(&workspace, &state, dirichlet, 2.0)
            .unwrap();
        assert_eq!(plan.mode, Flux);
        assert_eq!(plan.condition, BoundaryCondition::Neumann { flux: 0.5 });

        workspace.trial_heads.copy_from_slice(&[0.0, 0.0, -2.0]);
        let plan = assembly(Flux)
            .prepare_step(&workspace, &state, dirichlet, 2.0)
            .unwrap();
        assert_eq!(plan.mode, Head);
        assert_eq!(plan.condition, BoundaryCondition::Dirichlet { value: -3.0 });
    }

    #[test]
    fn top_flux_for_heads_uses_active_hysteretic_evaluation_under_ponding() {
        use crate::hydraulics::{
            HysteresisMode, HystereticVanGenuchtenModel, HystereticVanGenuchtenParameters,
            InitialBranch, VanGenuchtenParameters,
        };

        let drying = VanGenuchtenParameters::new(0.08, 0.43, 0.025, 1.8, 1.5).unwrap();
        let params = HystereticVanGenuchtenParameters::new(drying, 0.36, 0.05, 1.5).unwrap();
        let model = HystereticVanGenuchtenModel::new(params).unwrap();
        let materials: [&dyn HydraulicModel; 1] = [&model];
        let mesh = mesh();
        let sink = [0.0; 3];
        let heads = vec![-200.0, -100.0, -50.0];
        let (hyst, init_theta) = HysteresisState::new_lenhard_with_initial_theta(
            InitialBranch::Drying,
            &heads,
            &[0, 0, 0],
            &[&params],
        )
        .unwrap();
        let state = WaterState::new(0.0, heads, init_theta)
            .unwrap()
            .with_hysteresis(hyst)
            .unwrap();
        let mut workspace =
            WaterWorkspace::with_hysteresis(3, 4, HysteresisMode::LenhardEntrappedAir).unwrap();
        workspace.snapshot(&state).unwrap();
        workspace.trial_heads.copy_from_slice(&[-200.0, -10.0, 0.0]);

        let inp = input(
            &mesh,
            &materials,
            &sink,
            UpperBoundary::Atmospheric { critical_head: 0.0 },
        );
        let flux = top_flux_for_heads(&workspace, &state, inp, 0.1).unwrap();

        let HysteresisState::Lenhard(ref len) = state.hysteresis().unwrap() else {
            panic!("expected Lenhard state");
        };
        let top_eval = evaluate_lenhard_node(&params, &len.node(2).unwrap(), 0.0, -50.0)
            .unwrap()
            .evaluation;
        let prev_eval = evaluate_lenhard_node(&params, &len.node(1).unwrap(), -10.0, -100.0)
            .unwrap()
            .evaluation;
        let expected_lenhard =
            0.5 * (top_eval.conductivity + prev_eval.conductivity) * ((0.0 - (-10.0)) / 1.0 + 1.0)
                + (top_eval.theta - state.water_contents()[2]) * 1.0 / (2.0 * 0.1);
        assert!((flux - expected_lenhard).abs() <= 1.0e-14);

        let top_dry = model.evaluate(0.0).unwrap();
        let prev_dry = model.evaluate(-10.0).unwrap();
        let dry_flux =
            0.5 * (top_dry.conductivity + prev_dry.conductivity) * ((0.0 - (-10.0)) / 1.0 + 1.0)
                + (top_dry.theta - state.water_contents()[2]) * 1.0 / (2.0 * 0.1);
        assert!((flux - dry_flux).abs() > 0.5);
    }

    #[test]
    fn atmospheric_step_with_runoff_clears_ponding_and_rolls_back_on_error() {
        use crate::{ForcingEvent, ForcingUnits};

        let mesh = mesh();
        let model = LinearModel;
        let materials: [&dyn HydraulicModel; 1] = [&model];
        let sink = [0.0; 3];
        let mut inp = input(
            &mesh,
            &materials,
            &sink,
            UpperBoundary::Atmospheric { critical_head: 0.1 },
        );
        inp.lower = LowerBoundaryMode::PrescribedFlux { flux: 0.0 };
        inp.timestep = 1.0;
        inp.target_time = 1.0;

        let schedule = ForcingSchedule::new(
            AtmosphericRates {
                precipitation: 1.0,
                evaporation: 0.0,
            },
            vec![ForcingEvent {
                time: 1.0,
                rates: AtmosphericRates {
                    precipitation: 0.0,
                    evaporation: 0.2,
                },
            }],
            ForcingUnits {
                time: "hour",
                water_depth_rate: "cm/hour",
            },
        )
        .unwrap();

        let mut state = WaterState::new(0.0, vec![0.0; 3], vec![0.2; 3]).unwrap();
        let mut workspace = WaterWorkspace::with_transition_capacity(3, 8).unwrap();
        let policy = WaterStepPolicy {
            max_iterations: 8,
            head_tolerance: 1.0e-8,
            water_tolerance: 1.0e-8,
            minimum_timestep: 1.0e-4,
            retry_factor: 2.0,
            minimum_pivot: 1.0e-12,
        };

        let r1 = advance_atmospheric_step_with_runoff(
            &mut state,
            &mut workspace,
            inp,
            policy,
            &schedule,
            100.0,
        )
        .unwrap();
        assert_eq!(
            state.atmospheric().upper_mode,
            UpperBoundaryMode::PondedHead
        );
        assert_eq!(state.atmospheric().ponded_depth, 0.0);
        assert!(r1.balance.surface_storage_change > 0.0);

        // Evaporation step fails if max_iterations is too tight, restoring pre-reset head/mode.
        inp.target_time = 2.0;
        inp.upper = UpperBoundary::Atmospheric {
            critical_head: -1000.0,
        };
        let before_err = state.clone();
        let strict = WaterStepPolicy {
            max_iterations: 1,
            minimum_timestep: 1.1,
            ..policy
        };
        assert!(advance_atmospheric_step_with_runoff(
            &mut state,
            &mut workspace,
            inp,
            strict,
            &schedule,
            100.0,
        )
        .is_err());
        assert_eq!(state, before_err);

        // With normal policy, switching from ponded infiltration to evaporation succeeds.
        advance_atmospheric_step_with_runoff(
            &mut state,
            &mut workspace,
            inp,
            policy,
            &schedule,
            100.0,
        )
        .unwrap();
        assert_eq!(
            state.atmospheric().upper_mode,
            UpperBoundaryMode::AtmosphericFlux
        );
        assert_eq!(state.atmospheric().ponded_depth, 0.0);
    }

    mod vapor_switch {
        use super::*;
        use crate::forcing::ForcingUnits;
        use crate::heat::config::HeatConfigInput;
        use crate::heat::vapor::kernels;
        use crate::heat::vapor::{
            VaporConfig, VaporConfigInput, VaporHistoryView, VaporPrimitiveInput,
            VaporSourceMaterial,
        };
        use crate::hydraulics::{VanGenuchtenModel, VanGenuchtenParameters};

        const H_CRIT: f64 = -105.0;

        fn config() -> VaporConfig {
            VaporConfig::new(VaporConfigInput {
                heat: HeatConfigInput {
                    l_vapor: true,
                    l_en_bal: false,
                    i_dual_por: 0,
                    l_w_dep: false,
                    i_model: 0,
                    domain_count: 1,
                    k_top_t: 1,
                    t_period: 0.0,
                    k_bot_t: 1,
                    campbell: false,
                },
                water_enabled: true,
                heat_enabled: true,
                i_enhanc: 1,
                hysteresis: 0,
                chemistry: false,
                density_coupling: false,
                centrifugal: false,
                top_temperature: 20.0,
                bottom_temperature: 20.0,
                x_conv: 1.0,
                t_conv: 1.0,
            })
            .unwrap()
        }

        /// Runs one vapor atmospheric step on a 3-node column at `top` head.
        fn run(
            top: f64,
            rates: AtmosphericRates,
            vapor_state: VaporAtmosphericState,
            coupling: VaporAtmosphericCoupling,
        ) -> Result<VaporAtmosphericStep, VaporAtmosphericError> {
            let model = VanGenuchtenModel::new(
                VanGenuchtenParameters::new(0.05, 0.45, 0.04, 1.6, 1.0e-5).unwrap(),
            )
            .unwrap();
            let mesh = Mesh1D::new(vec![0.0, 0.5, 1.0], vec![0; 3], None, 1, 1, 1.0).unwrap();
            let heads = vec![-100.0, -100.0, top];
            let theta: Vec<f64> = heads
                .iter()
                .map(|h| model.evaluate(*h).unwrap().theta)
                .collect();
            let state = WaterState::new(0.0, heads.clone(), theta.clone()).unwrap();
            let workspace = WaterWorkspace::new(3).unwrap();
            let temperature = [20.0; 3];
            let zero = [0.0; 3];
            let evals: Vec<_> = heads.iter().map(|h| model.evaluate(*h).unwrap()).collect();
            let conductivities: Vec<f64> = evals.iter().map(|e| e.conductivity).collect();
            let capacities: Vec<f64> = evals.iter().map(|e| e.capacity).collect();
            let vapor = kernels::evaluate(&VaporPrimitiveInput {
                heads: &heads,
                temperatures: &temperature,
                liquid_water_contents: &theta,
                liquid_conductivities: &conductivities,
                liquid_capacities: &capacities,
                material_indices: &[0; 3],
                saturated_water_contents: &[0.45],
                x_conv: 1.0,
                t_conv: 1.0,
            })
            .unwrap();
            let old = VaporHistoryView {
                time: 0.0,
                previous_timestep: None,
                heads: &heads,
                liquid_water_contents: &theta,
                temperatures: &temperature,
                vapor_contents: &vapor.vapor_contents,
                liquid_velocities: &zero,
                vapor_velocities: &zero,
                head_predictor: &heads,
            };
            let source = [VaporSourceMaterial {
                model: &model,
                table: None,
            }];
            let config = config();
            let context = VaporWaterContext {
                config: &config,
                old,
                temperature_estimate: &temperature,
                initial_heads: &heads,
                initial_material_heads: &heads,
                source_materials: &source,
            };
            let materials: [&dyn HydraulicModel; 1] = [&model];
            let sink = [0.0; 3];
            let input = WaterStepInput {
                mesh: &mesh,
                materials: &materials,
                sink: &sink,
                root_uptake: None,
                timestep: 0.1,
                target_time: 0.1,
                face_averaging: FaceAveraging::Arithmetic,
                lower: LowerBoundaryMode::FixedHead {
                    head: -100.0,
                    row: BoundaryRow {
                        lower: 0.0,
                        diagonal: 1.0,
                        upper: 0.0,
                        rhs: -100.0,
                    },
                    flux: 0.0,
                },
                upper: UpperBoundary::Atmospheric {
                    critical_head: -H_CRIT,
                },
            };
            let policy = WaterStepPolicy {
                max_iterations: 20,
                head_tolerance: 1.0e-8,
                water_tolerance: 1.0e-8,
                minimum_timestep: 1.0e-6,
                retry_factor: 3.0,
                minimum_pivot: 1.0e-14,
            };
            let schedule = ForcingSchedule::new(
                rates,
                Vec::new(),
                ForcingUnits {
                    time: "h",
                    water_depth_rate: "cm/h",
                },
            )
            .unwrap();
            advance_atmospheric_step_vapor(
                &state,
                &workspace,
                input,
                policy,
                &schedule,
                vapor_state,
                coupling,
                context,
            )
        }

        fn coupling() -> VaporAtmosphericCoupling {
            VaporAtmosphericCoupling::new(1.0).unwrap()
        }

        #[test]
        fn flux_switches_to_head_when_surface_reaches_critical_head() {
            let evaporation = AtmosphericRates {
                precipitation: 0.0,
                evaporation: 1.0e-2,
            };
            let step = run(
                -104.5,
                evaporation,
                VaporAtmosphericState::new(),
                coupling(),
            )
            .unwrap();
            assert_eq!(step.state.kod_top, 4);
            assert_eq!(step.state.h_top, H_CRIT);
            let record = step.switches.first().expect("a switch is recorded");
            assert_eq!((record.from_kod, record.to_kod), (-4, 4));
            assert!(!record.second_shift_would_flip);
            assert!((step.trial.candidate.heads()[2] - H_CRIT).abs() < 1.0e-6);
        }

        /// Hand assembly of `vTop` from the net forms (audit section 4) at the stored
        /// start-of-last-iteration state; `vapor_storage` is the `Reset`-only term.
        fn hand_v_top(step: &VaporAtmosphericStep, top: f64, with_vapor_storage: bool) -> f64 {
            let model = VanGenuchtenModel::new(
                VanGenuchtenParameters::new(0.05, 0.45, 0.04, 1.6, 1.0e-5).unwrap(),
            )
            .unwrap();
            let heads_old = [-100.0, -100.0, top];
            let theta_old: Vec<f64> = heads_old
                .iter()
                .map(|h| model.evaluate(*h).unwrap().theta)
                .collect();
            let conductivities: Vec<f64> = heads_old
                .iter()
                .map(|h| model.evaluate(*h).unwrap().conductivity)
                .collect();
            let capacities: Vec<f64> = heads_old
                .iter()
                .map(|h| model.evaluate(*h).unwrap().capacity)
                .collect();
            let vapor_old = kernels::evaluate(&VaporPrimitiveInput {
                heads: &heads_old,
                temperatures: &[20.0; 3],
                liquid_water_contents: &theta_old,
                liquid_conductivities: &conductivities,
                liquid_capacities: &capacities,
                material_indices: &[0; 3],
                saturated_water_contents: &[0.45],
                x_conv: 1.0,
                t_conv: 1.0,
            })
            .unwrap();
            let t = &step.trial;
            let p = &t.properties;
            let (hn, hm) = (t.pre_solve_heads[2], t.pre_solve_heads[1]);
            let (dx, half, dt, grav) = (0.5, 0.25, 0.1, 1.0);
            let temperature = [20.0_f64; 3];
            let liquid = (p.liquid_conductivities[2] + p.liquid_conductivities[1]) / 2.0;
            let vap_h = (p.vapor_head_conductivities[2] + p.vapor_head_conductivities[1]) / 2.0;
            let vap_t =
                (p.vapor_thermal_conductivities[2] + p.vapor_thermal_conductivities[1]) / 2.0;
            let mut v = -(liquid + vap_h) * (hn - hm) / dx
                - liquid * grav
                - (t.pre_solve_liquid_water_contents[2] - theta_old[2]) * half / dt
                - vap_t * (temperature[2] - temperature[1]) / dx;
            if with_vapor_storage {
                v -= (p.vapor_contents[2] - vapor_old.vapor_contents[2]) * half / dt;
            }
            v
        }

        #[test]
        fn watflow_v_top_matches_hand_assembly_in_both_modes() {
            // Flux mode: no switch, Reset form with vapor storage.
            let dry = AtmosphericRates {
                precipitation: 0.0,
                evaporation: 1.0e-6,
            };
            let flux = run(-100.0, dry, VaporAtmosphericState::new(), coupling()).unwrap();
            assert_eq!(flux.state.kod_top, -4);
            let expected = hand_v_top(&flux, -100.0, true);
            assert!((flux.watflow_v_top - expected).abs() <= 1.0e-12 * (1.0 + expected.abs()));
            assert_ne!(flux.watflow_v_top, flux.state.v_top);
            // Head mode: Shift form, no vapor storage term.
            let evaporation = AtmosphericRates {
                precipitation: 0.0,
                evaporation: 1.0e-2,
            };
            let head = run(
                -104.5,
                evaporation,
                VaporAtmosphericState::new(),
                coupling(),
            )
            .unwrap();
            assert_eq!(head.state.kod_top, 4);
            let expected = hand_v_top(&head, -104.5, false);
            assert!((head.watflow_v_top - expected).abs() <= 1.0e-12 * (1.0 + expected.abs()));
        }

        #[test]
        fn head_switches_to_flux_on_rain() {
            let rain = AtmosphericRates {
                precipitation: 1.0e-6,
                evaporation: 0.0,
            };
            let head_mode = VaporAtmosphericState {
                kod_top: 4,
                h_top: H_CRIT,
                r_top_old: 0.1,
                r_top: 0.1,
                record_cursor: None,
                v_top: 0.01,
                event_cursor: 0,
            };
            let step = run(H_CRIT, rain, head_mode, coupling()).unwrap();
            assert_eq!(step.switches[0].stage, VaporSwitchStage::PreSolve);
            assert_eq!(
                (step.switches[0].from_kod, step.switches[0].to_kod),
                (4, -4)
            );
            assert_eq!(step.state.kod_top, -4);
        }

        #[test]
        fn r_top_is_fixed_within_a_record_and_reset_at_the_boundary() {
            let head_mode = VaporAtmosphericState {
                kod_top: 4,
                h_top: H_CRIT,
                r_top_old: 0.0,
                r_top: 0.01,
                record_cursor: Some(0),
                v_top: 0.001,
                event_cursor: 0,
            };
            // Mid-record (same record cursor): the stored demand survives, whatever the
            // rates say, as after a mid-record flux-to-head switch.
            let quiet = AtmosphericRates {
                precipitation: 0.0,
                evaporation: 0.0,
            };
            let mid = run(H_CRIT, quiet, head_mode, coupling()).unwrap();
            assert_eq!(mid.state.r_top, 0.01);
            // Record boundary in head mode: rTop = |rSoil| - |Prec| (HYDRUS.FOR:627-628),
            // here 0 on a dry day with no evaporation, and rTopOld keeps the old value.
            let boundary = VaporAtmosphericState {
                record_cursor: None,
                ..head_mode
            };
            let next = run(H_CRIT, quiet, boundary, coupling()).unwrap();
            assert_eq!(next.state.r_top, 0.0);
            assert_eq!(next.state.r_top_old, 0.01);
            assert_eq!(next.state.record_cursor, Some(0));
        }

        #[test]
        fn surface_ponding_is_rejected_explicitly() {
            let rates = rates(0.0);
            let mut layered = coupling();
            layered.surface_layer = true;
            let error = run(-500.0, rates, VaporAtmosphericState::new(), layered).unwrap_err();
            assert_eq!(error, VaporAtmosphericError::SurfacePondingUnsupported);
            assert!(error.to_string().contains("WLayer/hCritS"));
        }

        #[test]
        fn top_switch_follows_shift_order() {
            // Flux mode, head above zero: head mode at zero.
            assert_eq!(fortran_top_switch(-4, 0.0, 1.0, 0.0, 0.5, H_CRIT), (4, 0.0));
            // Flux mode at hCritA wins over the ponding test.
            assert_eq!(
                fortran_top_switch(-4, 0.0, 1.0, 0.0, H_CRIT, H_CRIT),
                (4, H_CRIT)
            );
            // Head mode, supply below demand with matching signs: stays.
            assert_eq!(
                fortran_top_switch(4, H_CRIT, 1.0, 0.5, H_CRIT, H_CRIT),
                (4, H_CRIT)
            );
            // 0.99*hCritA rule needs rTop < 0 and flips to flux.
            assert_eq!(
                fortran_top_switch(4, H_CRIT, -1.0, -2.0, -119.0, H_CRIT).0,
                -4
            );
        }
    }
}

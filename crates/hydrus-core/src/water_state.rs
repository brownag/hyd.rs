use crate::atmospheric::{AtmosphericState, AtmosphericTransition, UpperBoundaryMode};
use crate::hydraulics::{HysteresisMode, HysteresisState};
use crate::WaterStepError;

/// Accepted single-domain water fields and accepted-only accounting.
/// Atmospheric mode and surface storage share the same acceptance boundary:
/// rejected nonlinear trials never alter either field.
#[derive(Clone, Debug, PartialEq)]
pub struct WaterState {
    pub(crate) time: f64,
    pub(crate) heads: Vec<f64>,
    pub(crate) water_contents: Vec<f64>,
    pub(crate) accounting: WaterAccounting,
    pub(crate) atmospheric: AtmosphericState,
    pub(crate) hysteresis: Option<HysteresisState>,
    pub(crate) theta_immobile: Option<Vec<f64>>,
}

/// Counters and cumulative diagnostics changed only by accepted steps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WaterAccounting {
    pub accepted_steps: u64,
    pub cumulative_iterations: u64,
    pub cumulative_storage_change: f64,
    pub cumulative_boundary_flux: f64,
    pub cumulative_sink: f64,
}

impl WaterState {
    pub fn new(
        time: f64,
        heads: Vec<f64>,
        water_contents: Vec<f64>,
    ) -> Result<Self, WaterStepError> {
        validate_finite("time", &[time])?;
        if heads.len() < 3 || heads.len() != water_contents.len() {
            return Err(WaterStepError::InvalidState {
                reason: "heads and water contents must have the same length of at least three",
            });
        }
        validate_finite("heads", &heads)?;
        validate_finite("water_contents", &water_contents)?;
        Ok(Self {
            time,
            heads,
            water_contents,
            accounting: WaterAccounting::default(),
            atmospheric: AtmosphericState::default(),
            hysteresis: None,
            theta_immobile: None,
        })
    }

    /// Constructs a water state with opt-in immobile-domain water contents for dual-porosity runs (`iDualPor = 1, 2`).
    pub fn new_dual_porosity(
        time: f64,
        heads: Vec<f64>,
        water_contents: Vec<f64>,
        theta_immobile: Vec<f64>,
    ) -> Result<Self, WaterStepError> {
        let mut state = Self::new(time, heads, water_contents)?;
        if theta_immobile.len() != state.heads.len() {
            return Err(WaterStepError::DimensionMismatch);
        }
        validate_finite("theta_immobile", &theta_immobile)?;
        state.theta_immobile = Some(theta_immobile);
        Ok(state)
    }

    /// Attaches validated per-node hysteresis state to this water state.
    pub fn with_hysteresis(mut self, hysteresis: HysteresisState) -> Result<Self, WaterStepError> {
        if self.theta_immobile.is_some() {
            return Err(WaterStepError::UnsupportedConfiguration {
                name: "hysteresis_with_dual_porosity",
                value: 1,
            });
        }
        if hysteresis.node_count() != self.heads.len() {
            return Err(WaterStepError::InvalidState {
                reason: "hysteresis node count must match water state",
            });
        }
        if hysteresis.validate(self.heads.len()).is_err() {
            return Err(WaterStepError::InvalidState {
                reason: "invalid hysteresis state",
            });
        }
        self.hysteresis = Some(hysteresis);
        Ok(self)
    }

    pub fn time(&self) -> f64 {
        self.time
    }
    pub fn heads(&self) -> &[f64] {
        &self.heads
    }
    pub fn water_contents(&self) -> &[f64] {
        &self.water_contents
    }
    pub fn accounting(&self) -> WaterAccounting {
        self.accounting
    }
    pub fn atmospheric(&self) -> AtmosphericState {
        self.atmospheric
    }
    pub fn hysteresis(&self) -> Option<&HysteresisState> {
        self.hysteresis.as_ref()
    }
    pub fn immobile_water_contents(&self) -> Option<&[f64]> {
        self.theta_immobile.as_deref()
    }
}

/// Borrowed accepted water values used to couple one solute step.
#[derive(Clone, Copy, Debug)]
pub struct AcceptedWaterSnapshot<'a> {
    pub accepted_time: f64,
    pub water_contents: &'a [f64],
    /// `node_count + 1` fluxes: lower boundary, internal faces, upper boundary.
    /// All entries are signed positive toward increasing mesh coordinates.
    /// Nodes are in ascending coordinate order and the upper boundary is the
    /// last node, so positive means toward the upper boundary.
    pub face_fluxes: &'a [f64],
}

/// Fixed-size buffers owned by one water simulation.
#[derive(Clone, Debug)]
pub struct WaterWorkspace {
    pub(crate) lower: Vec<f64>,
    pub(crate) diagonal: Vec<f64>,
    pub(crate) upper: Vec<f64>,
    pub(crate) rhs: Vec<f64>,
    pub(crate) trial_heads: Vec<f64>,
    pub(crate) trial_water: Vec<f64>,
    pub(crate) pre_solve_heads: Vec<f64>,
    pub(crate) evaluated_theta: Vec<f64>,
    pub(crate) evaluated_conductivity: Vec<f64>,
    pub(crate) evaluated_capacity: Vec<f64>,
    pub(crate) trial_sink: Vec<f64>,
    /// Accepted-step face fluxes, `node_count + 1`, written only on acceptance.
    pub(crate) face_fluxes: Vec<f64>,
    snapshot_heads: Vec<f64>,
    snapshot_water: Vec<f64>,
    snapshot_time: f64,
    snapshot_accounting: WaterAccounting,
    /// Snapshot includes the complete accepted atmospheric history.
    snapshot_atmospheric: AtmosphericState,
    pub(crate) snapshot_hysteresis: Option<HysteresisState>,
    pub(crate) trial_hysteresis: Option<HysteresisState>,
    pub(crate) snapshot_immobile: Vec<f64>,
    pub(crate) trial_immobile_water: Vec<f64>,
    pub(crate) trial_immobile_sink: Vec<f64>,
    pub(crate) trial_immobile_w_transf: f64,
    pub(crate) atmospheric_transitions: Vec<AtmosphericTransition>,
    pub(crate) atmospheric_transition_count: usize,
}

impl WaterWorkspace {
    pub fn new(node_count: usize) -> Result<Self, WaterStepError> {
        Self::with_transition_capacity(node_count, 0)
    }

    /// Preallocates room for a complete atmospheric trace. Provision at least
    /// `WaterStepPolicy::max_iterations` entries before an atmospheric step.
    pub fn with_transition_capacity(
        node_count: usize,
        transition_capacity: usize,
    ) -> Result<Self, WaterStepError> {
        if node_count < 3 {
            return Err(WaterStepError::InvalidWorkspace {
                reason: "node count must be at least three",
            });
        }
        Ok(Self {
            lower: vec![0.0; node_count],
            diagonal: vec![0.0; node_count],
            upper: vec![0.0; node_count],
            rhs: vec![0.0; node_count],
            trial_heads: vec![0.0; node_count],
            trial_water: vec![0.0; node_count],
            pre_solve_heads: vec![0.0; node_count],
            evaluated_theta: vec![0.0; node_count],
            evaluated_conductivity: vec![0.0; node_count],
            evaluated_capacity: vec![0.0; node_count],
            trial_sink: vec![0.0; node_count],
            face_fluxes: vec![0.0; node_count + 1],
            snapshot_heads: vec![0.0; node_count],
            snapshot_water: vec![0.0; node_count],
            snapshot_time: 0.0,
            snapshot_accounting: WaterAccounting::default(),
            snapshot_atmospheric: AtmosphericState::default(),
            snapshot_hysteresis: None,
            trial_hysteresis: None,
            snapshot_immobile: Vec::new(),
            trial_immobile_water: Vec::new(),
            trial_immobile_sink: Vec::new(),
            trial_immobile_w_transf: 0.0,
            atmospheric_transitions: vec![
                AtmosphericTransition {
                    from_mode: UpperBoundaryMode::AtmosphericFlux,
                    to_mode: UpperBoundaryMode::AtmosphericFlux,
                    demand: 0.0,
                    top_head: 0.0,
                    soil_flux: 0.0,
                    candidate_surface_storage: 0.0,
                };
                transition_capacity
            ],
            atmospheric_transition_count: 0,
        })
    }

    /// Preallocates workspace buffers including rollback-safe hysteresis state.
    pub fn with_hysteresis(
        node_count: usize,
        transition_capacity: usize,
        mode: HysteresisMode,
    ) -> Result<Self, WaterStepError> {
        let mut workspace = Self::with_transition_capacity(node_count, transition_capacity)?;
        workspace.enable_hysteresis(mode)?;
        Ok(workspace)
    }

    /// Preallocates workspace buffers including rollback-safe dual-porosity immobile buffers.
    pub fn new_dual_porosity(
        node_count: usize,
        transition_capacity: usize,
    ) -> Result<Self, WaterStepError> {
        let mut workspace = Self::with_transition_capacity(node_count, transition_capacity)?;
        workspace.enable_dual_porosity()?;
        Ok(workspace)
    }

    /// Preallocates fixed-size immobile-domain snapshot and trial buffers on this workspace.
    pub fn enable_dual_porosity(&mut self) -> Result<(), WaterStepError> {
        if self.snapshot_hysteresis.is_some() || self.trial_hysteresis.is_some() {
            return Err(WaterStepError::UnsupportedConfiguration {
                name: "hysteresis_with_dual_porosity",
                value: 1,
            });
        }
        let count = self.node_count();
        self.snapshot_immobile = vec![0.0; count];
        self.trial_immobile_water = vec![0.0; count];
        self.trial_immobile_sink = vec![0.0; count];
        self.trial_immobile_w_transf = 0.0;
        Ok(())
    }

    /// Preallocates or reconfigures hysteresis snapshot and trial buffers for `mode`.
    pub fn enable_hysteresis(&mut self, mode: HysteresisMode) -> Result<(), WaterStepError> {
        if !self.snapshot_immobile.is_empty()
            || !self.trial_immobile_water.is_empty()
            || !self.trial_immobile_sink.is_empty()
        {
            return Err(WaterStepError::UnsupportedConfiguration {
                name: "hysteresis_with_dual_porosity",
                value: 1,
            });
        }
        let count = self.node_count();
        self.snapshot_hysteresis = Some(HysteresisState::preallocate_for_workspace(count, mode)?);
        self.trial_hysteresis = Some(HysteresisState::preallocate_for_workspace(count, mode)?);
        Ok(())
    }

    pub fn node_count(&self) -> usize {
        self.trial_heads.len()
    }

    pub(crate) fn snapshot(&mut self, state: &WaterState) -> Result<(), WaterStepError> {
        self.snapshot_heads.copy_from_slice(&state.heads);
        self.snapshot_water.copy_from_slice(&state.water_contents);
        self.snapshot_time = state.time;
        self.snapshot_accounting = state.accounting;
        self.snapshot_atmospheric = state.atmospheric;
        self.trial_heads.copy_from_slice(&state.heads);
        self.trial_water.copy_from_slice(&state.water_contents);
        self.pre_solve_heads.copy_from_slice(&state.heads);
        match (
            &mut self.snapshot_hysteresis,
            &mut self.trial_hysteresis,
            &state.hysteresis,
        ) {
            (Some(snapshot), Some(trial), Some(accepted)) => {
                snapshot
                    .copy_from(accepted)
                    .map_err(|_| WaterStepError::InvalidWorkspace {
                        reason: "workspace hysteresis buffers do not match state",
                    })?;
                trial
                    .copy_from(accepted)
                    .map_err(|_| WaterStepError::InvalidWorkspace {
                        reason: "workspace hysteresis buffers do not match state",
                    })?;
            }
            (None, None, None) => {}
            _ => {
                return Err(WaterStepError::InvalidWorkspace {
                    reason: "workspace hysteresis buffers do not match state",
                });
            }
        }
        match &state.theta_immobile {
            Some(accepted) => {
                if self.snapshot_immobile.len() != accepted.len()
                    || self.trial_immobile_water.len() != accepted.len()
                    || self.trial_immobile_sink.len() != accepted.len()
                {
                    return Err(WaterStepError::InvalidWorkspace {
                        reason: "workspace dual-porosity buffers do not match state",
                    });
                }
                self.snapshot_immobile.copy_from_slice(accepted);
                self.trial_immobile_water.copy_from_slice(accepted);
                self.trial_immobile_sink.fill(0.0);
                self.trial_immobile_w_transf = 0.0;
            }
            None => {
                if !self.snapshot_immobile.is_empty()
                    || !self.trial_immobile_water.is_empty()
                    || !self.trial_immobile_sink.is_empty()
                {
                    return Err(WaterStepError::InvalidWorkspace {
                        reason: "workspace dual-porosity buffers do not match state",
                    });
                }
            }
        }
        Ok(())
    }

    pub(crate) fn restore(&mut self, state: &mut WaterState) -> Result<(), WaterStepError> {
        state.heads.copy_from_slice(&self.snapshot_heads);
        state.water_contents.copy_from_slice(&self.snapshot_water);
        state.time = self.snapshot_time;
        state.accounting = self.snapshot_accounting;
        state.atmospheric = self.snapshot_atmospheric;
        self.trial_heads.copy_from_slice(&self.snapshot_heads);
        self.trial_water.copy_from_slice(&self.snapshot_water);
        self.pre_solve_heads.copy_from_slice(&self.snapshot_heads);
        match (
            &self.snapshot_hysteresis,
            &mut self.trial_hysteresis,
            &mut state.hysteresis,
        ) {
            (Some(snapshot), Some(trial), Some(accepted)) => {
                accepted
                    .copy_from(snapshot)
                    .map_err(|_| WaterStepError::InvalidWorkspace {
                        reason: "workspace hysteresis buffers do not match state",
                    })?;
                trial
                    .copy_from(snapshot)
                    .map_err(|_| WaterStepError::InvalidWorkspace {
                        reason: "workspace hysteresis buffers do not match state",
                    })?;
            }
            (None, None, None) => {}
            _ => {
                return Err(WaterStepError::InvalidWorkspace {
                    reason: "workspace hysteresis buffers do not match state",
                });
            }
        }
        match &mut state.theta_immobile {
            Some(accepted) => {
                if self.snapshot_immobile.len() != accepted.len()
                    || self.trial_immobile_water.len() != accepted.len()
                    || self.trial_immobile_sink.len() != accepted.len()
                {
                    return Err(WaterStepError::InvalidWorkspace {
                        reason: "workspace dual-porosity buffers do not match state",
                    });
                }
                accepted.copy_from_slice(&self.snapshot_immobile);
                self.trial_immobile_water
                    .copy_from_slice(&self.snapshot_immobile);
                self.trial_immobile_sink.fill(0.0);
                self.trial_immobile_w_transf = 0.0;
            }
            None => {
                if !self.snapshot_immobile.is_empty()
                    || !self.trial_immobile_water.is_empty()
                    || !self.trial_immobile_sink.is_empty()
                {
                    return Err(WaterStepError::InvalidWorkspace {
                        reason: "workspace dual-porosity buffers do not match state",
                    });
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn validate_finite(name: &'static str, values: &[f64]) -> Result<(), WaterStepError> {
    if values.iter().any(|value| !value.is_finite()) {
        return Err(WaterStepError::NonFiniteInput { name });
    }
    Ok(())
}

#[cfg(test)]
mod hysteresis_state_tests {
    use super::*;
    use crate::hydraulics::{
        HystereticVanGenuchtenParameters, InitialBranch, VanGenuchtenParameters,
    };

    fn sample_params() -> HystereticVanGenuchtenParameters {
        let drying = VanGenuchtenParameters::new(0.05, 0.45, 0.02, 1.8, 10.0).unwrap();
        HystereticVanGenuchtenParameters::new(drying, 0.40, 0.04, 6.0).unwrap()
    }

    #[test]
    fn water_state_with_hysteresis_validates_node_count_and_invariants() {
        let params = sample_params();
        let mats = [&params];
        let heads = vec![-100.0; 3];
        let theta = vec![0.25; 3];
        let kp = HysteresisState::new_kool_parker(
            HysteresisMode::KoolParkerRetentionAndConductivity,
            InitialBranch::Drying,
            &heads,
            &[0; 3],
            &mats,
        )
        .unwrap();

        let state = WaterState::new(0.0, heads.clone(), theta.clone())
            .unwrap()
            .with_hysteresis(kp.clone())
            .unwrap();
        assert_eq!(state.hysteresis(), Some(&kp));

        let wrong_len = WaterState::new(0.0, vec![-100.0; 4], vec![0.25; 4])
            .unwrap()
            .with_hysteresis(kp);
        assert!(matches!(
            wrong_len,
            Err(WaterStepError::InvalidState { .. })
        ));

        let mut bad_kp =
            HysteresisState::preallocate_for_workspace(3, HysteresisMode::KoolParkerRetention)
                .unwrap();
        if let HysteresisState::KoolParker(ref mut inner) = bad_kp {
            inner.kappa[1] = 0;
        }
        let invalid = WaterState::new(0.0, heads, theta)
            .unwrap()
            .with_hysteresis(bad_kp);
        assert!(matches!(invalid, Err(WaterStepError::InvalidState { .. })));
    }

    #[test]
    fn workspace_snapshot_and_restore_preserve_hysteresis_atomically_without_reallocating() {
        let params = sample_params();
        let mats = [&params];
        let heads = vec![-100.0; 3];
        let kp = HysteresisState::new_kool_parker(
            HysteresisMode::KoolParkerRetentionAndConductivity,
            InitialBranch::Drying,
            &heads,
            &[0; 3],
            &mats,
        )
        .unwrap();
        let mut state = WaterState::new(1.0, heads.clone(), vec![0.25; 3])
            .unwrap()
            .with_hysteresis(kp)
            .unwrap();
        let original = state.clone();
        let mut workspace = WaterWorkspace::with_hysteresis(
            3,
            0,
            HysteresisMode::KoolParkerRetentionAndConductivity,
        )
        .unwrap();

        workspace.snapshot(&state).unwrap();
        let (trial_ptr, trial_cap) = match workspace.trial_hysteresis.as_ref().unwrap() {
            HysteresisState::KoolParker(kp) => (kp.a_th_s().as_ptr(), kp.a_th_s.capacity()),
            _ => unreachable!(),
        };

        if let Some(HysteresisState::KoolParker(kp)) = workspace.trial_hysteresis.as_mut() {
            kp.kappa[1] = 1;
            kp.kappa_old[1] = -1;
            kp.a_th_s[1] = 0.77;
            kp.th_rr[1] = 0.12;
            kp.a_ks[1] = 0.65;
            kp.con_r[1] = 0.3;
            kp.con_o[1] = 0.9;
        }
        if let Some(HysteresisState::KoolParker(kp)) = state.hysteresis.as_mut() {
            kp.a_th_s[1] = 0.55;
        }
        workspace.trial_heads[1] = -10.0;
        workspace.trial_water[1] = 0.39;
        workspace.pre_solve_heads[1] = -20.0;

        workspace.restore(&mut state).unwrap();
        assert_eq!(state, original);
        assert_eq!(workspace.trial_heads, original.heads);
        assert_eq!(workspace.trial_water, original.water_contents);
        assert_eq!(workspace.pre_solve_heads, original.heads);
        assert_eq!(workspace.trial_hysteresis.as_ref(), original.hysteresis());
        if let HysteresisState::KoolParker(kp) = workspace.trial_hysteresis.as_ref().unwrap() {
            assert_eq!(kp.a_th_s().as_ptr(), trial_ptr);
            assert_eq!(kp.a_th_s.capacity(), trial_cap);
        }

        // Verify Lenhard snapshot/restore and mismatched workspace rejection.
        let (len, len_theta) = HysteresisState::new_lenhard_with_initial_theta(
            InitialBranch::Drying,
            &heads,
            &[0; 3],
            &mats,
        )
        .unwrap();
        let mut len_state = WaterState::new(0.0, heads, len_theta)
            .unwrap()
            .with_hysteresis(len)
            .unwrap();
        let len_original = len_state.clone();
        assert!(matches!(
            workspace.snapshot(&len_state),
            Err(WaterStepError::InvalidWorkspace { .. })
        ));

        let mut len_ws =
            WaterWorkspace::with_hysteresis(3, 0, HysteresisMode::LenhardEntrappedAir).unwrap();
        len_ws.snapshot(&len_state).unwrap();
        if let Some(HysteresisState::Lenhard(len)) = len_ws.trial_hysteresis.as_mut() {
            len.jjh[1] = 1;
            len.ipsw[1] = 2;
            len.kappa[1] = 1;
            len.rswaw[1] = 0.42;
        }
        len_ws.restore(&mut len_state).unwrap();
        assert_eq!(len_state, len_original);
        assert_eq!(len_ws.trial_hysteresis.as_ref(), len_original.hysteresis());
    }
}

#[cfg(test)]
mod dual_porosity_state_tests {
    use super::*;
    use crate::hydraulics::{
        HystereticVanGenuchtenParameters, InitialBranch, VanGenuchtenParameters,
    };

    #[test]
    fn water_state_new_dual_porosity_validates_lengths_finiteness_and_hysteresis_exclusion() {
        let state = WaterState::new_dual_porosity(
            0.0,
            vec![-100.0, -90.0, -80.0],
            vec![0.25, 0.26, 0.27],
            vec![0.12, 0.13, 0.14],
        )
        .unwrap();
        assert_eq!(
            state.immobile_water_contents(),
            Some(&[0.12, 0.13, 0.14][..])
        );

        assert_eq!(
            WaterState::new_dual_porosity(0.0, vec![-100.0; 3], vec![0.25; 3], vec![0.12; 2],),
            Err(WaterStepError::DimensionMismatch)
        );
        assert_eq!(
            WaterState::new_dual_porosity(
                0.0,
                vec![-100.0; 3],
                vec![0.25; 3],
                vec![0.12, f64::NAN, 0.14],
            ),
            Err(WaterStepError::NonFiniteInput {
                name: "theta_immobile"
            })
        );

        let drying = VanGenuchtenParameters::new(0.05, 0.45, 0.02, 1.8, 10.0).unwrap();
        let params = HystereticVanGenuchtenParameters::new(drying, 0.40, 0.04, 6.0).unwrap();
        let kp = HysteresisState::new_kool_parker(
            HysteresisMode::KoolParkerRetention,
            InitialBranch::Drying,
            &[-100.0; 3],
            &[0; 3],
            &[&params],
        )
        .unwrap();
        assert_eq!(
            state.with_hysteresis(kp),
            Err(WaterStepError::UnsupportedConfiguration {
                name: "hysteresis_with_dual_porosity",
                value: 1
            })
        );

        let single = WaterState::new(0.0, vec![-100.0; 3], vec![0.25; 3]).unwrap();
        assert_eq!(single.immobile_water_contents(), None);
    }

    #[test]
    fn workspace_snapshot_and_restore_preserve_immobile_atomically_without_reallocating() {
        let mut state = WaterState::new_dual_porosity(
            1.0,
            vec![-100.0, -90.0, -80.0],
            vec![0.25, 0.26, 0.27],
            vec![0.12, 0.13, 0.14],
        )
        .unwrap();
        let original = state.clone();
        let mut workspace = WaterWorkspace::new_dual_porosity(3, 0).unwrap();

        workspace.snapshot(&state).unwrap();
        let snap_ptr = workspace.snapshot_immobile.as_ptr();
        let snap_cap = workspace.snapshot_immobile.capacity();
        let trial_ptr = workspace.trial_immobile_water.as_ptr();
        let trial_cap = workspace.trial_immobile_water.capacity();
        let sink_ptr = workspace.trial_immobile_sink.as_ptr();
        let sink_cap = workspace.trial_immobile_sink.capacity();

        workspace.trial_heads[1] = -20.0;
        workspace.trial_water[1] = 0.35;
        workspace.trial_immobile_water[1] = 0.19;
        workspace.trial_immobile_sink[1] = 0.05;
        workspace.trial_immobile_w_transf = 0.05;
        if let Some(im) = state.theta_immobile.as_mut() {
            im[1] = 0.18;
        }

        workspace.restore(&mut state).unwrap();
        assert_eq!(state, original);
        assert_eq!(workspace.trial_immobile_water, vec![0.12, 0.13, 0.14]);
        assert_eq!(workspace.trial_immobile_sink, vec![0.0, 0.0, 0.0]);
        assert_eq!(workspace.trial_immobile_w_transf, 0.0);
        assert_eq!(workspace.snapshot_immobile.as_ptr(), snap_ptr);
        assert_eq!(workspace.snapshot_immobile.capacity(), snap_cap);
        assert_eq!(workspace.trial_immobile_water.as_ptr(), trial_ptr);
        assert_eq!(workspace.trial_immobile_water.capacity(), trial_cap);
        assert_eq!(workspace.trial_immobile_sink.as_ptr(), sink_ptr);
        assert_eq!(workspace.trial_immobile_sink.capacity(), sink_cap);

        let single_ws = WaterWorkspace::new(3).unwrap();
        assert_eq!(single_ws.snapshot_immobile.capacity(), 0);
        assert_eq!(single_ws.trial_immobile_water.capacity(), 0);
        assert_eq!(single_ws.trial_immobile_sink.capacity(), 0);

        let mut single_ws_mut = single_ws;
        assert!(matches!(
            single_ws_mut.snapshot(&state),
            Err(WaterStepError::InvalidWorkspace { .. })
        ));
        let mut single_state = WaterState::new(0.0, vec![-100.0; 3], vec![0.25; 3]).unwrap();
        assert!(matches!(
            workspace.snapshot(&single_state),
            Err(WaterStepError::InvalidWorkspace { .. })
        ));
        assert!(matches!(
            workspace.restore(&mut single_state),
            Err(WaterStepError::InvalidWorkspace { .. })
        ));
        assert_eq!(
            workspace.enable_hysteresis(HysteresisMode::KoolParkerRetention),
            Err(WaterStepError::UnsupportedConfiguration {
                name: "hysteresis_with_dual_porosity",
                value: 1
            })
        );
    }
}

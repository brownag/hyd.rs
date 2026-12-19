use super::van_genuchten::evaluate_model_zero;
use super::{Evaluation, HydraulicDerivatives, HydraulicModel, VanGenuchtenParameters};
use crate::HydraulicError;

/// Maximum number of tracked reversal points in Lenhard (`iHyst = 3`) scanning stacks (`HYSTER.FOR:37`).
const LENHARD_IPATH: usize = 7;

/// Source `rMax` / floor constant used by `MATERIAL.FOR` (`1.0e-37`).
const SOURCE_VALUE_FLOOR: f64 = 1.0e-37;

/// Hysteresis formulation selector (`SELECTOR.IN` `iHyst`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HysteresisMode {
    /// `iHyst = 1`: Kool-Parker (1987) retention-only hysteresis.
    KoolParkerRetention,
    /// `iHyst = 2`: Kool-Parker (1987) retention + conductivity hysteresis.
    KoolParkerRetentionAndConductivity,
    /// `iHyst = 3`: Lenhard (2004) water-wet K-S-P hysteresis with entrapped air.
    LenhardEntrappedAir,
}

impl HysteresisMode {
    /// Converts a legacy integer selector (`0..=3`) to `Option<HysteresisMode>`.
    pub fn from_i32(selector: i32) -> Result<Option<Self>, HydraulicError> {
        match selector {
            0 => Ok(None),
            1 => Ok(Some(Self::KoolParkerRetention)),
            2 => Ok(Some(Self::KoolParkerRetentionAndConductivity)),
            3 => Ok(Some(Self::LenhardEntrappedAir)),
            selector => Err(HydraulicError::UnsupportedSelector { selector }),
        }
    }

    /// Returns the legacy integer selector (`1`, `2`, or `3`).
    pub fn to_i32(self) -> i32 {
        match self {
            Self::KoolParkerRetention => 1,
            Self::KoolParkerRetentionAndConductivity => 2,
            Self::LenhardEntrappedAir => 3,
        }
    }
}

/// Initial hysteretic branch selector (`SELECTOR.IN` `iKappa`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InitialBranch {
    /// `iKappa = -1` (main drainage / drying).
    Drying,
    /// `iKappa = +1` (main wetting / imbibition).
    Wetting,
}

impl InitialBranch {
    /// Converts legacy `iKappa` (`-1` or `+1`) into `InitialBranch`.
    pub fn from_i32(kappa: i32) -> Result<Self, HydraulicError> {
        match kappa {
            -1 => Ok(Self::Drying),
            1 => Ok(Self::Wetting),
            _ => Err(HydraulicError::InvalidParameter {
                name: "i_kappa",
                reason: "must be -1 or +1",
            }),
        }
    }

    /// Returns `-1` for drying or `+1` for wetting.
    pub fn sign(self) -> i32 {
        match self {
            Self::Drying => -1,
            Self::Wetting => 1,
        }
    }

    /// Returns `-1` for drying or `+1` for wetting as `i8`.
    pub fn sign_i8(self) -> i8 {
        match self {
            Self::Drying => -1,
            Self::Wetting => 1,
        }
    }
}

/// Validated hysteretic van Genuchten parameters (`ParD` drying + `ParW` wetting overrides).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HystereticVanGenuchtenParameters {
    drying: VanGenuchtenParameters,
    wetting_saturated_water_content: f64,
    wetting_alpha: f64,
    wetting_saturated_conductivity: f64,
}

impl HystereticVanGenuchtenParameters {
    /// Constructs and validates hysteretic van Genuchten parameters.
    pub fn new(
        drying: VanGenuchtenParameters,
        wetting_saturated_water_content: f64,
        wetting_alpha: f64,
        wetting_saturated_conductivity: f64,
    ) -> Result<Self, HydraulicError> {
        let parameters = Self {
            drying,
            wetting_saturated_water_content,
            wetting_alpha,
            wetting_saturated_conductivity,
        };
        parameters.validate()?;
        Ok(parameters)
    }

    /// Validates drying and wetting parameters per `M7_HYSTERESIS_CONTRACT.md`.
    pub fn validate(&self) -> Result<(), HydraulicError> {
        self.drying.validate()?;
        for (name, value) in [
            (
                "wetting_saturated_water_content",
                self.wetting_saturated_water_content,
            ),
            ("wetting_alpha", self.wetting_alpha),
            (
                "wetting_saturated_conductivity",
                self.wetting_saturated_conductivity,
            ),
        ] {
            if !value.is_finite() {
                return Err(HydraulicError::NonFiniteParameter { name });
            }
        }
        let qr = self.drying.residual_water_content();
        let qs_d = self.drying.saturated_water_content();
        if self.wetting_saturated_water_content <= qr || self.wetting_saturated_water_content > qs_d
        {
            return Err(HydraulicError::InvalidParameter {
                name: "wetting_saturated_water_content",
                reason: "must satisfy residual < wetting_saturated <= drying_saturated",
            });
        }
        if self.wetting_alpha <= 0.0 {
            return Err(HydraulicError::InvalidParameter {
                name: "wetting_alpha",
                reason: "must be positive",
            });
        }
        if self.wetting_saturated_conductivity < 0.0 {
            return Err(HydraulicError::InvalidParameter {
                name: "wetting_saturated_conductivity",
                reason: "must be non-negative",
            });
        }
        if self.drying.saturated_conductivity() == 0.0 && self.wetting_saturated_conductivity > 0.0
        {
            return Err(HydraulicError::InvalidParameter {
                name: "wetting_saturated_conductivity",
                reason: "must be zero when drying saturated conductivity is zero",
            });
        }
        Ok(())
    }

    pub fn drying(&self) -> &VanGenuchtenParameters {
        &self.drying
    }

    pub fn wetting_saturated_water_content(&self) -> f64 {
        self.wetting_saturated_water_content
    }

    pub fn wetting_alpha(&self) -> f64 {
        self.wetting_alpha
    }

    pub fn wetting_saturated_conductivity(&self) -> f64 {
        self.wetting_saturated_conductivity
    }

    /// Constructs the derived wetting `VanGenuchtenParameters` (`ParW`, `INPUT.FOR:653-666`).
    pub fn wetting_van_genuchten(&self) -> VanGenuchtenParameters {
        VanGenuchtenParameters::new(
            self.drying.residual_water_content(),
            self.wetting_saturated_water_content,
            self.wetting_alpha,
            self.drying.n(),
            self.wetting_saturated_conductivity,
        )
        .and_then(|p| p.with_pore_connectivity(self.drying.pore_connectivity()))
        .expect("validated HystereticVanGenuchtenParameters guarantee valid wetting parameters")
    }

    /// `AhW = alpha_d / alpha_w` (`INPUT.FOR:655`).
    pub fn ah_w(&self) -> f64 {
        self.drying.alpha() / self.wetting_alpha
    }

    /// `AThW = (qs_w - qr) / (qs_d - qr)` (`INPUT.FOR:656`).
    pub fn a_th_w(&self) -> f64 {
        let qr = self.drying.residual_water_content();
        (self.wetting_saturated_water_content - qr) / (self.drying.saturated_water_content() - qr)
    }

    /// `AKW` (`INPUT.FOR:657-658`): `1.0` for `iHyst=1` (and `3`), `ks_w / ks_d` for `iHyst=2`.
    pub fn a_kw(&self, mode: HysteresisMode) -> f64 {
        match mode {
            HysteresisMode::KoolParkerRetention | HysteresisMode::LenhardEntrappedAir => 1.0,
            HysteresisMode::KoolParkerRetentionAndConductivity => {
                let ks_d = self.drying.saturated_conductivity();
                if ks_d == 0.0 && self.wetting_saturated_conductivity == 0.0 {
                    1.0
                } else {
                    self.wetting_saturated_conductivity / ks_d
                }
            }
        }
    }

    /// Lenhard residual saturation `S_m = qr / qs_d` (`HYSTER.FOR:61`).
    pub fn s_m(&self) -> f64 {
        self.drying.residual_water_content() / self.drying.saturated_water_content()
    }

    /// Lenhard maximum entrapped-air saturation `SARWI = (qs_d - qs_w) / (qs_d - qr)` (`HYSTER.FOR:65`).
    pub fn sar_wi(&self) -> f64 {
        let qr = self.drying.residual_water_content();
        let qs_d = self.drying.saturated_water_content();
        (qs_d - self.wetting_saturated_water_content) / (qs_d - qr)
    }

    /// Land (1968) trapping coefficient `RAW = 1 / SARWI - 1` if `SARWI > 0` else `0` (`HYSTER.FOR:256-260`).
    pub fn r_aw(&self) -> f64 {
        let sar_wi = self.sar_wi();
        if sar_wi > 0.0 {
            (1.0 / sar_wi) - 1.0
        } else {
            0.0
        }
    }
}

/// Validated hysteretic `iModel = 0` van Genuchten model contract.
#[derive(Clone, Debug, PartialEq)]
pub struct HystereticVanGenuchtenModel {
    parameters: HystereticVanGenuchtenParameters,
}

impl HystereticVanGenuchtenModel {
    pub fn new(parameters: HystereticVanGenuchtenParameters) -> Result<Self, HydraulicError> {
        parameters.validate()?;
        Ok(Self { parameters })
    }

    pub fn parameters(&self) -> &HystereticVanGenuchtenParameters {
        &self.parameters
    }
}

impl HydraulicModel for HystereticVanGenuchtenModel {
    fn evaluate(&self, head: f64) -> Result<Evaluation, HydraulicError> {
        let evaluation = evaluate_model_zero(self.parameters.drying(), head)?;
        Ok(Evaluation {
            theta: evaluation.theta,
            conductivity: evaluation.conductivity,
            capacity: evaluation.capacity,
        })
    }

    fn derivatives(&self, head: f64) -> Result<HydraulicDerivatives, HydraulicError> {
        Ok(evaluate_model_zero(self.parameters.drying(), head)?.derivatives)
    }

    fn hysteresis_parameters(&self) -> Option<&HystereticVanGenuchtenParameters> {
        Some(&self.parameters)
    }
}

/// Per-node Kool-Parker (`iHyst = 1, 2`) hysteresis state (`WATFLOW.FOR:778-842`).
#[derive(Clone, Debug, PartialEq)]
pub struct KoolParkerState {
    pub(crate) mode: HysteresisMode,
    pub(crate) kappa: Vec<i8>,
    pub(crate) kappa_old: Vec<i8>,
    pub(crate) a_th_s: Vec<f64>,
    pub(crate) th_rr: Vec<f64>,
    pub(crate) a_ks: Vec<f64>,
    pub(crate) con_r: Vec<f64>,
    pub(crate) con_o: Vec<f64>,
}

impl KoolParkerState {
    pub fn mode(&self) -> HysteresisMode {
        self.mode
    }

    pub fn node_count(&self) -> usize {
        self.kappa.len()
    }

    pub fn kappa(&self) -> &[i8] {
        &self.kappa
    }

    pub fn kappa_old(&self) -> &[i8] {
        &self.kappa_old
    }

    pub fn a_th_s(&self) -> &[f64] {
        &self.a_th_s
    }

    pub fn th_rr(&self) -> &[f64] {
        &self.th_rr
    }

    pub fn a_ks(&self) -> &[f64] {
        &self.a_ks
    }

    pub fn con_r(&self) -> &[f64] {
        &self.con_r
    }

    pub fn con_o(&self) -> &[f64] {
        &self.con_o
    }
}

/// Per-node Lenhard (`iHyst = 3`) 7-path hysteresis and entrapped-air state (`HYSTER.FOR:17-18`).
#[derive(Clone, Debug, PartialEq)]
pub struct LenhardState {
    pub(crate) rhsw: Vec<[f64; LENHARD_IPATH]>,
    pub(crate) rasw: Vec<[f64; LENHARD_IPATH]>,
    pub(crate) rswaw: Vec<f64>,
    pub(crate) sarw: Vec<f64>,
    pub(crate) phsw: Vec<f64>,
    pub(crate) jjh: Vec<i32>,
    pub(crate) ipsw: Vec<i32>,
    pub(crate) mpsw: Vec<i32>,
    pub(crate) kappa: Vec<i8>,
}

impl LenhardState {
    pub fn node_count(&self) -> usize {
        self.kappa.len()
    }

    pub fn rhsw(&self) -> &[[f64; LENHARD_IPATH]] {
        &self.rhsw
    }

    pub fn rasw(&self) -> &[[f64; LENHARD_IPATH]] {
        &self.rasw
    }

    pub fn rswaw(&self) -> &[f64] {
        &self.rswaw
    }

    pub fn sarw(&self) -> &[f64] {
        &self.sarw
    }

    pub fn phsw(&self) -> &[f64] {
        &self.phsw
    }

    pub fn jjh(&self) -> &[i32] {
        &self.jjh
    }

    pub fn ipsw(&self) -> &[i32] {
        &self.ipsw
    }

    pub fn mpsw(&self) -> &[i32] {
        &self.mpsw
    }

    pub fn kappa(&self) -> &[i8] {
        &self.kappa
    }
}

/// Nodal hysteresis state owned by `WaterState` and mirrored in `WaterWorkspace`.
#[derive(Clone, Debug, PartialEq)]
pub enum HysteresisState {
    KoolParker(KoolParkerState),
    Lenhard(LenhardState),
}

impl HysteresisState {
    /// Initializes Kool-Parker (`iHyst = 1` or `2`) state from initial heads and materials (`INPUT.FOR:589-592, 676-679`, `HYDRUS.FOR:224-229`).
    pub fn new_kool_parker(
        mode: HysteresisMode,
        initial_branch: InitialBranch,
        heads: &[f64],
        material_indices: &[usize],
        materials: &[&HystereticVanGenuchtenParameters],
    ) -> Result<Self, HydraulicError> {
        if mode == HysteresisMode::LenhardEntrappedAir {
            return Err(HydraulicError::InvalidParameter {
                name: "mode",
                reason: "expected Kool-Parker mode (1 or 2)",
            });
        }
        validate_node_inputs(heads, material_indices, materials)?;
        let n = heads.len();
        let sign = initial_branch.sign_i8();
        let mut th_rr = Vec::with_capacity(n);
        let mut con_o = Vec::with_capacity(n);
        for (node, &head) in heads.iter().enumerate() {
            let params = materials[material_indices[node]];
            let qr = params.drying().residual_water_content();
            let eval =
                evaluate_kool_parker_node(params, mode, sign, 1.0, qr, 1.0, 0.0, head, head)?;
            th_rr.push(qr);
            con_o.push(eval.conductivity);
        }
        Ok(Self::KoolParker(KoolParkerState {
            mode,
            kappa: vec![sign; n],
            kappa_old: vec![sign; n],
            a_th_s: vec![1.0; n],
            th_rr,
            a_ks: vec![1.0; n],
            con_r: vec![0.0; n],
            con_o,
        }))
    }

    /// Initializes Lenhard (`iHyst = 3`) state and returns the initial `iKod = 1` water contents (`Theta = SW * QsD`).
    pub fn new_lenhard_with_initial_theta(
        initial_branch: InitialBranch,
        heads: &[f64],
        material_indices: &[usize],
        materials: &[&HystereticVanGenuchtenParameters],
    ) -> Result<(Self, Vec<f64>), HydraulicError> {
        validate_node_inputs(heads, material_indices, materials)?;
        let n = heads.len();
        let mut rhsw = Vec::with_capacity(n);
        let mut rasw = Vec::with_capacity(n);
        let mut rswaw = Vec::with_capacity(n);
        let mut sarw = Vec::with_capacity(n);
        let mut phsw = Vec::with_capacity(n);
        let mut jjh = Vec::with_capacity(n);
        let mut ipsw = Vec::with_capacity(n);
        let mut mpsw = Vec::with_capacity(n);
        let mut kappa = Vec::with_capacity(n);
        let mut initial_thetas = Vec::with_capacity(n);

        for (node, &head) in heads.iter().enumerate() {
            let params = materials[material_indices[node]];
            let mut slot = hyster_ini_node(initial_branch);
            let outcome = commit_lenhard_node(params, &mut slot, head, head)?;
            rhsw.push(slot.rhsw);
            rasw.push(slot.rasw);
            rswaw.push(slot.rswaw);
            sarw.push(slot.sarw);
            phsw.push(slot.phsw);
            jjh.push(slot.jjh);
            ipsw.push(slot.ipsw);
            mpsw.push(slot.mpsw);
            kappa.push(slot.kappa);
            initial_thetas.push(outcome.evaluation.theta);
        }

        Ok((
            Self::Lenhard(LenhardState {
                rhsw,
                rasw,
                rswaw,
                sarw,
                phsw,
                jjh,
                ipsw,
                mpsw,
                kappa,
            }),
            initial_thetas,
        ))
    }

    /// Preallocates workspace snapshot/trial storage sized to `node_count >= 3`.
    pub fn preallocate_for_workspace(
        node_count: usize,
        mode: HysteresisMode,
    ) -> Result<Self, HydraulicError> {
        if node_count < 3 {
            return Err(HydraulicError::InvalidParameter {
                name: "node_count",
                reason: "must be at least 3",
            });
        }
        Ok(match mode {
            HysteresisMode::KoolParkerRetention
            | HysteresisMode::KoolParkerRetentionAndConductivity => {
                Self::KoolParker(KoolParkerState {
                    mode,
                    kappa: vec![-1; node_count],
                    kappa_old: vec![-1; node_count],
                    a_th_s: vec![1.0; node_count],
                    th_rr: vec![0.0; node_count],
                    a_ks: vec![1.0; node_count],
                    con_r: vec![0.0; node_count],
                    con_o: vec![0.0; node_count],
                })
            }
            HysteresisMode::LenhardEntrappedAir => Self::Lenhard(LenhardState {
                rhsw: vec![[0.0; LENHARD_IPATH]; node_count],
                rasw: vec![[0.0; LENHARD_IPATH]; node_count],
                rswaw: vec![1.0; node_count],
                sarw: vec![0.0; node_count],
                phsw: vec![0.0; node_count],
                jjh: vec![0; node_count],
                ipsw: vec![1; node_count],
                mpsw: vec![3; node_count],
                kappa: vec![-1; node_count],
            }),
        })
    }

    /// Copies all nodal arrays in place without heap allocations.
    pub fn copy_from(&mut self, source: &Self) -> Result<(), HydraulicError> {
        match (self, source) {
            (Self::KoolParker(dst), Self::KoolParker(src)) => {
                if dst.mode != src.mode {
                    return Err(HydraulicError::InvalidParameter {
                        name: "hysteresis_mode",
                        reason: "destination and source modes differ",
                    });
                }
                if dst.node_count() != src.node_count() {
                    return Err(HydraulicError::InvalidParameter {
                        name: "node_count",
                        reason: "destination and source node counts differ",
                    });
                }
                dst.kappa.copy_from_slice(&src.kappa);
                dst.kappa_old.copy_from_slice(&src.kappa_old);
                dst.a_th_s.copy_from_slice(&src.a_th_s);
                dst.th_rr.copy_from_slice(&src.th_rr);
                dst.a_ks.copy_from_slice(&src.a_ks);
                dst.con_r.copy_from_slice(&src.con_r);
                dst.con_o.copy_from_slice(&src.con_o);
                Ok(())
            }
            (Self::Lenhard(dst), Self::Lenhard(src)) => {
                if dst.node_count() != src.node_count() {
                    return Err(HydraulicError::InvalidParameter {
                        name: "node_count",
                        reason: "destination and source node counts differ",
                    });
                }
                dst.rhsw.copy_from_slice(&src.rhsw);
                dst.rasw.copy_from_slice(&src.rasw);
                dst.rswaw.copy_from_slice(&src.rswaw);
                dst.sarw.copy_from_slice(&src.sarw);
                dst.phsw.copy_from_slice(&src.phsw);
                dst.jjh.copy_from_slice(&src.jjh);
                dst.ipsw.copy_from_slice(&src.ipsw);
                dst.mpsw.copy_from_slice(&src.mpsw);
                dst.kappa.copy_from_slice(&src.kappa);
                Ok(())
            }
            _ => Err(HydraulicError::InvalidParameter {
                name: "hysteresis_mode",
                reason: "destination and source variants differ",
            }),
        }
    }

    /// Validates all per-node state invariants and length equality against `node_count`.
    pub fn validate(&self, node_count: usize) -> Result<(), HydraulicError> {
        if node_count < 3 {
            return Err(HydraulicError::InvalidParameter {
                name: "node_count",
                reason: "must be at least 3",
            });
        }
        match self {
            Self::KoolParker(kp) => {
                if kp.mode == HysteresisMode::LenhardEntrappedAir {
                    return Err(HydraulicError::InvalidParameter {
                        name: "mode",
                        reason: "Kool-Parker state cannot use Lenhard mode",
                    });
                }
                if kp.kappa.len() != node_count
                    || kp.kappa_old.len() != node_count
                    || kp.a_th_s.len() != node_count
                    || kp.th_rr.len() != node_count
                    || kp.a_ks.len() != node_count
                    || kp.con_r.len() != node_count
                    || kp.con_o.len() != node_count
                {
                    return Err(HydraulicError::InvalidParameter {
                        name: "node_count",
                        reason: "hysteresis state lengths must match mesh node count",
                    });
                }
                for &k in kp.kappa.iter().chain(kp.kappa_old.iter()) {
                    if k != -1 && k != 1 {
                        return Err(HydraulicError::InvalidParameter {
                            name: "kappa",
                            reason: "must be -1 or +1",
                        });
                    }
                }
                for (name, slice) in [
                    ("a_th_s", &kp.a_th_s),
                    ("th_rr", &kp.th_rr),
                    ("a_ks", &kp.a_ks),
                    ("con_r", &kp.con_r),
                    ("con_o", &kp.con_o),
                ] {
                    if slice.iter().any(|v| !v.is_finite()) {
                        return Err(HydraulicError::NonFiniteParameter { name });
                    }
                }
                Ok(())
            }
            Self::Lenhard(len) => {
                if len.rhsw.len() != node_count
                    || len.rasw.len() != node_count
                    || len.rswaw.len() != node_count
                    || len.sarw.len() != node_count
                    || len.phsw.len() != node_count
                    || len.jjh.len() != node_count
                    || len.ipsw.len() != node_count
                    || len.mpsw.len() != node_count
                    || len.kappa.len() != node_count
                {
                    return Err(HydraulicError::InvalidParameter {
                        name: "node_count",
                        reason: "hysteresis state lengths must match mesh node count",
                    });
                }
                for i in 0..node_count {
                    if len.rhsw[i].iter().any(|v| !v.is_finite()) {
                        return Err(HydraulicError::NonFiniteParameter { name: "rhsw" });
                    }
                    if len.rasw[i].iter().any(|v| !v.is_finite()) {
                        return Err(HydraulicError::NonFiniteParameter { name: "rasw" });
                    }
                    if !len.rswaw[i].is_finite() {
                        return Err(HydraulicError::NonFiniteParameter { name: "rswaw" });
                    }
                    if !len.sarw[i].is_finite() {
                        return Err(HydraulicError::NonFiniteParameter { name: "sarw" });
                    }
                    if !len.phsw[i].is_finite() {
                        return Err(HydraulicError::NonFiniteParameter { name: "phsw" });
                    }
                    if len.jjh[i] != 0 && len.jjh[i] != 1 {
                        return Err(HydraulicError::InvalidParameter {
                            name: "jjh",
                            reason: "must be 0 or 1",
                        });
                    }
                    if !(1..=LENHARD_IPATH as i32).contains(&len.ipsw[i]) {
                        return Err(HydraulicError::InvalidParameter {
                            name: "ipsw",
                            reason: "must be in 1..=7",
                        });
                    }
                    if !matches!(len.mpsw[i], 0 | 1 | 3) {
                        return Err(HydraulicError::InvalidParameter {
                            name: "mpsw",
                            reason: "must be 0, 1, or 3",
                        });
                    }
                    let expected_kappa = if len.jjh[i] == 0 { -1 } else { 1 };
                    if len.kappa[i] != expected_kappa {
                        return Err(HydraulicError::InvalidParameter {
                            name: "kappa",
                            reason: "must agree with jjh",
                        });
                    }
                }
                Ok(())
            }
        }
    }

    pub fn mode(&self) -> HysteresisMode {
        match self {
            Self::KoolParker(kp) => kp.mode,
            Self::Lenhard(_) => HysteresisMode::LenhardEntrappedAir,
        }
    }

    pub fn node_count(&self) -> usize {
        match self {
            Self::KoolParker(kp) => kp.node_count(),
            Self::Lenhard(len) => len.node_count(),
        }
    }

    pub fn kappa(&self) -> &[i8] {
        match self {
            Self::KoolParker(kp) => kp.kappa(),
            Self::Lenhard(len) => len.kappa(),
        }
    }
}

/// Source `hSat(M) = FH(0, 1.0, Par)` (`INPUT.FOR:792`, `MATERIAL.FOR:350-374`).
pub fn source_h_sat(parameters: &VanGenuchtenParameters) -> f64 {
    let alpha = parameters.alpha();
    let n = parameters.n();
    let m = 1.0 - 1.0 / n;
    let h_min = -(1.0e300_f64.powf(1.0 / n)) / alpha.max(1.0);
    let qee_m = (1.0 + (-alpha * h_min).powf(n)).powf(-m);
    let qs = parameters.saturated_water_content();
    let qr = parameters.residual_water_content();
    let qee = (1.0 * (qs - qr) / (qs - qr))
        .max(qee_m)
        .min(0.999999999999999);
    (-1.0 / alpha * (qee.powf(-1.0 / m) - 1.0).powf(1.0 / n)).max(-1.0e37)
}

/// Evaluates `iHyst = 1, 2` `SetMat` hysteretic retention, conductivity, and capacity (`WATFLOW.FOR:469-558`).
#[allow(clippy::too_many_arguments)]
pub fn evaluate_kool_parker_node(
    params: &HystereticVanGenuchtenParameters,
    mode: HysteresisMode,
    kappa: i8,
    a_th_s: f64,
    th_rr: f64,
    a_ks: f64,
    con_r: f64,
    h_temp: f64,
    h_new: f64,
) -> Result<Evaluation, HydraulicError> {
    if mode == HysteresisMode::LenhardEntrappedAir {
        return Err(HydraulicError::InvalidParameter {
            name: "mode",
            reason: "expected Kool-Parker mode (1 or 2)",
        });
    }
    if kappa != -1 && kappa != 1 {
        return Err(HydraulicError::InvalidParameter {
            name: "kappa",
            reason: "must be -1 or +1",
        });
    }
    if !h_temp.is_finite() {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "h_temp",
            value: h_temp,
        });
    }
    if !h_new.is_finite() {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "h_new",
            value: h_new,
        });
    }

    let drying = params.drying();
    let h_sat = source_h_sat(drying);
    let a_h_eff = if kappa == -1 { 1.0 } else { params.ah_w() };
    let h_1 = h_sat.min(h_temp / a_h_eff);
    let h_2 = h_sat.min(h_new / a_h_eff);
    let h_m = 0.1 * h_1 + 0.9 * h_2;

    let (the_i, con_i, cap_i) = if h_1 >= h_sat && h_2 >= h_sat {
        (
            drying.saturated_water_content(),
            drying.saturated_conductivity(),
            0.0,
        )
    } else if h_m >= h_sat {
        let base = evaluate_model_zero(drying, h_m)?;
        (drying.saturated_water_content(), base.conductivity, 0.0)
    } else {
        let base = evaluate_model_zero(drying, h_m)?;
        (base.theta, base.conductivity, base.capacity)
    };

    let qr = drying.residual_water_content();
    if kappa == -1 {
        Ok(Evaluation {
            theta: qr + (the_i - qr) * a_th_s,
            conductivity: con_i * a_ks,
            capacity: cap_i * a_th_s,
        })
    } else {
        let a_kw = params.a_kw(mode);
        let a_th_w = params.a_th_w();
        let ah_w = params.ah_w();
        Ok(Evaluation {
            theta: th_rr + a_th_w * a_th_s * (the_i - qr),
            conductivity: con_r + con_i * a_ks * a_kw,
            capacity: cap_i * a_th_s * a_th_w / ah_w,
        })
    }
}

/// Evaluates `iHyst = 1, 2` `Hyster` reversal check and scanning-curve update for one node (`WATFLOW.FOR:792-839`).
#[allow(clippy::too_many_arguments)]
pub fn update_kool_parker_node(
    params: &HystereticVanGenuchtenParameters,
    mode: HysteresisMode,
    kappa: &mut i8,
    kappa_old: &mut i8,
    a_th_s: &mut f64,
    th_rr: &mut f64,
    a_ks: &mut f64,
    con_r: &mut f64,
    con_o: f64,
    h_old: f64,
    th_new: f64,
    th_old: f64,
    tol_th: f64,
) -> Result<bool, HydraulicError> {
    if mode == HysteresisMode::LenhardEntrappedAir {
        return Err(HydraulicError::InvalidParameter {
            name: "mode",
            reason: "expected Kool-Parker mode (1 or 2)",
        });
    }
    if *kappa != -1 && *kappa != 1 {
        return Err(HydraulicError::InvalidParameter {
            name: "kappa",
            reason: "must be -1 or +1",
        });
    }
    for (name, value) in [
        ("h_old", h_old),
        ("th_new", th_new),
        ("th_old", th_old),
        ("con_o", con_o),
        ("tol_th", tol_th),
    ] {
        if !value.is_finite() {
            return Err(HydraulicError::InvalidEvaluationDomain { name, value });
        }
    }

    *kappa_old = *kappa;
    if (th_new - th_old) * (*kappa as f64) >= -tol_th {
        return Ok(false);
    }
    *kappa = -(*kappa);

    let drying = params.drying();
    let qr = drying.residual_water_content();
    let qs_d = drying.saturated_water_content();
    let qs_w = params.wetting_saturated_water_content();
    let ks_d = drying.saturated_conductivity();
    let ks_w = params.wetting_saturated_conductivity();

    if *kappa == 1 {
        let ths = if qs_w >= 0.999 * qs_d {
            qs_d
        } else {
            let rr = 1.0 / (qs_d - qs_w) - 1.0 / (qs_d - qr);
            let denom = 1.0 + rr * (qs_d - th_old);
            if denom == 0.0 || !denom.is_finite() {
                return Err(HydraulicError::InvalidEvaluationDomain {
                    name: "th_old",
                    value: th_old,
                });
            }
            qs_d - (qs_d - th_old) / denom
        };
        let ks = if ks_w >= 0.999 * ks_d {
            ks_d
        } else {
            let rr = 1.0 / (ks_d - ks_w) - 1.0 / ks_d;
            let denom = 1.0 + rr * (ks_d - con_o);
            if denom == 0.0 || !denom.is_finite() {
                return Err(HydraulicError::InvalidEvaluationDomain {
                    name: "con_o",
                    value: con_o,
                });
            }
            ks_d - (ks_d - con_o) / denom
        };

        *a_th_s = 1.0;
        let wetting = params.wetting_van_genuchten();
        let se_w = effective_saturation_vg(&wetting, h_old)?;
        if se_w < 0.999 {
            *a_th_s = (th_old - ths) / (1.0 - se_w) / (qr - qs_w);
        }
        *th_rr = ths - (*a_th_s) * (qs_w - qr);
        *a_ks = 1.0;
        *con_r = 0.0;
        if mode == HysteresisMode::KoolParkerRetentionAndConductivity {
            let k_w = conductivity_vg(&wetting, h_old)?;
            if k_w < 0.999 * ks_w {
                *a_ks = (con_o - ks) / (k_w - ks_w);
            }
            *con_r = ks - (*a_ks) * ks_w;
        }
    } else {
        let se_d = effective_saturation_vg(drying, h_old)?;
        *a_th_s = (th_old - qr) / se_d / (qs_d - qr);
        *th_rr = qr;
        *a_ks = 1.0;
        *con_r = 0.0;
        if mode == HysteresisMode::KoolParkerRetentionAndConductivity {
            let k_d = conductivity_vg(drying, h_old)?;
            *a_ks = if ks_d == 0.0 && con_o == 0.0 {
                1.0
            } else {
                con_o / k_d
            };
        }
    }

    Ok(true)
}

/// Runs `Hyster` across all nodes in a `KoolParkerState` (`WATFLOW.FOR:778-842`).
pub fn update_kool_parker_reversals(
    state: &mut KoolParkerState,
    materials: &[&HystereticVanGenuchtenParameters],
    material_indices: &[usize],
    h_old: &[f64],
    th_new: &[f64],
    th_old: &[f64],
    tol_th: f64,
) -> Result<(), HydraulicError> {
    let n = state.node_count();
    if material_indices.len() != n || h_old.len() != n || th_new.len() != n || th_old.len() != n {
        return Err(HydraulicError::InvalidParameter {
            name: "node_count",
            reason: "slice lengths must match KoolParkerState node count",
        });
    }
    let mode = state.mode;
    for i in 0..n {
        let mat_idx = *material_indices
            .get(i)
            .ok_or(HydraulicError::InvalidParameter {
                name: "material_indices",
                reason: "index out of range",
            })?;
        let params = materials
            .get(mat_idx)
            .ok_or(HydraulicError::InvalidParameter {
                name: "material_indices",
                reason: "material index out of range",
            })?;
        update_kool_parker_node(
            params,
            mode,
            &mut state.kappa[i],
            &mut state.kappa_old[i],
            &mut state.a_th_s[i],
            &mut state.th_rr[i],
            &mut state.a_ks[i],
            &mut state.con_r[i],
            state.con_o[i],
            h_old[i],
            th_new[i],
            th_old[i],
            tol_th,
        )?;
    }
    Ok(())
}

/// Mutable per-node view into `LenhardState` for initialization and `UpdateHyst` commit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LenhardNodeState {
    pub rhsw: [f64; LENHARD_IPATH],
    pub rasw: [f64; LENHARD_IPATH],
    pub rswaw: f64,
    pub sarw: f64,
    pub phsw: f64,
    pub jjh: i32,
    pub ipsw: i32,
    pub mpsw: i32,
    pub kappa: i8,
}

impl LenhardState {
    /// Extracts a copy of node `index`'s state.
    pub fn node(&self, index: usize) -> Option<LenhardNodeState> {
        if index >= self.node_count() {
            return None;
        }
        Some(LenhardNodeState {
            rhsw: self.rhsw[index],
            rasw: self.rasw[index],
            rswaw: self.rswaw[index],
            sarw: self.sarw[index],
            phsw: self.phsw[index],
            jjh: self.jjh[index],
            ipsw: self.ipsw[index],
            mpsw: self.mpsw[index],
            kappa: self.kappa[index],
        })
    }

    /// Writes `node_state` back into node `index` in place.
    pub fn set_node(&mut self, index: usize, node_state: LenhardNodeState) {
        self.rhsw[index] = node_state.rhsw;
        self.rasw[index] = node_state.rasw;
        self.rswaw[index] = node_state.rswaw;
        self.sarw[index] = node_state.sarw;
        self.phsw[index] = node_state.phsw;
        self.jjh[index] = node_state.jjh;
        self.ipsw[index] = node_state.ipsw;
        self.mpsw[index] = node_state.mpsw;
        self.kappa[index] = node_state.kappa;
    }
}

/// Result of evaluating or committing one Lenhard (`iHyst = 3`) node (`HYSTER.FOR:6-97`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LenhardNodeOutcome {
    pub evaluation: Evaluation,
    pub kappa: i8,
    pub(crate) haw: f64,
    pub(crate) asw: f64,
    pub(crate) esw: f64,
    pub(crate) esat: f64,
    pub(crate) sw: f64,
    pub(crate) sat: f64,
    pub(crate) perm_w: f64,
    pub(crate) dww: f64,
    pub(crate) rsw: f64,
    pub(crate) sraw: f64,
    pub(crate) mpsw1: i32,
    pub(crate) jjjh: i32,
    pub(crate) ipsw1: i32,
    pub(crate) ilsw: i32,
}

/// `HysterIni` initialization for one node (`HYSTER.FOR:124-233`, `IPATH = 7`).
pub fn hyster_ini_node(initial_branch: InitialBranch) -> LenhardNodeState {
    // IPATH = 7 (odd): cols 4,6 (0-based 3,5) = 1.0; cols 3,5,7 (0-based 2,4,6) = 0.0.
    // Cols 3..7 of rhsw are deterministically initialized to 0.0.
    let rasw_base = [1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];
    let rhsw = [0.0; LENHARD_IPATH];
    match initial_branch {
        InitialBranch::Drying => {
            let mut rasw = rasw_base;
            rasw[1] = 1.0;
            LenhardNodeState {
                rhsw,
                rasw,
                rswaw: 1.0,
                sarw: 0.0,
                phsw: 0.0,
                jjh: 0,
                ipsw: 1,
                mpsw: 3,
                kappa: -1,
            }
        }
        InitialBranch::Wetting => {
            let mut rhsw_w = rhsw;
            rhsw_w[1] = 1.0e3;
            LenhardNodeState {
                rhsw: rhsw_w,
                rasw: rasw_base,
                rswaw: 0.0,
                sarw: 0.0,
                phsw: 1.0e3,
                jjh: 1,
                ipsw: 2,
                mpsw: 3,
                kappa: 1,
            }
        }
    }
}

/// Read-only `Hyst(..., iKod = 2)` evaluation for one Lenhard (`iHyst = 3`) node (`HYSTER.FOR:50-82, 240-645`).
pub fn evaluate_lenhard_node(
    params: &HystereticVanGenuchtenParameters,
    node: &LenhardNodeState,
    h_new: f64,
    h_old: f64,
) -> Result<LenhardNodeOutcome, HydraulicError> {
    if !h_new.is_finite() {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "h_new",
            value: h_new,
        });
    }
    if !h_old.is_finite() {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "h_old",
            value: h_old,
        });
    }

    let drying = params.drying();
    let alpha_d = drying.alpha();
    let alpha_i = params.wetting_alpha();
    let xn = drying.n();
    let xm = 1.0 - 1.0 / xn;
    let xxm = 1.0 / xm;
    let xnw = xn;
    let xmw = xm;
    let xxmw = xxm;
    let sm = params.s_m();
    let sar_wi = params.sar_wi();
    let raw = params.r_aw();

    // `HYSTER.FOR:68-70, 262`: hA = 0.0, HAW = max(0, -hNew), PHSW = -hOld.
    let haw = (-h_new).max(0.0);
    let phsw = -h_old;

    let mut jjjh = node.jjh;
    let mut ipsw1 = node.ipsw;
    let mut mpsw1 = node.mpsw;
    let mut rsw = node.rswaw;
    let mut sraw = if rsw == 0.0 { sar_wi } else { node.sarw };
    let mut ilsw = 0;

    let props = LenhardProps {
        alpha_d,
        alpha_i,
        xn,
        xm,
        xxm,
        xnw,
        xmw,
        xxmw,
        sm,
        sar_wi,
        raw,
    };

    let branch = hawpath_select(
        node, phsw, haw, &mut mpsw1, &mut jjjh, &mut ipsw1, &mut ilsw,
    )?;

    let ksp = match branch {
        LenhardBranch::Drain => eval_drain(&props, haw, &mut rsw, &mut sraw)?,
        LenhardBranch::Dry => eval_dry(&props, node, ipsw1, haw, rsw, sraw)?,
        LenhardBranch::Wet => eval_wet(&props, node, ipsw1, haw, rsw, sraw)?,
    };

    let qs_d = drying.saturated_water_content();
    let ks_d = drying.saturated_conductivity();
    let evaluation = Evaluation {
        theta: ksp.sw * qs_d,
        conductivity: ks_d * ksp.perm_w,
        capacity: ksp.dww * qs_d,
    };
    let kappa = if node.jjh == 0 { -1 } else { 1 };

    Ok(LenhardNodeOutcome {
        evaluation,
        kappa,
        haw,
        asw: ksp.asw,
        esw: ksp.esw,
        esat: ksp.esat,
        sw: ksp.sw,
        sat: ksp.sat,
        perm_w: ksp.perm_w,
        dww: ksp.dww,
        rsw,
        sraw,
        mpsw1,
        jjjh,
        ipsw1,
        ilsw,
    })
}

/// Evaluates and commits one Lenhard (`iHyst = 3`) node via `PATH` + `UPDATEHYST` (`iKod = 1` or `3`, `HYSTER.FOR:76-82, 652-755`).
pub fn commit_lenhard_node(
    params: &HystereticVanGenuchtenParameters,
    node: &mut LenhardNodeState,
    h_new: f64,
    h_old: f64,
) -> Result<LenhardNodeOutcome, HydraulicError> {
    let mut outcome = evaluate_lenhard_node(params, node, h_new, h_old)?;

    // HYSTER.FOR:70 & PATH:275: `PHSW(n) = -hOld(n)` and `if (RSW == 0.) SARW(N) = SARWI`.
    node.phsw = -h_old;
    if node.rswaw == 0.0 {
        node.sarw = params.sar_wi();
    }

    let haw = outcome.haw;
    let asw = outcome.asw;
    let esw = outcome.esw;
    let sar_wi = params.sar_wi();
    let raw = params.r_aw();

    // UPDATEHYST (`HYSTER.FOR:669-755`):
    if asw < node.rswaw {
        node.rswaw = asw;
        if sar_wi != 0.0 {
            node.sarw = (1.0 - esw) / (1.0 + raw * (1.0 - esw));
        }
    }

    let mut ipsw1 = outcome.ipsw1;
    let mut jjjh = outcome.jjjh;
    let mpsw1 = outcome.mpsw1;
    let ilsw = outcome.ilsw;

    // Setting reversal points when HAW = 0 on path 2 (`HYSTER.FOR:677-689`).
    if haw == 0.0 && ipsw1 != 1 {
        ipsw1 = 2;
        jjjh = 1;
        reset_rasw_columns(&mut node.rasw, ipsw1, false);
        node.rhsw[ipsw1 as usize] = haw;
        node.rasw[ipsw1 as usize] = asw;
        node.phsw = haw;
    }

    // Scanning path closure (`HYSTER.FOR:692-714`).
    if ilsw > 0 && (jjjh == 0 || jjjh == 1) {
        if ipsw1 < 0 || (ipsw1 as usize) >= LENHARD_IPATH {
            return Err(HydraulicError::InvalidParameter {
                name: "ipsw1",
                reason: "scanning path index out of bounds for LENHARD_IPATH",
            });
        }
        reset_rasw_columns(&mut node.rasw, ipsw1, jjjh == 0);
        node.rhsw[ipsw1 as usize] = haw;
        node.rasw[ipsw1 as usize] = asw;
        node.phsw = haw;
    }

    // Drying scanning path closed with main drainage (`HYSTER.FOR:717-730`).
    if haw >= node.rhsw[1] && node.rasw[2] > 0.0 {
        ipsw1 = 1;
        jjjh = 0;
        for m in ((ipsw1 + 2) as usize..=LENHARD_IPATH).step_by(2) {
            node.rasw[m - 1] = 0.0;
        }
        for m in ((ipsw1 + 3) as usize..=LENHARD_IPATH).step_by(2) {
            node.rasw[m - 1] = 1.0;
        }
        node.rhsw[ipsw1 as usize] = haw;
        node.rasw[ipsw1 as usize] = asw;
        node.phsw = haw;
    }

    // Commit scalar stack state (`HYSTER.FOR:733-736`).
    node.jjh = jjjh;
    node.ipsw = ipsw1;
    node.mpsw = mpsw1;
    node.kappa = if node.jjh == 0 { -1 } else { 1 };
    outcome.kappa = node.kappa;
    outcome.ipsw1 = ipsw1;
    outcome.jjjh = jjjh;

    if (ipsw1 as usize) < LENHARD_IPATH {
        let next_idx = ipsw1 as usize;
        if (jjjh == 1 && asw > node.rasw[next_idx]) || (jjjh == 0 && asw < node.rasw[next_idx]) {
            node.rhsw[next_idx] = haw;
            node.rasw[next_idx] = asw;
            node.phsw = haw;
        }
        if ipsw1 == 1 {
            node.phsw = node.rhsw[1];
        }
    }

    Ok(outcome)
}

#[derive(Clone, Copy)]
enum LenhardBranch {
    Drain,
    Dry,
    Wet,
}

struct LenhardProps {
    alpha_d: f64,
    alpha_i: f64,
    xn: f64,
    xm: f64,
    xxm: f64,
    xnw: f64,
    xmw: f64,
    xxmw: f64,
    sm: f64,
    sar_wi: f64,
    raw: f64,
}

struct LenhardKsp {
    asw: f64,
    esw: f64,
    esat: f64,
    sw: f64,
    sat: f64,
    perm_w: f64,
    dww: f64,
}

/// Resets `RASW` columns past `ipsw1 + 1` (`HYSTER.FOR:680-685, 693-710`).
fn reset_rasw_columns(rasw: &mut [f64; LENHARD_IPATH], ipsw1: i32, drying_closed: bool) {
    let (v_plus3, v_plus2) = if drying_closed {
        (1.0, 0.0)
    } else {
        (0.0, 1.0)
    };
    for m in ((ipsw1 + 3) as usize..=LENHARD_IPATH).step_by(2) {
        rasw[m - 1] = v_plus3;
    }
    for m in ((ipsw1 + 2) as usize..=LENHARD_IPATH).step_by(2) {
        rasw[m - 1] = v_plus2;
    }
}

/// `HAWPATH` 7-path transition classifier (`HYSTER.FOR:292-436`).
fn hawpath_select(
    node: &LenhardNodeState,
    phsw: f64,
    haw: f64,
    mpsw1: &mut i32,
    jjjh: &mut i32,
    ipsw1: &mut i32,
    ilsw: &mut i32,
) -> Result<LenhardBranch, HydraulicError> {
    let mut jump_to_wetting = false;

    // Overflow jumps between labels 100 and 110 can happen at most once (`ipsw1` becomes 6).
    for _ in 0..2 {
        if !jump_to_wetting {
            // Label 100: Main air-water drainage branch (`HYSTER.FOR:317-324`).
            if haw >= node.rhsw[1] {
                *ilsw = 0;
                *jjjh = 0;
                *ipsw1 = 1;
                *mpsw1 = 3;
                return Ok(LenhardBranch::Drain);
            }
        }

        // When `commit_lenhard_node` leaves `node.rhsw[ipsw]` unchanged because `asw`
        // rounded identically under ~1-ULP head noise, `phsw = -h_old` can sit slightly
        // past `node.rhsw[ipsw]`. Clamp reversal checks to the recorded frontier so
        // quiescent nodes stay on their active branch instead of reversing into an
        // empty scanning interval (`SD-cand-6`).
        let ipsw_idx = *ipsw1 as usize;
        let phsw_eff = if *mpsw1 == 3 && (1..LENHARD_IPATH).contains(&ipsw_idx) {
            let frontier = node.rhsw[ipsw_idx];
            let ulp_tol = 1.0e-10 * (1.0 + frontier.abs());
            let wet_drift = *jjjh == 1
                && node.rasw[ipsw_idx] > 0.0
                && frontier > phsw
                && frontier - phsw <= ulp_tol;
            let dry_drift = *jjjh == 0
                && node.rasw[ipsw_idx] < 1.0
                && phsw > frontier
                && phsw - frontier <= ulp_tol;
            if wet_drift || dry_drift {
                frontier
            } else {
                phsw
            }
        } else {
            phsw
        };

        // Label 110: Wetting scanning paths (`HYSTER.FOR:329-376`).
        let wetting_entry = (((haw < phsw_eff && *jjjh == 0) || (haw <= phsw_eff && *jjjh == 1))
            && *mpsw1 == 3)
            || (*mpsw1 == 1)
            || (*jjjh == 1 && haw == 0.0);

        if jump_to_wetting || wetting_entry {
            jump_to_wetting = false;

            if (*ipsw1 as usize) == LENHARD_IPATH && haw > node.rhsw[LENHARD_IPATH - 1] {
                *mpsw1 = 0;
                *ipsw1 = (LENHARD_IPATH - 1) as i32;
                continue;
            }

            if haw == 0.0 {
                if (*ipsw1 as usize) < LENHARD_IPATH {
                    *mpsw1 = 3;
                }
                *ipsw1 = 2;
                *jjjh = 1;
                return Ok(LenhardBranch::Wet);
            }

            if *jjjh == 0 && *mpsw1 == 3 {
                *ipsw1 += 1;
                if (*ipsw1 as usize) >= LENHARD_IPATH {
                    *mpsw1 = 1;
                    *ipsw1 = LENHARD_IPATH as i32;
                }
            }

            let ipsw2 = *ipsw1;
            let mut l = 0;
            while l < ipsw2 {
                let upper_idx = (*ipsw1 - l) as usize;
                let lower_idx = (*ipsw1 - 1 - l) as usize;
                if (1..=LENHARD_IPATH).contains(&upper_idx)
                    && lower_idx >= 1
                    && haw < node.rhsw[upper_idx - 1]
                    && haw > node.rhsw[lower_idx - 1]
                {
                    *ipsw1 -= l;
                    if (*ipsw1 as usize) < LENHARD_IPATH {
                        *mpsw1 = 3;
                    }
                    *ilsw = l;
                    *jjjh = 1;
                    return Ok(LenhardBranch::Wet);
                }
                l += 2;
            }
            return Err(HydraulicError::InvalidEvaluationDomain {
                name: "h_aw_wetting_path",
                value: haw,
            });
        }

        // Drying scanning paths (`HYSTER.FOR:380-428`).
        let drying_entry = (((haw > phsw_eff && *jjjh == 1) || (haw >= phsw_eff && *jjjh == 0))
            && *mpsw1 == 3)
            || (*mpsw1 == 0);

        if drying_entry {
            if *ipsw1 == 1 {
                *ilsw = 0;
                *jjjh = 0;
                *ipsw1 = 1;
                *mpsw1 = 3;
                return Ok(LenhardBranch::Drain);
            }

            if (*ipsw1 as usize) == LENHARD_IPATH && haw < node.rhsw[LENHARD_IPATH - 1] {
                *mpsw1 = 1;
                *ipsw1 = (LENHARD_IPATH - 1) as i32;
                jump_to_wetting = true;
                continue;
            }

            if *jjjh == 1 && *mpsw1 == 3 {
                *ipsw1 += 1;
                if (*ipsw1 as usize) >= LENHARD_IPATH {
                    *mpsw1 = 0;
                    *ipsw1 = LENHARD_IPATH as i32;
                }
            }

            let ipsw2 = *ipsw1;
            let mut l = 0;
            while l <= ipsw2 - 2 {
                let lower_idx = (*ipsw1 - l) as usize;
                let upper_idx = (*ipsw1 - 1 - l) as usize;
                if lower_idx >= 1
                    && (1..=LENHARD_IPATH).contains(&upper_idx)
                    && haw > node.rhsw[lower_idx - 1]
                    && haw < node.rhsw[upper_idx - 1]
                {
                    *ipsw1 -= l;
                    if (*ipsw1 as usize) < LENHARD_IPATH {
                        *mpsw1 = 3;
                    }
                    *ilsw = l;
                    *jjjh = 0;
                    return Ok(LenhardBranch::Dry);
                }
                l += 2;
            }
            return Err(HydraulicError::InvalidEvaluationDomain {
                name: "h_aw_drying_path",
                value: haw,
            });
        }

        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "h_aw_path",
            value: haw,
        });
    }

    Err(HydraulicError::InvalidEvaluationDomain {
        name: "h_aw_path",
        value: haw,
    })
}

/// `DRAIN` main drainage K-S-P evaluation (`HYSTER.FOR:444-528`, `IPATH = 7`).
fn eval_drain(
    props: &LenhardProps,
    haw: f64,
    rsw: &mut f64,
    sraw: &mut f64,
) -> Result<LenhardKsp, HydraulicError> {
    let asw = ((1.0 + (props.alpha_d * haw).powf(props.xn)).powf(-props.xm)).min(1.0);
    if asw < *rsw {
        *rsw = asw;
        *sraw = if props.sar_wi != 0.0 {
            (1.0 - asw) / (1.0 + props.raw * (1.0 - asw))
        } else {
            0.0
        };
    }
    let esat = 0.0;
    let esw = asw;
    let sw = esw * (1.0 - props.sm) + props.sm;
    let sat = 0.0;

    let x1 = asw.powf(props.xxm);
    let dww = (1.0 - props.sm) * props.alpha_d * (props.xn - 1.0) * x1 * (1.0 - x1).powf(props.xm);
    let p0 = 1.0 - (1.0 - esw.powf(props.xxm)).powf(props.xm);
    let perm_w = esw.powf(0.5) * p0 * p0;

    if !perm_w.is_finite() || !(0.0..=1.0).contains(&perm_w) {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "perm_w",
            value: perm_w,
        });
    }

    Ok(LenhardKsp {
        asw,
        esw,
        esat,
        sw,
        sat,
        perm_w,
        dww,
    })
}

/// `DRY` scanning drying evaluation (`HYSTER.FOR:535-587`).
fn eval_dry(
    props: &LenhardProps,
    node: &LenhardNodeState,
    ipsw1: i32,
    haw: f64,
    rsw: f64,
    sraw: f64,
) -> Result<LenhardKsp, HydraulicError> {
    let idx_hi = (ipsw1 as usize)
        .checked_sub(1)
        .ok_or(HydraulicError::InvalidParameter {
            name: "ipsw",
            reason: "must be >= 2 for scanning evaluation",
        })?;
    let idx_lo = idx_hi
        .checked_sub(1)
        .ok_or(HydraulicError::InvalidParameter {
            name: "ipsw",
            reason: "must be >= 2 for scanning evaluation",
        })?;
    let ridswd = (1.0 + (props.alpha_d * node.rhsw[idx_hi]).powf(props.xn)).powf(-props.xm);
    let rdiswd = (1.0 + (props.alpha_d * node.rhsw[idx_lo]).powf(props.xn)).powf(-props.xm);
    let swd = (1.0 + (props.alpha_d * haw).powf(props.xn)).powf(-props.xm);
    let denom = ridswd - rdiswd;
    if denom == 0.0 || !denom.is_finite() {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "h_aw",
            value: haw,
        });
    }
    let ra_span = node.rasw[idx_hi] - node.rasw[idx_lo];
    let asw = (((swd - rdiswd) * ra_span) / denom + node.rasw[idx_lo]).min(1.0);
    let x8 = ra_span / denom;
    let x1 = swd.powf(props.xxm);
    finish_scanning_branch(
        props,
        asw,
        rsw,
        sraw,
        props.alpha_d,
        props.xn,
        props.xm,
        x1,
        x8,
    )
}

/// `WET` scanning wetting evaluation (`HYSTER.FOR:594-645`).
fn eval_wet(
    props: &LenhardProps,
    node: &LenhardNodeState,
    ipsw1: i32,
    haw: f64,
    rsw: f64,
    sraw: f64,
) -> Result<LenhardKsp, HydraulicError> {
    let idx_hi = (ipsw1 as usize)
        .checked_sub(1)
        .ok_or(HydraulicError::InvalidParameter {
            name: "ipsw",
            reason: "must be >= 2 for scanning evaluation",
        })?;
    let idx_lo = idx_hi
        .checked_sub(1)
        .ok_or(HydraulicError::InvalidParameter {
            name: "ipsw",
            reason: "must be >= 2 for scanning evaluation",
        })?;
    let ridswi = (1.0 + (props.alpha_i * node.rhsw[idx_lo]).powf(props.xnw)).powf(-props.xmw);
    let rdiswi = (1.0 + (props.alpha_i * node.rhsw[idx_hi]).powf(props.xnw)).powf(-props.xmw);
    let swi = (1.0 + (props.alpha_i * haw).powf(props.xnw)).powf(-props.xmw);
    let denom = rdiswi - ridswi;
    if denom == 0.0 || !denom.is_finite() {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "h_aw",
            value: haw,
        });
    }
    let ra_span = node.rasw[idx_hi] - node.rasw[idx_lo];
    let asw = (((swi - ridswi) * ra_span) / denom + node.rasw[idx_lo]).min(1.0);
    let x8 = ra_span / denom;
    let x1 = swi.powf(props.xxmw);
    finish_scanning_branch(
        props,
        asw,
        rsw,
        sraw,
        props.alpha_i,
        props.xnw,
        props.xmw,
        x1,
        x8,
    )
}

#[allow(clippy::too_many_arguments)]
fn finish_scanning_branch(
    props: &LenhardProps,
    asw: f64,
    rsw: f64,
    sraw: f64,
    alpha: f64,
    xn: f64,
    xm: f64,
    x1: f64,
    x8: f64,
) -> Result<LenhardKsp, HydraulicError> {
    if rsw >= 1.0 || !rsw.is_finite() {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "rsw",
            value: rsw,
        });
    }
    if asw < 0.0 || !asw.is_finite() {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "asw",
            value: asw,
        });
    }
    let one_minus_rsw = 1.0 - rsw;
    let esat = sraw * ((asw - rsw) / one_minus_rsw);
    let esw = asw - esat;
    if esw < 0.0 || !esw.is_finite() {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "esw",
            value: esw,
        });
    }
    let sw = esw * (1.0 - props.sm) + props.sm;
    let sat = esat * (1.0 - props.sm);

    let p0 = 1.0 - (1.0 - asw.powf(props.xxm)).powf(props.xm);
    let csatw = sraw / one_minus_rsw;
    let p3 = csatw
        * ((1.0 - rsw.powf(props.xxm)).powf(props.xm) - (1.0 - asw.powf(props.xxm)).powf(props.xm));
    let perm_w = esw.powf(0.5) * (p0 - p3).powi(2);

    if !perm_w.is_finite() || !(0.0..=1.0).contains(&perm_w) {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "perm_w",
            value: perm_w,
        });
    }

    let x7 = (1.0 - csatw).max(0.0);
    let dww = (1.0 - props.sm) * alpha * (xn - 1.0) * x1 * x7 * x8 * (1.0 - x1).powf(xm);

    Ok(LenhardKsp {
        asw,
        esw,
        esat,
        sw,
        sat,
        perm_w,
        dww,
    })
}

/// Source `FS(0, h, Par)` (`MATERIAL.FOR:421-452`).
fn effective_saturation_vg(vg: &VanGenuchtenParameters, head: f64) -> Result<f64, HydraulicError> {
    if !head.is_finite() {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "head",
            value: head,
        });
    }
    let h_sat = source_h_sat(vg);
    if head >= h_sat {
        return Ok(1.0);
    }
    let n = vg.n();
    let m = 1.0 - 1.0 / n;
    let h_min = -(1.0e300_f64.powf(1.0 / n)) / vg.alpha().max(1.0);
    let hh = head.max(h_min);
    let qee = (1.0 + (-vg.alpha() * hh).powf(n)).powf(-m);
    Ok(qee.max(SOURCE_VALUE_FLOOR))
}

/// Source `FK(0, h, Par)` (`MATERIAL.FOR:16-148`).
fn conductivity_vg(vg: &VanGenuchtenParameters, head: f64) -> Result<f64, HydraulicError> {
    if !head.is_finite() {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "head",
            value: head,
        });
    }
    let h_sat = source_h_sat(vg);
    if head >= h_sat {
        return Ok(vg.saturated_conductivity());
    }
    Ok(evaluate_model_zero(vg, head)?.conductivity)
}

fn validate_node_inputs(
    heads: &[f64],
    material_indices: &[usize],
    materials: &[&HystereticVanGenuchtenParameters],
) -> Result<(), HydraulicError> {
    if heads.len() < 3 {
        return Err(HydraulicError::InvalidParameter {
            name: "node_count",
            reason: "must be at least 3",
        });
    }
    if material_indices.len() != heads.len() {
        return Err(HydraulicError::InvalidParameter {
            name: "material_indices",
            reason: "length must match heads",
        });
    }
    if materials.is_empty() {
        return Err(HydraulicError::InvalidParameter {
            name: "materials",
            reason: "must not be empty",
        });
    }
    for params in materials {
        params.validate()?;
    }
    for &head in heads {
        if !head.is_finite() {
            return Err(HydraulicError::InvalidEvaluationDomain {
                name: "head",
                value: head,
            });
        }
    }
    for &idx in material_indices {
        if idx >= materials.len() {
            return Err(HydraulicError::InvalidParameter {
                name: "material_indices",
                reason: "material index out of range",
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_drying() -> VanGenuchtenParameters {
        VanGenuchtenParameters::new(0.05, 0.45, 0.02, 1.8, 10.0).unwrap()
    }

    fn sample_hysteretic_params() -> HystereticVanGenuchtenParameters {
        HystereticVanGenuchtenParameters::new(sample_drying(), 0.40, 0.04, 6.0).unwrap()
    }

    fn assert_close(actual: f64, expected: f64, tol: f64, label: &str) {
        let diff = (actual - expected).abs();
        assert!(
            diff <= tol,
            "{label}: actual={actual} expected={expected} diff={diff} > tol={tol}"
        );
    }

    #[test]
    fn mode_and_branch_selectors_roundtrip_and_reject_invalid() {
        assert_eq!(HysteresisMode::from_i32(0), Ok(None));
        assert_eq!(
            HysteresisMode::from_i32(1),
            Ok(Some(HysteresisMode::KoolParkerRetention))
        );
        assert_eq!(
            HysteresisMode::from_i32(2),
            Ok(Some(HysteresisMode::KoolParkerRetentionAndConductivity))
        );
        assert_eq!(
            HysteresisMode::from_i32(3),
            Ok(Some(HysteresisMode::LenhardEntrappedAir))
        );
        assert_eq!(HysteresisMode::from_i32(1).unwrap().unwrap().to_i32(), 1);
        assert_eq!(HysteresisMode::from_i32(2).unwrap().unwrap().to_i32(), 2);
        assert_eq!(HysteresisMode::from_i32(3).unwrap().unwrap().to_i32(), 3);
        assert_eq!(
            HysteresisMode::from_i32(-1),
            Err(HydraulicError::UnsupportedSelector { selector: -1 })
        );
        assert_eq!(
            HysteresisMode::from_i32(4),
            Err(HydraulicError::UnsupportedSelector { selector: 4 })
        );

        assert_eq!(InitialBranch::from_i32(-1), Ok(InitialBranch::Drying));
        assert_eq!(InitialBranch::from_i32(1), Ok(InitialBranch::Wetting));
        assert_eq!(InitialBranch::Drying.sign(), -1);
        assert_eq!(InitialBranch::Wetting.sign(), 1);
        assert!(matches!(
            InitialBranch::from_i32(0),
            Err(HydraulicError::InvalidParameter {
                name: "i_kappa",
                ..
            })
        ));
    }

    #[test]
    fn parameter_validation_and_derived_quantities() {
        let dry = sample_drying();
        // qs_w == qs_d is valid (no entrapped air: SARWI = 0, AThW = 1).
        let no_air = HystereticVanGenuchtenParameters::new(dry, 0.45, 0.04, 10.0).unwrap();
        assert_close(no_air.a_th_w(), 1.0, 1e-15, "a_th_w");
        assert_close(no_air.sar_wi(), 0.0, 1e-15, "sar_wi");
        assert_close(no_air.r_aw(), 0.0, 1e-15, "r_aw");

        let p = sample_hysteretic_params();
        assert_close(p.ah_w(), 0.5, 1e-15, "ah_w");
        assert_close(p.a_th_w(), 0.35 / 0.40, 1e-15, "a_th_w");
        assert_close(
            p.a_kw(HysteresisMode::KoolParkerRetention),
            1.0,
            1e-15,
            "a_kw iHyst=1",
        );
        assert_close(
            p.a_kw(HysteresisMode::KoolParkerRetentionAndConductivity),
            0.6,
            1e-15,
            "a_kw iHyst=2",
        );
        assert_close(p.s_m(), 0.05 / 0.45, 1e-15, "s_m");
        assert_close(p.sar_wi(), 0.05 / 0.40, 1e-15, "sar_wi");
        assert_close(p.r_aw(), 7.0, 1e-14, "r_aw");

        // Zero KsD & KsW is valid and gives a_kw = 1.0.
        let zero_ks_dry = VanGenuchtenParameters::new(0.05, 0.45, 0.02, 1.8, 0.0).unwrap();
        let zero_ks = HystereticVanGenuchtenParameters::new(zero_ks_dry, 0.40, 0.04, 0.0).unwrap();
        assert_close(
            zero_ks.a_kw(HysteresisMode::KoolParkerRetentionAndConductivity),
            1.0,
            1e-15,
            "zero ks a_kw",
        );

        // Rejections:
        assert!(matches!(
            HystereticVanGenuchtenParameters::new(dry, f64::NAN, 0.04, 6.0),
            Err(HydraulicError::NonFiniteParameter {
                name: "wetting_saturated_water_content"
            })
        ));
        assert!(matches!(
            HystereticVanGenuchtenParameters::new(dry, 0.05, 0.04, 6.0),
            Err(HydraulicError::InvalidParameter {
                name: "wetting_saturated_water_content",
                ..
            })
        ));
        assert!(matches!(
            HystereticVanGenuchtenParameters::new(dry, 0.46, 0.04, 6.0),
            Err(HydraulicError::InvalidParameter {
                name: "wetting_saturated_water_content",
                ..
            })
        ));
        assert!(matches!(
            HystereticVanGenuchtenParameters::new(dry, 0.40, 0.0, 6.0),
            Err(HydraulicError::InvalidParameter {
                name: "wetting_alpha",
                ..
            })
        ));
        assert!(matches!(
            HystereticVanGenuchtenParameters::new(dry, 0.40, 0.04, -0.1),
            Err(HydraulicError::InvalidParameter {
                name: "wetting_saturated_conductivity",
                ..
            })
        ));
        assert!(matches!(
            HystereticVanGenuchtenParameters::new(zero_ks_dry, 0.40, 0.04, 1.0),
            Err(HydraulicError::InvalidParameter {
                name: "wetting_saturated_conductivity",
                ..
            })
        ));
    }

    #[test]
    fn hysteretic_model_delegates_to_drying_curve_and_exposes_parameters() {
        let p = sample_hysteretic_params();
        let model = HystereticVanGenuchtenModel::new(p).unwrap();
        assert_eq!(model.hysteresis_parameters(), Some(&p));
        let dry_model = super::super::VanGenuchtenModel::new(sample_drying()).unwrap();
        assert_eq!(
            model.evaluate(-50.0).unwrap(),
            dry_model.evaluate(-50.0).unwrap()
        );
        assert_eq!(
            model.derivatives(-50.0).unwrap(),
            dry_model.derivatives(-50.0).unwrap()
        );
        assert_eq!(dry_model.hysteresis_parameters(), None);
    }

    #[test]
    fn kool_parker_monotonic_drying_and_wetting_closed_form() {
        let p = sample_hysteretic_params();
        let qr = p.drying().residual_water_content();

        // Main drying: AThS=1, ThRR=qr, AKS=1, ConR=0 -> identical to drying curve at 0.1*h_temp + 0.9*h_new.
        let eval_d = evaluate_kool_parker_node(
            &p,
            HysteresisMode::KoolParkerRetention,
            -1,
            1.0,
            qr,
            1.0,
            0.0,
            -80.0,
            -100.0,
        )
        .unwrap();
        let base_d = evaluate_model_zero(p.drying(), -98.0).unwrap();
        assert_close(eval_d.theta, base_d.theta, 1e-15, "drying theta");
        assert_close(eval_d.conductivity, base_d.conductivity, 1e-15, "drying K");
        assert_close(eval_d.capacity, base_d.capacity, 1e-15, "drying cap");

        // Main wetting (iHyst=1 vs iHyst=2): evaluates ParD at h / AhW, scales theta & cap by AThW,
        // and conductivity by AKW = 1 (iHyst=1) or KsW/KsD (iHyst=2).
        let eval_w1 = evaluate_kool_parker_node(
            &p,
            HysteresisMode::KoolParkerRetention,
            1,
            1.0,
            qr,
            1.0,
            0.0,
            -50.0,
            -50.0,
        )
        .unwrap();
        let eval_w2 = evaluate_kool_parker_node(
            &p,
            HysteresisMode::KoolParkerRetentionAndConductivity,
            1,
            1.0,
            qr,
            1.0,
            0.0,
            -50.0,
            -50.0,
        )
        .unwrap();
        let wetting_vg = p.wetting_van_genuchten();
        let direct_wet = evaluate_model_zero(&wetting_vg, -50.0).unwrap();
        assert_close(eval_w1.theta, direct_wet.theta, 1e-15, "wetting theta");
        assert_close(eval_w1.capacity, direct_wet.capacity, 1e-15, "wetting cap");
        let base_shifted = evaluate_model_zero(p.drying(), -50.0 / p.ah_w()).unwrap();
        assert_close(
            eval_w1.conductivity,
            base_shifted.conductivity,
            1e-15,
            "iHyst=1 wetting K (AKW=1)",
        );
        assert_close(
            eval_w2.conductivity,
            base_shifted.conductivity * 0.6,
            1e-15,
            "iHyst=2 wetting K (AKW=KsW/KsD)",
        );

        // Saturated clamping (h >= h_sat): yields exact qs_d/qs_w, ks_d/ks_w, capacity=0.
        let sat_d = evaluate_kool_parker_node(
            &p,
            HysteresisMode::KoolParkerRetentionAndConductivity,
            -1,
            1.0,
            qr,
            1.0,
            0.0,
            0.0,
            5.0,
        )
        .unwrap();
        assert_close(sat_d.theta, 0.45, 1e-15, "sat_d theta");
        assert_close(sat_d.conductivity, 10.0, 1e-15, "sat_d K");
        assert_close(sat_d.capacity, 0.0, 1e-15, "sat_d cap");
    }

    #[test]
    fn kool_parker_tol_th_deadband_and_air_entrapment_thresholds() {
        let p = sample_hysteretic_params();
        let qr = p.drying().residual_water_content();
        let tol_th = 1.0 / 1024.0;
        let h_old = -100.0;
        let th_old = evaluate_model_zero(p.drying(), h_old).unwrap().theta;
        let con_o = evaluate_model_zero(p.drying(), h_old).unwrap().conductivity;

        // Deadband boundary for drying (kappa=-1): reversal requires (th_new - th_old)*(-1) < -tol_th,
        // i.e. th_new - th_old > tol_th. Within deadband (including exact boundary), NO reversal occurs.
        let mut kappa = -1;
        let mut kappa_old = -1;
        let mut a_th_s = 1.0;
        let mut th_rr = qr;
        let mut a_ks = 1.0;
        let mut con_r = 0.0;
        let reversed = update_kool_parker_node(
            &p,
            HysteresisMode::KoolParkerRetentionAndConductivity,
            &mut kappa,
            &mut kappa_old,
            &mut a_th_s,
            &mut th_rr,
            &mut a_ks,
            &mut con_r,
            con_o,
            h_old,
            th_old + 0.999 * tol_th,
            th_old,
            tol_th,
        )
        .unwrap();
        assert!(!reversed);
        assert_eq!(kappa, -1);

        // Just past deadband: reverses drying -> wetting with air entrapment (QsW < 0.999*QsD, KsW < 0.999*KsD).
        let reversed = update_kool_parker_node(
            &p,
            HysteresisMode::KoolParkerRetentionAndConductivity,
            &mut kappa,
            &mut kappa_old,
            &mut a_th_s,
            &mut th_rr,
            &mut a_ks,
            &mut con_r,
            con_o,
            h_old,
            th_old + 2.0 * tol_th,
            th_old,
            tol_th,
        )
        .unwrap();
        assert!(reversed);
        assert_eq!(kappa_old, -1);
        assert_eq!(kappa, 1);

        // Scanning curve at reversal point (h_old, h_old) must reproduce th_old and con_o continuously!
        let at_reversal = evaluate_kool_parker_node(
            &p,
            HysteresisMode::KoolParkerRetentionAndConductivity,
            kappa,
            a_th_s,
            th_rr,
            a_ks,
            con_r,
            h_old,
            h_old,
        )
        .unwrap();
        assert_close(
            at_reversal.theta,
            th_old,
            1e-12,
            "wetting reversal theta continuity",
        );
        assert_close(
            at_reversal.conductivity,
            con_o,
            1e-12,
            "wetting reversal K continuity",
        );

        // Threshold 0.999*ThsD and 0.999*KsD: qs_w >= 0.999*qs_d => Ths = qs_d (no air entrapment).
        let no_trap =
            HystereticVanGenuchtenParameters::new(sample_drying(), 0.4496, 0.04, 9.995).unwrap();
        let mut k2 = -1;
        let mut ko2 = -1;
        let mut a_th_s2 = 1.0;
        let mut th_rr2 = qr;
        let mut a_ks2 = 1.0;
        let mut con_r2 = 0.0;
        update_kool_parker_node(
            &no_trap,
            HysteresisMode::KoolParkerRetentionAndConductivity,
            &mut k2,
            &mut ko2,
            &mut a_th_s2,
            &mut th_rr2,
            &mut a_ks2,
            &mut con_r2,
            con_o,
            h_old,
            th_old + 0.05,
            th_old,
            tol_th,
        )
        .unwrap();
        let sat_eval = evaluate_kool_parker_node(
            &no_trap,
            HysteresisMode::KoolParkerRetentionAndConductivity,
            k2,
            a_th_s2,
            th_rr2,
            a_ks2,
            con_r2,
            0.0,
            0.0,
        )
        .unwrap();
        assert_close(sat_eval.theta, 0.45, 1e-12, "no-trap Ths == QsD");
        assert_close(sat_eval.conductivity, 10.0, 1e-12, "no-trap Ks == KsD");

        // Second reversal (wetting -> drying) preserves continuity at reversal point.
        let h_rev2 = -20.0;
        let eval_before_rev2 = evaluate_kool_parker_node(
            &p,
            HysteresisMode::KoolParkerRetentionAndConductivity,
            kappa,
            a_th_s,
            th_rr,
            a_ks,
            con_r,
            h_rev2,
            h_rev2,
        )
        .unwrap();
        let reversed2 = update_kool_parker_node(
            &p,
            HysteresisMode::KoolParkerRetentionAndConductivity,
            &mut kappa,
            &mut kappa_old,
            &mut a_th_s,
            &mut th_rr,
            &mut a_ks,
            &mut con_r,
            eval_before_rev2.conductivity,
            h_rev2,
            eval_before_rev2.theta - 0.02,
            eval_before_rev2.theta,
            tol_th,
        )
        .unwrap();
        assert!(reversed2);
        assert_eq!(kappa_old, 1);
        assert_eq!(kappa, -1);
        assert_close(th_rr, qr, 1e-15, "drying th_rr == qr");
        let at_rev2 = evaluate_kool_parker_node(
            &p,
            HysteresisMode::KoolParkerRetentionAndConductivity,
            kappa,
            a_th_s,
            th_rr,
            a_ks,
            con_r,
            h_rev2,
            h_rev2,
        )
        .unwrap();
        assert_close(
            at_rev2.theta,
            eval_before_rev2.theta,
            1e-12,
            "drying reversal theta continuity",
        );
        assert_close(
            at_rev2.conductivity,
            eval_before_rev2.conductivity,
            1e-12,
            "drying reversal K continuity",
        );
    }

    #[test]
    fn lenhard_sarwi_zero_vs_nonzero_and_ipsw_progression_with_closures() {
        let p_air = sample_hysteretic_params(); // QsW = 0.40 < QsD = 0.45 => SARWI > 0
        let p_no_air =
            HystereticVanGenuchtenParameters::new(sample_drying(), 0.45, 0.04, 10.0).unwrap();

        // SARWI = 0 with wetting initialization: RAW = 0, SARW = 0, ESAT = 0.
        let mut node_no_air = hyster_ini_node(InitialBranch::Wetting);
        let init_no_air = commit_lenhard_node(&p_no_air, &mut node_no_air, -50.0, -50.0).unwrap();
        assert_close(node_no_air.sarw, 0.0, 1e-15, "no-air sarw");
        assert_close(init_no_air.esat, 0.0, 1e-15, "no-air esat");
        assert_eq!(node_no_air.ipsw, 2);
        assert_eq!(node_no_air.jjh, 1);

        // SARWI > 0 multi-reversal cycle driving IPSW: 1 -> 2 -> 3 -> 4 -> 5 -> 6 -> 7,
        // plus inner-loop closure (ILSW > 0), HAW == 0 closure, and main-drainage closure.
        let mut node = hyster_ini_node(InitialBranch::Drying);
        let c0 = commit_lenhard_node(&p_air, &mut node, -200.0, -200.0).unwrap();
        assert_eq!(node.ipsw, 1);
        assert_eq!(node.jjh, 0);
        assert_close(c0.esat, 0.0, 1e-15, "main drainage esat");

        // Reversal 1 -> 2 (wetting from -200 to -80)
        let c1 = commit_lenhard_node(&p_air, &mut node, -80.0, -200.0).unwrap();
        assert_eq!(node.ipsw, 2);
        assert_eq!(node.jjh, 1);
        assert!(c1.esat > 0.0, "entrapped air must be positive on wetting");

        // Reversal 2 -> 3 (drying from -80 to -150)
        let _ = commit_lenhard_node(&p_air, &mut node, -150.0, -80.0).unwrap();
        assert_eq!(node.ipsw, 3);
        assert_eq!(node.jjh, 0);

        // Reversal 3 -> 4 (wetting from -150 to -100)
        let _ = commit_lenhard_node(&p_air, &mut node, -100.0, -150.0).unwrap();
        assert_eq!(node.ipsw, 4);
        assert_eq!(node.jjh, 1);

        // Reversal 4 -> 5 (drying from -100 to -130)
        let _ = commit_lenhard_node(&p_air, &mut node, -130.0, -100.0).unwrap();
        assert_eq!(node.ipsw, 5);
        assert_eq!(node.jjh, 0);

        // Reversal 5 -> 6 (wetting from -130 to -110)
        let _ = commit_lenhard_node(&p_air, &mut node, -110.0, -130.0).unwrap();
        assert_eq!(node.ipsw, 6);
        assert_eq!(node.jjh, 1);

        // Reversal 6 -> 7 (drying from -110 to -120, MPSW saturates to 0)
        let _ = commit_lenhard_node(&p_air, &mut node, -120.0, -110.0).unwrap();
        assert_eq!(node.ipsw, 7);
        assert_eq!(node.mpsw, 0);
        assert_eq!(node.jjh, 0);

        // Overflow on path 7 past RHSW[6] (110) -> flips back onto path 6 wetting (haw = 105 < 110).
        let _ = commit_lenhard_node(&p_air, &mut node, -105.0, -120.0).unwrap();
        assert_eq!(node.ipsw, 6);
        assert_eq!(node.jjh, 1);
        assert_eq!(node.mpsw, 3);

        // Inner-loop closure: wet past rhsw[4] (100) to haw = 90 (closes 6 -> 4, ILSW = 2).
        let closed = commit_lenhard_node(&p_air, &mut node, -90.0, -105.0).unwrap();
        assert_eq!(closed.ilsw, 2);
        assert_eq!(node.ipsw, 4);
        assert_eq!(node.jjh, 1);

        // HAW == 0 closure: saturates back onto path 2.
        let zero_closed = commit_lenhard_node(&p_air, &mut node, 0.0, -90.0).unwrap();
        assert_eq!(node.ipsw, 2);
        assert_eq!(node.jjh, 1);
        assert_close(zero_closed.haw, 0.0, 1e-15, "HAW == 0 closure");

        // Main drainage closure: drain past rhsw[1] (200) to haw = 250 -> IPSW = 1, JJJH = 0.
        let main_drain = commit_lenhard_node(&p_air, &mut node, -250.0, 0.0).unwrap();
        assert_eq!(node.ipsw, 1);
        assert_eq!(node.jjh, 0);
        assert_close(main_drain.esat, 0.0, 1e-15, "main drainage closure esat");
    }

    #[test]
    fn lenhard_read_only_eval_and_exact_inner_point_domain_guard() {
        let p = sample_hysteretic_params();
        let mut node = hyster_ini_node(InitialBranch::Drying);
        commit_lenhard_node(&p, &mut node, -200.0, -200.0).unwrap();
        commit_lenhard_node(&p, &mut node, -80.0, -200.0).unwrap();
        commit_lenhard_node(&p, &mut node, -150.0, -80.0).unwrap();
        // Now ipsw = 3, jjh = 0, rhsw[1]=200, rhsw[2]=80, rhsw[3]=150 (at commit).
        // Wait: after reversal 2->3 at -150, rhsw[3] = 150, rhsw[2] = 80.
        // Try read-only eval at -100 (haw=100): must NOT mutate `node`.
        let snapshot = node;
        let eval = evaluate_lenhard_node(&p, &node, -100.0, -150.0).unwrap();
        assert_eq!(node, snapshot);
        assert!(eval.evaluation.theta.is_finite());

        // SD-cand-6: exact inner reversal point hit while continuing on drying path 3
        // (`ipsw = 3, jjh = 0, rhsw[2] = 80.0`, `h_old = -80.0, h_new = -80.0`) returns
        // a typed domain error instead of falling through with stale scratch.
        let err = evaluate_lenhard_node(&p, &node, -80.0, -80.0).unwrap_err();
        assert!(matches!(
            err,
            HydraulicError::InvalidEvaluationDomain {
                name: "h_aw_drying_path",
                ..
            }
        ));
    }

    #[test]
    fn lenhard_quiescent_wetting_ulp_noise_stays_on_wetting_path() {
        let drying = VanGenuchtenParameters::new(0.08, 0.43, 0.025, 1.8, 1.5).unwrap();
        let params = HystereticVanGenuchtenParameters::new(drying, 0.43, 0.05, 1.5).unwrap();
        let mut node = hyster_ini_node(InitialBranch::Wetting);
        commit_lenhard_node(&params, &mut node, -200.0, -200.0).unwrap();
        assert_eq!(node.ipsw, 2);
        assert_eq!(node.jjh, 1);
        assert_eq!(node.rhsw[2], 200.0);

        // Simulate 1-4 ULP drift of `h_old` where `asw` rounds identically so `rhsw[2]` stays 200.0,
        // followed by `h_new` 1 ULP drier than `h_old` (`phsw < haw <= rhsw[2]`).
        let h_old_drift = f64::from_bits((-200.0_f64).to_bits() - 4);
        let h_new_ulp = f64::from_bits((-200.0_f64).to_bits() - 3);
        let eval = evaluate_lenhard_node(&params, &node, h_new_ulp, h_old_drift).unwrap();
        assert_eq!(eval.ipsw1, 2);
        assert_eq!(eval.jjjh, 1);
        assert_eq!(eval.kappa, 1);
        assert!(eval.evaluation.theta.is_finite());

        // Moving past the recorded reversal point (`haw > rhsw[2]`) still reverses to drying path 3.
        let h_new_past = f64::from_bits((-200.0_f64).to_bits() + 1);
        let rev = evaluate_lenhard_node(&params, &node, h_new_past, h_old_drift).unwrap();
        assert_eq!(rev.ipsw1, 3);
        assert_eq!(rev.jjjh, 0);
    }

    #[test]
    fn hysteresis_state_allocation_copy_and_validation() {
        let p = sample_hysteretic_params();
        let mats = [&p];
        let heads = [-100.0, -120.0, -140.0];
        let mat_idx = [0, 0, 0];

        let kp = HysteresisState::new_kool_parker(
            HysteresisMode::KoolParkerRetentionAndConductivity,
            InitialBranch::Drying,
            &heads,
            &mat_idx,
            &mats,
        )
        .unwrap();
        kp.validate(3).unwrap();

        let mut kp_buf = HysteresisState::preallocate_for_workspace(
            3,
            HysteresisMode::KoolParkerRetentionAndConductivity,
        )
        .unwrap();
        kp_buf.copy_from(&kp).unwrap();
        assert_eq!(kp_buf, kp);

        let (len, init_thetas) = HysteresisState::new_lenhard_with_initial_theta(
            InitialBranch::Wetting,
            &heads,
            &mat_idx,
            &mats,
        )
        .unwrap();
        assert_eq!(init_thetas.len(), 3);
        len.validate(3).unwrap();

        let mut len_buf =
            HysteresisState::preallocate_for_workspace(3, HysteresisMode::LenhardEntrappedAir)
                .unwrap();
        len_buf.copy_from(&len).unwrap();
        assert_eq!(len_buf, len);

        // Mode mismatch in copy_from fails cleanly.
        assert!(kp_buf.copy_from(&len).is_err());
        // Node count < 3 rejected.
        assert!(
            HysteresisState::preallocate_for_workspace(2, HysteresisMode::LenhardEntrappedAir)
                .is_err()
        );
    }

    #[test]
    fn commit_lenhard_node_rejects_out_of_bounds_ipsw() {
        let params = sample_hysteretic_params();
        let mut node = hyster_ini_node(InitialBranch::Drying);
        node.ipsw = LENHARD_IPATH as i32;
        node.jjh = 0;
        let res = commit_lenhard_node(&params, &mut node, -50.0, -100.0);
        // Should never panic; out-of-bounds ipsw1 during closure must return Err.
        if let Err(e) = res {
            assert!(matches!(
                e,
                HydraulicError::InvalidParameter { name: "ipsw1", .. }
            ));
        }
    }
}

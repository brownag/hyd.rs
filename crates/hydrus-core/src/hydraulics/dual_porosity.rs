use super::van_genuchten::evaluate_model_zero;
use super::{
    Evaluation, HydraulicDerivatives, HydraulicModel, VanGenuchtenModel, VanGenuchtenParameters,
};
use crate::HydraulicError;

/// Minimum hydraulic conductivity and water-content floor used by `MATERIAL.FOR` (`1.0e-37`).
const SOURCE_VALUE_FLOOR_F32: f32 = 1.0e-37_f32;
const SOURCE_VALUE_FLOOR_F64: f64 = 1.0e-37_f64;

/// Dry pressure-head floor returned by `MATERIAL.FOR:374` (`FH`, `-1.0e37`).
const SOURCE_DRY_HEAD_FLOOR_F64: f64 = -1.0e37_f64;

/// Maximum normalized effective saturation accepted by `MATERIAL.FOR` `FH`/`FK`/`FQ`.
const SOURCE_MAX_QEE: f64 = 0.999_999_999_999_999_f64;

/// Mobile/immobile dual-porosity exchange mode (`INPUT.FOR:617-624`, `WATFLOW.FOR:1038-1056`).
///
/// Distinct from Durner bimodal retention (`iModel = 5`, single water domain) and
/// dual-permeability (`iModel = 8`, rejected in `MatIn`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DualPorosityMode {
    /// `iDualPor = 1` (legacy `iModel = 6`): first-order water-content-driven transfer (`NPar = 9`).
    WaterContentTransfer,
    /// `iDualPor = 2` (legacy `iModel = 7`): pressure-head-driven transfer using `FH`/`FK` (`NPar = 11`).
    HeadTransfer,
}

impl DualPorosityMode {
    /// Converts a legacy `iDualPor` selector (`0`, `1`, or `2`) into `Option<DualPorosityMode>`.
    pub fn from_i_dual_por(selector: i32) -> Result<Option<Self>, HydraulicError> {
        match selector {
            0 => Ok(None),
            1 => Ok(Some(Self::WaterContentTransfer)),
            2 => Ok(Some(Self::HeadTransfer)),
            selector => Err(HydraulicError::UnsupportedSelector { selector }),
        }
    }

    /// Maps a legacy `SELECTOR.IN` `iModel` selector to [`DualPorosityMode`].
    ///
    /// Accepts `6` (`iDualPor = 1`) and `7` (`iDualPor = 2`) only. Explicitly rejects
    /// Durner bimodal (`iModel = 5`), dual-permeability (`iModel = 8`), and all other
    /// hydraulic selectors with [`HydraulicError::UnsupportedSelector`].
    pub fn from_legacy_model(i_model: i32) -> Result<Self, HydraulicError> {
        match i_model {
            6 => Ok(Self::WaterContentTransfer),
            7 => Ok(Self::HeadTransfer),
            selector => Err(HydraulicError::UnsupportedSelector { selector }),
        }
    }

    /// Returns the legacy `iDualPor` integer (`1` or `2`).
    pub fn to_i_dual_por(self) -> i32 {
        match self {
            Self::WaterContentTransfer => 1,
            Self::HeadTransfer => 2,
        }
    }

    /// Returns the legacy `SELECTOR.IN` `iModel` integer (`6` or `7`).
    pub fn to_legacy_model(self) -> i32 {
        match self {
            Self::WaterContentTransfer => 6,
            Self::HeadTransfer => 7,
        }
    }
}

/// Immobile-domain retention and exchange parameters (`ParD(7..11, M)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DualPorosityTransferParameters {
    /// `iDualPor = 1`: `ParD(7..9, M) = (QrIm, QsIm, Omega)`.
    WaterContent {
        theta_r_immobile: f64,
        theta_s_immobile: f64,
        omega: f64,
    },
    /// `iDualPor = 2`: `ParD(7..11, M) = (QrIm, QsIm, Alfa2, n2, KsIm)`.
    Head {
        theta_r_immobile: f64,
        theta_s_immobile: f64,
        alpha_immobile: f64,
        n_immobile: f64,
        ks_immobile: f64,
    },
}

impl DualPorosityTransferParameters {
    /// Validates finiteness and physical bounds per `M8_DUAL_POROSITY_CONTRACT.md`.
    pub fn validate(&self) -> Result<(), HydraulicError> {
        match *self {
            Self::WaterContent {
                theta_r_immobile,
                theta_s_immobile,
                omega,
            } => {
                for (name, value) in [
                    ("theta_r_immobile", theta_r_immobile),
                    ("theta_s_immobile", theta_s_immobile),
                    ("omega", omega),
                ] {
                    if !value.is_finite() {
                        return Err(HydraulicError::NonFiniteParameter { name });
                    }
                }
                if theta_r_immobile >= theta_s_immobile {
                    return Err(HydraulicError::InvalidParameter {
                        name: "immobile_water_content",
                        reason: "residual must be below saturated",
                    });
                }
                if omega < 0.0 {
                    return Err(HydraulicError::InvalidParameter {
                        name: "omega",
                        reason: "must be non-negative",
                    });
                }
            }
            Self::Head {
                theta_r_immobile,
                theta_s_immobile,
                alpha_immobile,
                n_immobile,
                ks_immobile,
            } => {
                for (name, value) in [
                    ("theta_r_immobile", theta_r_immobile),
                    ("theta_s_immobile", theta_s_immobile),
                    ("alpha_immobile", alpha_immobile),
                    ("n_immobile", n_immobile),
                    ("ks_immobile", ks_immobile),
                ] {
                    if !value.is_finite() {
                        return Err(HydraulicError::NonFiniteParameter { name });
                    }
                }
                if theta_r_immobile >= theta_s_immobile {
                    return Err(HydraulicError::InvalidParameter {
                        name: "immobile_water_content",
                        reason: "residual must be below saturated",
                    });
                }
                if alpha_immobile <= 0.0 {
                    return Err(HydraulicError::InvalidParameter {
                        name: "alpha_immobile",
                        reason: "must be positive",
                    });
                }
                if n_immobile <= 1.0 {
                    return Err(HydraulicError::InvalidParameter {
                        name: "n_immobile",
                        reason: "must be greater than one",
                    });
                }
                if ks_immobile < 0.0 {
                    return Err(HydraulicError::InvalidParameter {
                        name: "ks_immobile",
                        reason: "must be non-negative",
                    });
                }
            }
        }
        Ok(())
    }

    /// Returns the dual-porosity exchange mode corresponding to these parameters.
    pub fn mode(&self) -> DualPorosityMode {
        match self {
            Self::WaterContent { .. } => DualPorosityMode::WaterContentTransfer,
            Self::Head { .. } => DualPorosityMode::HeadTransfer,
        }
    }

    /// Immobile residual water content (`ParD(7, M)`).
    pub fn theta_r_immobile(&self) -> f64 {
        match *self {
            Self::WaterContent {
                theta_r_immobile, ..
            }
            | Self::Head {
                theta_r_immobile, ..
            } => theta_r_immobile,
        }
    }

    /// Immobile saturated water content (`ParD(8, M)`).
    pub fn theta_s_immobile(&self) -> f64 {
        match *self {
            Self::WaterContent {
                theta_s_immobile, ..
            }
            | Self::Head {
                theta_s_immobile, ..
            } => theta_s_immobile,
        }
    }
}

/// Validated mobile (`ParD(1..6, M)`) and immobile (`ParD(7..11, M)`) dual-porosity parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DualPorosityParameters {
    mobile: VanGenuchtenParameters,
    transfer: DualPorosityTransferParameters,
}

impl DualPorosityParameters {
    /// Constructs and validates mobile and immobile dual-porosity parameters.
    pub fn new(
        mobile: VanGenuchtenParameters,
        transfer: DualPorosityTransferParameters,
    ) -> Result<Self, HydraulicError> {
        let parameters = Self { mobile, transfer };
        parameters.validate()?;
        Ok(parameters)
    }

    /// Parses a legacy `ParD(1..NPar, M)` row (`NPar = 9` for `iDualPor = 1`, `11` for `iDualPor = 2`).
    pub fn from_par_row(mode: DualPorosityMode, par: &[f64]) -> Result<Self, HydraulicError> {
        let expected_len = match mode {
            DualPorosityMode::WaterContentTransfer => 9,
            DualPorosityMode::HeadTransfer => 11,
        };
        if par.len() != expected_len {
            return Err(HydraulicError::InvalidParameter {
                name: "par",
                reason: "parameter row length does not match dual-porosity mode",
            });
        }
        let mobile = VanGenuchtenParameters::new(par[0], par[1], par[2], par[3], par[4])?
            .with_pore_connectivity(par[5])?;
        let transfer = match mode {
            DualPorosityMode::WaterContentTransfer => {
                DualPorosityTransferParameters::WaterContent {
                    theta_r_immobile: par[6],
                    theta_s_immobile: par[7],
                    omega: par[8],
                }
            }
            DualPorosityMode::HeadTransfer => DualPorosityTransferParameters::Head {
                theta_r_immobile: par[6],
                theta_s_immobile: par[7],
                alpha_immobile: par[8],
                n_immobile: par[9],
                ks_immobile: par[10],
            },
        };
        Self::new(mobile, transfer)
    }

    /// Validates both mobile van Genuchten and immobile transfer parameters.
    pub fn validate(&self) -> Result<(), HydraulicError> {
        self.mobile.validate()?;
        self.transfer.validate()
    }

    /// Returns the mobile van Genuchten-Mualem parameters (`ParD(1..6, M)`).
    pub fn mobile(&self) -> &VanGenuchtenParameters {
        &self.mobile
    }

    /// Returns the immobile retention and transfer parameters (`ParD(7..11, M)`).
    pub fn transfer(&self) -> &DualPorosityTransferParameters {
        &self.transfer
    }

    /// Returns the dual-porosity exchange mode for these parameters.
    pub fn mode(&self) -> DualPorosityMode {
        self.transfer.mode()
    }
}

/// Validated dual-porosity material exposing mobile `iModel = 0` [`HydraulicModel`]
/// evaluation alongside immobile exchange parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct DualPorosityMaterial {
    parameters: DualPorosityParameters,
    mobile_model: VanGenuchtenModel,
}

impl DualPorosityMaterial {
    /// Constructs a validated dual-porosity material.
    pub fn new(parameters: DualPorosityParameters) -> Result<Self, HydraulicError> {
        parameters.validate()?;
        let mobile_model = VanGenuchtenModel::new(*parameters.mobile())?;
        Ok(Self {
            parameters,
            mobile_model,
        })
    }

    /// Returns the validated dual-porosity parameters (`ParD(1..11, M)`).
    pub fn parameters(&self) -> &DualPorosityParameters {
        &self.parameters
    }

    /// Returns the mobile-domain `iModel = 0` van Genuchten model.
    pub fn mobile_model(&self) -> &VanGenuchtenModel {
        &self.mobile_model
    }

    /// Returns the dual-porosity exchange mode (`iDualPor = 1` or `2`).
    pub fn mode(&self) -> DualPorosityMode {
        self.parameters.mode()
    }

    /// Inverts mobile `iModel = 0` water content to pressure head (`FH` semantics).
    pub fn head(&self, theta: f64) -> Result<f64, HydraulicError> {
        self.mobile_model.head(theta)
    }
}

impl HydraulicModel for DualPorosityMaterial {
    fn evaluate(&self, head: f64) -> Result<Evaluation, HydraulicError> {
        self.mobile_model.evaluate(head)
    }

    fn derivatives(&self, head: f64) -> Result<HydraulicDerivatives, HydraulicError> {
        let evaluation = evaluate_model_zero(self.parameters.mobile(), head)?;
        Ok(evaluation.derivatives)
    }

    fn dual_porosity_parameters(&self) -> Option<&DualPorosityParameters> {
        Some(&self.parameters)
    }
}

/// Domain-level output of one `DualPor` evaluation (`WATFLOW.FOR:1070-1071`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DualPorosityStepOutput {
    /// Trapezoidal integral `WTransf = sum((SinkIm[i-1] + SinkIm[i]) / 2 * (x[i] - x[i-1]))` (`[L/T]`).
    pub w_transf: f64,
}

/// Evaluates `subroutine DualPor` (`WATFLOW.FOR:1027-1075`) into preallocated slices without
/// heap allocation.
///
/// Preserves Fortran single-precision (`f32`) operation order and clamping (including Q-3 and
/// Q-4) while widening to `f64` inside `FH`/`FK` (`MATERIAL.FOR:18-79, 350-374`) with the
/// `1.0e-37` `Ks` floor and narrowing back via `as f32` before writing outputs as `f64`.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_dual_porosity_into(
    mode: DualPorosityMode,
    materials: &[DualPorosityMaterial],
    material_indices: &[usize],
    coordinates: &[f64],
    theta_mobile_old: &[f64],
    theta_immobile_old: &[f64],
    heads_new: &[f64],
    dt: f64,
    h_crit_a: Option<f64>,
    sink_immobile_out: &mut [f64],
    theta_immobile_new_out: &mut [f64],
) -> Result<DualPorosityStepOutput, HydraulicError> {
    if !dt.is_finite() || dt <= 0.0 {
        return Err(HydraulicError::InvalidEvaluationDomain {
            name: "dt",
            value: dt,
        });
    }
    if let Some(h_crit) = h_crit_a {
        if !h_crit.is_finite() {
            return Err(HydraulicError::InvalidEvaluationDomain {
                name: "h_crit_a",
                value: h_crit,
            });
        }
    }

    validate_materials(materials, Some(mode))?;
    validate_coordinates(coordinates)?;

    let nodes = coordinates.len();
    validate_node_slice_len("material_indices", material_indices.len(), nodes)?;
    validate_node_slice_len("theta_mobile_old", theta_mobile_old.len(), nodes)?;
    validate_node_slice_len("theta_immobile_old", theta_immobile_old.len(), nodes)?;
    validate_node_slice_len("heads_new", heads_new.len(), nodes)?;
    validate_node_slice_len("sink_immobile_out", sink_immobile_out.len(), nodes)?;
    validate_node_slice_len(
        "theta_immobile_new_out",
        theta_immobile_new_out.len(),
        nodes,
    )?;

    validate_material_indices(material_indices, materials.len())?;
    validate_finite_slice("theta_mobile_old", theta_mobile_old)?;
    validate_finite_slice("theta_immobile_old", theta_immobile_old)?;
    validate_finite_slice("heads_new", heads_new)?;

    let dt_f32 = dt as f32;
    let h_crit_a_f32 = h_crit_a.map(|v| v as f32);
    let mut w_transf = 0.0_f32;
    let mut prev_sink = 0.0_f32;

    for i in 0..nodes {
        let material = &materials[material_indices[i]];
        let mobile = material.parameters().mobile();
        let transfer = material.parameters().transfer();

        let thr = mobile.residual_water_content() as f32;
        let ths = mobile.saturated_water_content() as f32;
        let b_par = mobile.pore_connectivity() as f32;

        let qr_im = transfer.theta_r_immobile() as f32;
        let qs_im = transfer.theta_s_immobile() as f32;

        let th_old = theta_mobile_old[i] as f32;
        let th_old_im = theta_immobile_old[i] as f32;
        let h_new = heads_new[i] as f32;

        // `SeIm = min(1., (ThOldIm(i) - ParD(7,M)) / (ParD(8,M) - ParD(7,M)))` (`WATFLOW.FOR:1037`).
        let se_im = 1.0_f32.min((th_old_im - qr_im) / (qs_im - qr_im));

        let mut delta_th = None;
        let mut sink = match *transfer {
            DualPorosityTransferParameters::WaterContent { omega, .. } => {
                // `WATFLOW.FOR:1039-1042`
                let se = 1.0_f32.min((th_old - thr) / (ths - thr));
                let sink = (omega as f32) * (se - se_im);
                delta_th = Some(
                    (se - se_im) / (ths - thr + qs_im - qr_im) * (ths - thr) * (qs_im - qr_im),
                );
                sink
            }
            DualPorosityTransferParameters::Head {
                alpha_immobile,
                n_immobile,
                ks_immobile,
                ..
            } => {
                // `WATFLOW.FOR:1044-1055`
                let alfa_im = alpha_immobile as f32;
                let n_im = n_immobile as f32;
                let ks_im = ks_immobile as f32;
                let h_im = fh_model_zero(se_im, qr_im, qs_im, alfa_im, n_im);
                let cond_m = fk_model_zero(h_im, qr_im, qs_im, alfa_im, n_im, ks_im, b_par);
                let cond_f = fk_model_zero(h_new, qr_im, qs_im, alfa_im, n_im, ks_im, b_par);
                let mut sink = 0.5_f32 * (cond_m + cond_f) * (h_new - h_im);
                if let Some(h_crit) = h_crit_a_f32 {
                    if i + 1 == nodes
                        && (h_crit - h_new).abs() < -0.001_f32 * h_crit
                        && (h_crit - h_im).abs() < -0.01_f32 * h_crit
                    {
                        sink = 0.0_f32;
                    }
                }
                sink
            }
        };

        // Positive `SinkIm` clamp (`WATFLOW.FOR:1057-1061`, mobile -> immobile).
        if sink > 0.0_f32 {
            let mut tr_max_im = (qs_im - th_old_im) / dt_f32;
            if let Some(dth) = delta_th {
                tr_max_im = (dth / dt_f32).min(tr_max_im);
            }
            if sink > tr_max_im {
                sink = tr_max_im;
            }
        }
        // Negative `SinkIm` clamp (`WATFLOW.FOR:1062-1066`, immobile -> mobile; preserves Q-3).
        if sink < 0.0_f32 {
            let mut tr_max_im = -((ths - th_old) / dt_f32);
            if let Some(dth) = delta_th {
                tr_max_im = (dth / dt_f32).max(tr_max_im);
            }
            if sink < tr_max_im {
                sink = tr_max_im;
            }
        }

        // `ThNewIm(i) = max(min(ThOldIm(i) + SinkIm(i)*dt, ParD(8,M)), ParD(7,M))` (`WATFLOW.FOR:1068`).
        let th_new_im = (th_old_im + sink * dt_f32).min(qs_im).max(qr_im);

        // `if(i.ge.2) WTransf = WTransf + (SinkIm(i-1) + SinkIm(i))/2. * (x(i) - x(i-1))` (`:1070-1071`).
        if i >= 1 {
            let dx = (coordinates[i] as f32) - (coordinates[i - 1] as f32);
            w_transf += (prev_sink + sink) / 2.0_f32 * dx;
        }
        prev_sink = sink;

        sink_immobile_out[i] = f64::from(sink);
        theta_immobile_new_out[i] = f64::from(th_new_im);
    }

    Ok(DualPorosityStepOutput {
        w_transf: f64::from(w_transf),
    })
}

/// Initializes immobile water content at equilibrium (`subroutine InitDualPor`, `INPUT.FOR:508-532`)
/// when `lInitW == .false.`.
///
/// - For `iDualPor = 1`: sets `Se = (ThOld - Qr) / (Qs - Qr)` and
///   `ThNewIm = QrIm + Se * (QsIm - QrIm)` in `f32`.
/// - For `iDualPor = 2`: evaluates `FQ(0, hNew, ParD(7..10, M))` (`MATERIAL.FOR:279-310`).
pub fn init_dual_por_equilibrium(
    mode: DualPorosityMode,
    materials: &[DualPorosityMaterial],
    material_indices: &[usize],
    heads: &[f64],
    theta_mobile_old: &[f64],
    theta_immobile_out: &mut [f64],
) -> Result<(), HydraulicError> {
    validate_materials(materials, Some(mode))?;
    let nodes = heads.len();
    if nodes == 0 {
        return Err(HydraulicError::InvalidMesh {
            name: "heads",
            reason: "must not be empty",
        });
    }
    validate_node_slice_len("material_indices", material_indices.len(), nodes)?;
    validate_node_slice_len("theta_mobile_old", theta_mobile_old.len(), nodes)?;
    validate_node_slice_len("theta_immobile_out", theta_immobile_out.len(), nodes)?;
    validate_material_indices(material_indices, materials.len())?;
    validate_finite_slice("heads", heads)?;
    validate_finite_slice("theta_mobile_old", theta_mobile_old)?;

    for i in 0..nodes {
        let material = &materials[material_indices[i]];
        let mobile = material.parameters().mobile();
        let transfer = material.parameters().transfer();
        let th_im = match *transfer {
            DualPorosityTransferParameters::WaterContent {
                theta_r_immobile,
                theta_s_immobile,
                ..
            } => {
                let thr = mobile.residual_water_content() as f32;
                let ths = mobile.saturated_water_content() as f32;
                let qr_im = theta_r_immobile as f32;
                let qs_im = theta_s_immobile as f32;
                let theta = theta_mobile_old[i] as f32;
                let se = (theta - thr) / (ths - thr);
                qr_im + se * (qs_im - qr_im)
            }
            DualPorosityTransferParameters::Head {
                theta_r_immobile,
                theta_s_immobile,
                alpha_immobile,
                n_immobile,
                ..
            } => fq_model_zero(
                heads[i] as f32,
                theta_r_immobile as f32,
                theta_s_immobile as f32,
                alpha_immobile as f32,
                n_immobile as f32,
            ),
        };
        theta_immobile_out[i] = f64::from(th_im);
    }

    Ok(())
}

/// Splits total initial water content proportionally between mobile and immobile domains and
/// inverts mobile pressure head (`subroutine InitW`, `INPUT.FOR:472-504`) when `lInitW == .true.`.
///
/// Reproduces `INPUT.FOR:481-485` verbatim (including Q-5 un-clamped `ThNewIm = ThTotal - ThMobile`),
/// and returns [`HydraulicError::InvalidEvaluationDomain`] if mobile effective saturation `Qe < 0.0`
/// (`INPUT.FOR:488`).
pub fn init_total_water_split(
    materials: &[DualPorosityMaterial],
    material_indices: &[usize],
    total_water: &[f64],
    heads_out: &mut [f64],
    theta_mobile_out: &mut [f64],
    theta_immobile_out: &mut [f64],
) -> Result<(), HydraulicError> {
    validate_materials(materials, None)?;
    let nodes = total_water.len();
    if nodes == 0 {
        return Err(HydraulicError::InvalidMesh {
            name: "total_water",
            reason: "must not be empty",
        });
    }
    validate_node_slice_len("material_indices", material_indices.len(), nodes)?;
    validate_node_slice_len("heads_out", heads_out.len(), nodes)?;
    validate_node_slice_len("theta_mobile_out", theta_mobile_out.len(), nodes)?;
    validate_node_slice_len("theta_immobile_out", theta_immobile_out.len(), nodes)?;
    validate_material_indices(material_indices, materials.len())?;
    validate_finite_slice("total_water", total_water)?;

    for i in 0..nodes {
        let material = &materials[material_indices[i]];
        let mobile = material.parameters().mobile();
        let transfer = material.parameters().transfer();

        let thr = mobile.residual_water_content() as f32;
        let ths = mobile.saturated_water_content() as f32;
        let alfa = mobile.alpha() as f32;
        let n = mobile.n() as f32;
        let qs_im = transfer.theta_s_immobile() as f32;

        let th_total = total_water[i] as f32;
        let th_mobile = th_total * ths / (ths + qs_im);
        let th_immobile = th_total - th_mobile;
        let qe = ((th_mobile - thr) / (ths - thr)).min(1.0_f32);
        if qe < 0.0_f32 {
            return Err(HydraulicError::InvalidEvaluationDomain {
                name: "total_water",
                value: total_water[i],
            });
        }
        let head = fh_model_zero(qe, thr, ths, alfa, n);

        heads_out[i] = f64::from(head);
        theta_mobile_out[i] = f64::from(th_mobile);
        theta_immobile_out[i] = f64::from(th_immobile);
    }

    Ok(())
}

fn validate_materials(
    materials: &[DualPorosityMaterial],
    expected_mode: Option<DualPorosityMode>,
) -> Result<(), HydraulicError> {
    if materials.is_empty() {
        return Err(HydraulicError::InvalidParameter {
            name: "materials",
            reason: "must not be empty",
        });
    }
    for material in materials {
        material.parameters().validate()?;
        if let Some(mode) = expected_mode {
            if material.mode() != mode {
                return Err(HydraulicError::InvalidParameter {
                    name: "dual_porosity_mode",
                    reason: "material transfer mode does not match solver mode",
                });
            }
        }
    }
    Ok(())
}

fn validate_node_slice_len(
    name: &'static str,
    actual: usize,
    expected: usize,
) -> Result<(), HydraulicError> {
    if actual != expected {
        return Err(HydraulicError::InvalidMesh {
            name,
            reason: "length must match node count",
        });
    }
    Ok(())
}

fn validate_material_indices(
    material_indices: &[usize],
    material_count: usize,
) -> Result<(), HydraulicError> {
    if material_indices.iter().any(|&idx| idx >= material_count) {
        return Err(HydraulicError::InvalidMesh {
            name: "material_indices",
            reason: "zero-based index is out of range",
        });
    }
    Ok(())
}

fn validate_finite_slice(name: &'static str, values: &[f64]) -> Result<(), HydraulicError> {
    for &value in values {
        if !value.is_finite() {
            return Err(HydraulicError::InvalidEvaluationDomain { name, value });
        }
    }
    Ok(())
}

fn validate_coordinates(coordinates: &[f64]) -> Result<(), HydraulicError> {
    if coordinates.is_empty() {
        return Err(HydraulicError::InvalidMesh {
            name: "coordinates",
            reason: "must not be empty",
        });
    }
    for &coord in coordinates {
        if !coord.is_finite() {
            return Err(HydraulicError::InvalidMesh {
                name: "coordinates",
                reason: "must be finite",
            });
        }
    }
    for pair in coordinates.windows(2) {
        if pair[1] <= pair[0] {
            return Err(HydraulicError::InvalidMesh {
                name: "coordinates",
                reason: "must be strictly increasing",
            });
        }
    }
    Ok(())
}

fn van_genuchten_h_min(alfa: f64, n: f64) -> f64 {
    -(1.0e300_f64).powf(1.0 / n) / alfa.max(1.0)
}

fn van_genuchten_head_from_qee(qee: f64, alfa: f64, n: f64, m: f64) -> f64 {
    -1.0 / alfa * (qee.powf(-1.0 / m) - 1.0).powf(1.0 / n)
}

/// `FH(0, Qe, Par)` (`MATERIAL.FOR:350-374`).
fn fh_model_zero(qe: f32, qr: f32, qs: f32, alfa: f32, n: f32) -> f32 {
    let qe = f64::from(qe);
    let qr = f64::from(qr);
    let qs = f64::from(qs);
    let alfa = f64::from(alfa);
    let n = f64::from(n);
    let (qm, qa) = (qs, qr);
    let m = 1.0 - 1.0 / n;
    let h_min = van_genuchten_h_min(alfa, n);
    let qee_m = (1.0 + (-alfa * h_min).powf(n)).powf(-m);
    let qee = (qe * (qs - qa) / (qm - qa)).max(qee_m).min(SOURCE_MAX_QEE);
    van_genuchten_head_from_qee(qee, alfa, n, m).max(SOURCE_DRY_HEAD_FLOOR_F64) as f32
}

/// `FK(0, h, Par)` (`MATERIAL.FOR:16-79, 144-148`) with `Ks = amax1(Par(5), 1.e-37)`.
fn fk_model_zero(head: f32, qr: f32, qs: f32, alfa: f32, n: f32, ks_in: f32, b_par: f32) -> f32 {
    let h = f64::from(head);
    let qr = f64::from(qr);
    let qs = f64::from(qs);
    let alfa = f64::from(alfa);
    let n = f64::from(n);
    let ks = f64::from(ks_in.max(SOURCE_VALUE_FLOOR_F32));
    let b_par = f64::from(b_par);
    let (qm, qa, qk, kk) = (qs, qr, qs, ks);
    let m = 1.0 - 1.0 / n;
    let h_min = van_genuchten_h_min(alfa, n);
    let hh = h.max(h_min);
    let qees = ((qs - qa) / (qm - qa)).min(SOURCE_MAX_QEE);
    let qeek = ((qk - qa) / (qm - qa)).min(qees);
    let hs = van_genuchten_head_from_qee(qees, alfa, n, m);
    let hk = van_genuchten_head_from_qee(qeek, alfa, n, m);
    if h < hk {
        let qee = (1.0 + (-alfa * hh).powf(n)).powf(-m);
        let qe = (qm - qa) / (qs - qa) * qee;
        let mut ffq = 1.0 - (1.0 - qee.powf(1.0 / m)).powf(m);
        if ffq <= 0.0 {
            ffq = m * qee.powf(1.0 / m);
        }
        let kr = qe.powf(b_par) * ffq.powf(2.0);
        (ks * kr).max(SOURCE_VALUE_FLOOR_F64) as f32
    } else if h >= hs {
        ks as f32
    } else {
        let kr = (1.0 - kk / ks) / (hs - hk) * (h - hs) + 1.0;
        (ks * kr) as f32
    }
}

/// `FQ(0, h, Par)` (`MATERIAL.FOR:279-310`).
fn fq_model_zero(head: f32, qr: f32, qs: f32, alfa: f32, n: f32) -> f32 {
    let h = f64::from(head);
    let qr = f64::from(qr);
    let qs = f64::from(qs);
    let alfa = f64::from(alfa);
    let n = f64::from(n);
    let (qm, qa) = (qs, qr);
    let m = 1.0 - 1.0 / n;
    let h_min = van_genuchten_h_min(alfa, n);
    let hh = h.max(h_min);
    let qees = ((qs - qa) / (qm - qa)).min(SOURCE_MAX_QEE);
    let hs = van_genuchten_head_from_qee(qees, alfa, n, m);
    if h < hs {
        let qee = (1.0 + (-alfa * hh).powf(n)).powf(-m);
        (qa + (qm - qa) * qee).max(SOURCE_VALUE_FLOOR_F64) as f32
    } else {
        qs as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hydraulics::HydraulicModelSelector;

    fn sample_mobile() -> VanGenuchtenParameters {
        VanGenuchtenParameters::new(0.05, 0.45, 0.02, 1.5, 10.0)
            .unwrap()
            .with_pore_connectivity(0.5)
            .unwrap()
    }

    fn sample_material_wc(omega: f64) -> DualPorosityMaterial {
        let params = DualPorosityParameters::new(
            sample_mobile(),
            DualPorosityTransferParameters::WaterContent {
                theta_r_immobile: 0.02,
                theta_s_immobile: 0.22,
                omega,
            },
        )
        .unwrap();
        DualPorosityMaterial::new(params).unwrap()
    }

    fn sample_material_head(ks_im: f64) -> DualPorosityMaterial {
        let params = DualPorosityParameters::new(
            sample_mobile(),
            DualPorosityTransferParameters::Head {
                theta_r_immobile: 0.02,
                theta_s_immobile: 0.22,
                alpha_immobile: 0.015,
                n_immobile: 1.4,
                ks_immobile: ks_im,
            },
        )
        .unwrap();
        DualPorosityMaterial::new(params).unwrap()
    }

    #[test]
    fn selector_taxonomy_accepts_dual_porosity_and_rejects_durner_and_dual_perm() {
        assert_eq!(DualPorosityMode::from_i_dual_por(0).unwrap(), None);
        assert_eq!(
            DualPorosityMode::from_i_dual_por(1).unwrap(),
            Some(DualPorosityMode::WaterContentTransfer)
        );
        assert_eq!(
            DualPorosityMode::from_i_dual_por(2).unwrap(),
            Some(DualPorosityMode::HeadTransfer)
        );
        assert_eq!(
            DualPorosityMode::from_i_dual_por(3),
            Err(HydraulicError::UnsupportedSelector { selector: 3 })
        );

        let m1 = DualPorosityMode::from_legacy_model(6).unwrap();
        assert_eq!(m1, DualPorosityMode::WaterContentTransfer);
        assert_eq!(m1.to_i_dual_por(), 1);
        assert_eq!(m1.to_legacy_model(), 6);

        let m2 = DualPorosityMode::from_legacy_model(7).unwrap();
        assert_eq!(m2, DualPorosityMode::HeadTransfer);
        assert_eq!(m2.to_i_dual_por(), 2);
        assert_eq!(m2.to_legacy_model(), 7);

        // Durner bimodal (iModel=5) and dual-permeability (iModel=8) are distinct and rejected.
        for rejected in [-1, 0, 1, 2, 3, 4, 5, 8, 9, 10] {
            assert_eq!(
                DualPorosityMode::from_legacy_model(rejected),
                Err(HydraulicError::UnsupportedSelector { selector: rejected })
            );
        }

        // Single-domain HydraulicModelSelector stays iModel=0 only.
        assert_eq!(
            HydraulicModelSelector::from_i32(0).unwrap(),
            HydraulicModelSelector::VanGenuchten
        );
        assert_eq!(
            HydraulicModelSelector::from_i32(6),
            Err(HydraulicError::UnsupportedSelector { selector: 6 })
        );
        assert_eq!(
            HydraulicModelSelector::from_i32(7),
            Err(HydraulicError::UnsupportedSelector { selector: 7 })
        );
    }

    #[test]
    fn parameter_validation_and_par_row_reject_invalid_inputs() {
        let mobile = sample_mobile();

        assert!(matches!(
            DualPorosityParameters::new(
                mobile,
                DualPorosityTransferParameters::WaterContent {
                    theta_r_immobile: f64::NAN,
                    theta_s_immobile: 0.2,
                    omega: 0.1,
                }
            ),
            Err(HydraulicError::NonFiniteParameter {
                name: "theta_r_immobile"
            })
        ));
        assert!(matches!(
            DualPorosityParameters::new(
                mobile,
                DualPorosityTransferParameters::WaterContent {
                    theta_r_immobile: 0.2,
                    theta_s_immobile: 0.2,
                    omega: 0.1,
                }
            ),
            Err(HydraulicError::InvalidParameter {
                name: "immobile_water_content",
                ..
            })
        ));
        assert!(matches!(
            DualPorosityParameters::new(
                mobile,
                DualPorosityTransferParameters::WaterContent {
                    theta_r_immobile: 0.02,
                    theta_s_immobile: 0.2,
                    omega: -1.0e-6,
                }
            ),
            Err(HydraulicError::InvalidParameter { name: "omega", .. })
        ));
        assert!(matches!(
            DualPorosityParameters::new(
                mobile,
                DualPorosityTransferParameters::Head {
                    theta_r_immobile: 0.02,
                    theta_s_immobile: 0.2,
                    alpha_immobile: 0.0,
                    n_immobile: 1.5,
                    ks_immobile: 0.5,
                }
            ),
            Err(HydraulicError::InvalidParameter {
                name: "alpha_immobile",
                ..
            })
        ));
        assert!(matches!(
            DualPorosityParameters::new(
                mobile,
                DualPorosityTransferParameters::Head {
                    theta_r_immobile: 0.02,
                    theta_s_immobile: 0.2,
                    alpha_immobile: 0.02,
                    n_immobile: 1.0,
                    ks_immobile: 0.5,
                }
            ),
            Err(HydraulicError::InvalidParameter {
                name: "n_immobile",
                ..
            })
        ));
        assert!(matches!(
            DualPorosityParameters::new(
                mobile,
                DualPorosityTransferParameters::Head {
                    theta_r_immobile: 0.02,
                    theta_s_immobile: 0.2,
                    alpha_immobile: 0.02,
                    n_immobile: 1.5,
                    ks_immobile: -0.01,
                }
            ),
            Err(HydraulicError::InvalidParameter {
                name: "ks_immobile",
                ..
            })
        ));

        let row_wc = [0.05, 0.45, 0.02, 1.5, 10.0, 0.5, 0.02, 0.22, 0.05];
        let parsed_wc =
            DualPorosityParameters::from_par_row(DualPorosityMode::WaterContentTransfer, &row_wc)
                .unwrap();
        assert_eq!(parsed_wc.mode(), DualPorosityMode::WaterContentTransfer);
        assert!(
            DualPorosityParameters::from_par_row(DualPorosityMode::HeadTransfer, &row_wc).is_err()
        );

        let row_head = [
            0.05, 0.45, 0.02, 1.5, 10.0, 0.5, 0.02, 0.22, 0.015, 1.4, 0.25,
        ];
        let parsed_head =
            DualPorosityParameters::from_par_row(DualPorosityMode::HeadTransfer, &row_head)
                .unwrap();
        assert_eq!(parsed_head.mode(), DualPorosityMode::HeadTransfer);
    }

    #[test]
    fn water_content_transfer_clamps_and_integrates_w_transf() {
        // Node 0: positive transfer clamped by DeltaTh / dt
        // Node 1: negative transfer clamped by DeltaTh / dt
        // Node 2: unclamped positive transfer
        let mat = sample_material_wc(5.0);
        let mats = [mat];
        let mat_idx = [0, 0, 0];
        let coords = [0.0, 1.0, 3.0];
        let th_m_old = [0.40, 0.10, 0.25];
        let th_im_old = [0.04, 0.20, 0.10];
        let heads_new = [-10.0, -500.0, -50.0];
        let dt = 2.0;

        let mut sink_out = [0.0; 3];
        let mut th_im_out = [0.0; 3];
        let out = evaluate_dual_porosity_into(
            DualPorosityMode::WaterContentTransfer,
            &mats,
            &mat_idx,
            &coords,
            &th_m_old,
            &th_im_old,
            &heads_new,
            dt,
            None,
            &mut sink_out,
            &mut th_im_out,
        )
        .unwrap();

        // Exact f32 expectations:
        // Node 0: Se = (0.40-0.05)/0.40 = 0.875; SeIm = (0.04-0.02)/0.20 = 0.10
        //         raw Sink = 5.0 * 0.775 = 3.875 > DeltaTh/2 = ((0.775/0.60)*0.40*0.20)/2
        let se0 = (0.40_f32 - 0.05_f32) / 0.40_f32;
        let se_im0 = (0.04_f32 - 0.02_f32) / 0.20_f32;
        let dth0 = (se0 - se_im0) / (0.40_f32 + 0.20_f32) * 0.40_f32 * 0.20_f32;
        let expected_sink0 = (dth0 / 2.0_f32).min((0.22_f32 - 0.04_f32) / 2.0_f32);
        assert!((sink_out[0] - f64::from(expected_sink0)).abs() < 1.0e-7);

        // Node 1: Se = 0.125; SeIm = 0.90 => negative raw Sink = -3.875
        let se1 = (0.10_f32 - 0.05_f32) / 0.40_f32;
        let se_im1 = (0.20_f32 - 0.02_f32) / 0.20_f32;
        let dth1 = (se1 - se_im1) / (0.40_f32 + 0.20_f32) * 0.40_f32 * 0.20_f32;
        let expected_sink1 = (dth1 / 2.0_f32).max(-((0.45_f32 - 0.10_f32) / 2.0_f32));
        assert!((sink_out[1] - f64::from(expected_sink1)).abs() < 1.0e-7);

        // Node 2: Se = 0.50; SeIm = 0.40 => raw Sink = 0.50 > DeltaTh/2 = (0.10/0.6*0.08)/2
        // Use small omega so node 2 is unclamped in separate check below; here check WTransf trapezoid:
        let expected_w_transf = ((sink_out[0] as f32 + sink_out[1] as f32) / 2.0_f32 * 1.0_f32)
            + ((sink_out[1] as f32 + sink_out[2] as f32) / 2.0_f32 * 2.0_f32);
        assert!((out.w_transf - f64::from(expected_w_transf)).abs() < 1.0e-7);

        // Unclamped check with small omega = 0.01
        let mat_small = sample_material_wc(0.01);
        evaluate_dual_porosity_into(
            DualPorosityMode::WaterContentTransfer,
            &[mat_small],
            &[0],
            &[0.0],
            &[0.25],
            &[0.10],
            &[-50.0],
            1.0,
            None,
            &mut sink_out[..1],
            &mut th_im_out[..1],
        )
        .unwrap();
        let se2 = (0.25_f32 - 0.05_f32) / (0.45_f32 - 0.05_f32);
        let se_im2 = (0.10_f32 - 0.02_f32) / (0.22_f32 - 0.02_f32);
        let expected_unclamped = 0.01_f32 * (se2 - se_im2);
        assert_eq!(sink_out[0], f64::from(expected_unclamped));
        assert_eq!(th_im_out[0], f64::from(0.10_f32 + expected_unclamped));
    }

    #[test]
    fn head_transfer_evaluates_fh_fk_ks_floor_hcrita_shutoff_and_q3() {
        // 1. KsIm = 0.0 exercises the 1e-37 floor in FK.
        let mat_zero_ks = sample_material_head(0.0);
        let mut sink_out = [0.0; 2];
        let mut th_im_out = [0.0; 2];
        evaluate_dual_porosity_into(
            DualPorosityMode::HeadTransfer,
            &[mat_zero_ks],
            &[0, 0],
            &[0.0, 1.0],
            &[0.35, 0.35],
            &[0.06, 0.06],
            &[-5.0, -5.0],
            1.0,
            None,
            &mut sink_out,
            &mut th_im_out,
        )
        .unwrap();
        assert!(sink_out[0] > 0.0);
        assert!(sink_out[0] < 1.0e-30);

        // 2. Dry-atmosphere hCritA shutoff on top node (i == N-1) only.
        let mat_active = sample_material_head(1.0);
        // Set immobile at SeIm such that h_im == -1000.0 approx, and hCritA = -1000.0
        let se_im = (0.08_f32 - 0.02_f32) / 0.20_f32;
        let h_im = fh_model_zero(se_im, 0.02, 0.22, 0.015, 1.4);
        let h_crit = f64::from(h_im);
        let h_new_top = h_crit * 0.9995; // within 0.1% of h_crit
        evaluate_dual_porosity_into(
            DualPorosityMode::HeadTransfer,
            std::slice::from_ref(&mat_active),
            &[0, 0],
            &[0.0, 1.0],
            &[0.30, 0.30],
            &[0.08, 0.08],
            &[h_new_top, h_new_top],
            1.0,
            Some(h_crit),
            &mut sink_out,
            &mut th_im_out,
        )
        .unwrap();
        // Bottom node is NOT shut off; top node IS shut off to 0.0.
        assert!(sink_out[0] != 0.0);
        assert_eq!(sink_out[1], 0.0);
        assert_eq!(th_im_out[1], f64::from(0.08_f32));

        // 3. Q-3: negative iDualPor=2 SinkIm is clamped only by -(ths - th_old)/dt, while
        // ThNewIm is clamped to QrIm.
        let mat_fast = sample_material_head(100.0);
        let mut sink1 = [0.0; 1];
        let mut th_im1 = [0.0; 1];
        evaluate_dual_porosity_into(
            DualPorosityMode::HeadTransfer,
            &[mat_fast],
            &[0],
            &[0.0],
            &[0.10],
            &[0.15],
            &[-100_000.0],
            1.0,
            None,
            &mut sink1,
            &mut th_im1,
        )
        .unwrap();
        assert!(sink1[0] < -(0.15 - 0.02));
        assert_eq!(th_im1[0], f64::from(0.02_f32));
    }

    #[test]
    fn initializers_cover_equilibrium_and_total_water_split() {
        // InitDualPor iDualPor=1
        let mat_wc = sample_material_wc(0.1);
        let mut th_im = [0.0; 2];
        init_dual_por_equilibrium(
            DualPorosityMode::WaterContentTransfer,
            std::slice::from_ref(&mat_wc),
            &[0, 0],
            &[-100.0, -10.0],
            &[0.25, 0.45],
            &mut th_im,
        )
        .unwrap();
        assert!((th_im[0] - 0.12).abs() < 1.0e-7);
        assert!((th_im[1] - 0.22).abs() < 1.0e-7);

        // InitDualPor iDualPor=2 (FQ at saturation and unsaturated head)
        let mat_head = sample_material_head(0.5);
        init_dual_por_equilibrium(
            DualPorosityMode::HeadTransfer,
            std::slice::from_ref(&mat_head),
            &[0, 0],
            &[-100.0, 0.0],
            &[0.25, 0.45],
            &mut th_im,
        )
        .unwrap();
        let expected_unsat = fq_model_zero(-100.0, 0.02, 0.22, 0.015, 1.4);
        assert_eq!(th_im[0], f64::from(expected_unsat));
        assert_eq!(th_im[1], f64::from(0.22_f32));

        // InitW proportional split (including Q-5 unclamped ThNewIm when total_water > Qs + QsIm)
        let mut heads = [0.0; 2];
        let mut th_m = [0.0; 2];
        init_total_water_split(
            &[mat_wc, mat_head],
            &[0, 1],
            &[0.335, 0.80],
            &mut heads,
            &mut th_m,
            &mut th_im,
        )
        .unwrap();
        // Split formula: total_water * ths / (ths + qs_im)
        let exp_m0 = 0.335_f32 * 0.45_f32 / (0.45_f32 + 0.22_f32);
        let exp_im0 = 0.335_f32 - exp_m0;
        assert_eq!(th_m[0], f64::from(exp_m0));
        assert_eq!(th_im[0], f64::from(exp_im0));
        assert!(heads[0] < 0.0);
        // Q-5: total_water = 0.80 gives th_im > QsIm (0.22) without clamping, Qe capped at 1 -> FH(0, 1.0, Par)
        assert!(th_im[1] > 0.22);
        assert_eq!(
            heads[1],
            f64::from(fh_model_zero(1.0, 0.05, 0.45, 0.02, 1.5))
        );

        // InitW rejects mobile Qe < 0.0
        let err = init_total_water_split(
            &[sample_material_wc(0.1)],
            &[0],
            &[0.01],
            &mut heads[..1],
            &mut th_m[..1],
            &mut th_im[..1],
        )
        .unwrap_err();
        assert_eq!(
            err,
            HydraulicError::InvalidEvaluationDomain {
                name: "total_water",
                value: 0.01,
            }
        );
    }

    #[test]
    fn material_delegates_hydraulic_model_and_rejects_mode_mismatch() {
        let mat_wc = sample_material_wc(0.1);
        let mat_head = sample_material_head(0.2);

        let eval_dp = mat_wc.evaluate(-50.0).unwrap();
        let eval_vg = mat_wc.mobile_model().evaluate(-50.0).unwrap();
        assert_eq!(eval_dp, eval_vg);
        assert_eq!(
            mat_wc.derivatives(-50.0).unwrap(),
            mat_wc.mobile_model().derivatives(-50.0).unwrap()
        );
        assert_eq!(mat_wc.dual_porosity_parameters(), Some(mat_wc.parameters()));
        assert_eq!(mat_wc.hysteresis_parameters(), None);
        assert_eq!(mat_wc.mobile_model().dual_porosity_parameters(), None);

        let mut sink = [0.0; 1];
        let mut th_im = [0.0; 1];
        let err = evaluate_dual_porosity_into(
            DualPorosityMode::WaterContentTransfer,
            &[mat_head],
            &[0],
            &[0.0],
            &[0.2],
            &[0.1],
            &[-10.0],
            1.0,
            None,
            &mut sink,
            &mut th_im,
        )
        .unwrap_err();
        assert!(matches!(
            err,
            HydraulicError::InvalidParameter {
                name: "dual_porosity_mode",
                ..
            }
        ));
    }
}

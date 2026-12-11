mod boundary;
mod dual_porosity;
mod geometry;
mod hysteresis;
mod linear;
mod stencil;
mod table;
mod types;
mod van_genuchten;

pub use boundary::{transform_boundary_row, BoundaryCondition, BoundaryRow, BoundaryRowLocation};
pub use dual_porosity::{
    evaluate_dual_porosity_into, init_dual_por_equilibrium, init_total_water_split,
    DualPorosityMaterial, DualPorosityMode, DualPorosityParameters, DualPorosityStepOutput,
    DualPorosityTransferParameters,
};
pub use geometry::{
    adjacent_distance, arithmetic_face_conductivity, boundary_half_cell_width,
    geometric_face_conductivity, gravity_metric, layer_metrics, nodal_control_volume_width,
    Boundary, LayerMetric,
};
pub use hysteresis::{
    commit_lenhard_node, evaluate_kool_parker_node, evaluate_lenhard_node, hyster_ini_node,
    source_h_sat, update_kool_parker_node, update_kool_parker_reversals, HysteresisMode,
    HysteresisState, HystereticVanGenuchtenModel, HystereticVanGenuchtenParameters, InitialBranch,
    KoolParkerState, LenhardNodeOutcome, LenhardNodeState, LenhardState,
};
pub use linear::{solve_tridiagonal_in_place, PivotDiagnostics, TridiagonalError};
pub(crate) use stencil::ResetRowInput;
pub use stencil::{assemble_reset_stencil, FaceAveraging, ResetRow, ResetStencilInput};
pub use types::{Evaluation, HydraulicDerivatives, Mesh1D, VanGenuchtenParameters};
use van_genuchten::evaluate_model_zero;

use crate::HydraulicError;

/// Hydraulic families recognized by the public selector boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HydraulicModelSelector {
    VanGenuchten,
}

impl HydraulicModelSelector {
    pub fn from_i32(selector: i32) -> Result<Self, HydraulicError> {
        match selector {
            0 => Ok(Self::VanGenuchten),
            selector => Err(HydraulicError::UnsupportedSelector { selector }),
        }
    }
}

/// Value and derivative contract shared by hydraulic families.
pub trait HydraulicModel: Send + Sync {
    fn theta(&self, head: f64) -> Result<f64, HydraulicError> {
        Ok(self.evaluate(head)?.theta)
    }
    fn conductivity(&self, head: f64) -> Result<f64, HydraulicError> {
        Ok(self.evaluate(head)?.conductivity)
    }
    fn capacity(&self, head: f64) -> Result<f64, HydraulicError> {
        Ok(self.evaluate(head)?.capacity)
    }
    fn evaluate(&self, head: f64) -> Result<Evaluation, HydraulicError>;
    fn derivatives(&self, head: f64) -> Result<HydraulicDerivatives, HydraulicError>;
    fn hysteresis_parameters(&self) -> Option<&HystereticVanGenuchtenParameters> {
        None
    }
    fn dual_porosity_parameters(&self) -> Option<&DualPorosityParameters> {
        None
    }
}

/// Validated analytic `iModel=0` van Genuchten contract.
#[derive(Clone, Debug, PartialEq)]
pub struct VanGenuchtenModel {
    parameters: VanGenuchtenParameters,
}

impl VanGenuchtenModel {
    pub fn new(parameters: VanGenuchtenParameters) -> Result<Self, HydraulicError> {
        parameters.validate()?;
        Ok(Self { parameters })
    }

    pub fn parameters(&self) -> &VanGenuchtenParameters {
        &self.parameters
    }
}

impl HydraulicModel for VanGenuchtenModel {
    fn evaluate(&self, head: f64) -> Result<Evaluation, HydraulicError> {
        let evaluation = evaluate_model_zero(&self.parameters, head)?;
        Ok(Evaluation {
            theta: evaluation.theta,
            conductivity: evaluation.conductivity,
            capacity: evaluation.capacity,
        })
    }

    fn derivatives(&self, head: f64) -> Result<HydraulicDerivatives, HydraulicError> {
        Ok(evaluate_model_zero(&self.parameters, head)?.derivatives)
    }
}

impl VanGenuchtenModel {
    /// Invert model-0 theta; endpoint `Qr` uses the finite source-style dry floor.
    pub fn head(&self, theta: f64) -> Result<f64, HydraulicError> {
        van_genuchten::inverse_head(&self.parameters, theta)
    }
}

pub use table::{HydraulicTables, UnitSymbol};

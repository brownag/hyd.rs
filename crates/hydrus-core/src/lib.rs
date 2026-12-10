//! Filesystem-free numerical contracts for HYDRUS hydraulic models.
//!
//! Solute transport defaults to [`SoluteBackend::FortranCompatible`] based on all-mode
//! parity verification against the pinned Fortran reference (see `planning/master/SOLUTE_FORTRAN_PARITY_18.md`).
//! The [`SoluteBackend::FiniteVolumeBackwardEuler`] backend remains explicitly selectable.

pub mod atmospheric;
pub mod deck;
pub mod error;
pub mod forcing;
pub mod heat;
pub mod hydraulics;
pub mod lower_boundary;
pub mod meteo;
pub mod root_uptake;
pub mod solute;
mod solute_fortran_compat;
mod water_solver;
mod water_state;

pub use atmospheric::{advance_atmospheric_step, AtmosphericState, UpperBoundaryMode};
pub use deck::{
    parse_atmosph_in, parse_case_decks, parse_profile_dat, parse_selector_in, AtmosphDeck,
    AtmosphParseOptions, AtmosphRow, CaseDeckTexts, DeckError, ParsedCaseDeck, ProfileDeck,
    ProfileParseOptions, SelectorDeck, SelectorFlow, SelectorHeat, SelectorMaterials,
    SelectorPhysics, SelectorRoot, SelectorSink, SelectorTime,
};
pub use error::{HydraulicError, SoluteConfigError, WaterStepError};
pub use forcing::{AtmosphericRates, ForcingEvent, ForcingSchedule, ForcingUnits};
pub use hydraulics::{
    Evaluation, HydraulicDerivatives, HydraulicModel, HydraulicModelSelector, HydraulicTables,
    Mesh1D, UnitSymbol, VanGenuchtenModel, VanGenuchtenParameters,
};
pub use lower_boundary::{LowerBoundaryMode, UnsupportedLowerBoundaryMode};
pub use meteo::{
    aero_res, calculate_net_radiation, cloudiness_factor, dew_point_vapor_pressure, evapor,
    extraterrestrial_radiation, meteo_out_row, net_longwave, net_radiation, net_shortwave,
    parse_latitude_deg_min, rad_long_net1, saturation_vapor_pressure, soil_surface_resistance,
    surface_albedo, update_energy, AtmosphericRecord, CloudinessResult, EnergyMeteo, EvaporInput,
    EvaporOutput, ExtraterrestrialRadiation, MetForcing, MetForcingError, MeteoError, MeteoOutRow,
    NetRadiation, RadiationDailyInput, RadiationMode, RadiationParams, RelativeHumidityMode,
    SunshineMode, UpdateEnergyInput,
};
pub use root_uptake::{feddes_reduction, RootUptakeInput, RootUptakeModel};
pub use solute::{
    advance_solute_step, DeferredSoluteFeature, EquilibriumSorption, KineticSorption,
    SoluteAccounting, SoluteBackend, SoluteBoundaries, SoluteBoundaryMode, SoluteConfig,
    SoluteEndpoint, SoluteSpecies, SoluteState, SoluteStepError, SoluteTransportInput, SoluteUnits,
    SoluteWorkspace,
};
pub use solute_fortran_compat::compat_runner::{run_compat_deck, CompatRunOutputs};
pub use water_solver::{
    advance_water_step, UpperBoundary, WaterBalance, WaterProductConfig, WaterStepInput,
    WaterStepPolicy, WaterStepReport,
};
pub use water_state::{AcceptedWaterSnapshot, WaterAccounting, WaterState, WaterWorkspace};

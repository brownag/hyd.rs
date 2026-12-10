//! Surface energy balance terms (`lEnBal`) ported from HYDRUS `TIME.FOR:913-1218` and `TEMPER.FOR:310-320`.
//!
//! # Provenance and precision (ADR 0010)
//!
//! Every function evaluates in `f32`, in source operation order, with the source's unit conversions
//! (`xConv`, `tConv`, `rConv`) written out literally. No constant is folded or reordered. `SC` is the
//! radiation module's `SOLAR_CONSTANT` (118.08, `TIME.FOR:677`).
//!
//! # Scope
//!
//! `evapor` ports the `lMetDaily=f` selection with `iRadiation=1`, `iSunSh=0`, `iMetHour=0` and `tPeriod=0`.
//! Other selectors return the typed `EnergyBalance*Unsupported` errors. The albedo, soil surface
//! resistance and `AeroRes` branches are all ported, including the no-wind branch.
//!
//! # Known, harmless differences from the source
//!
//! - `extraterrestrial_radiation` (`meteo/radiation.rs`) clamps the `acos` argument to `[-1, 1]`; the source does not.
//! - `cloudiness_factor` guards `nn > 0` before dividing by it; the source divides unguarded.
//! - Both reused functions return `Result` and reject non-finite or negative inputs.
//!
//! # SD-007
//!
//! `Evapor` passes the model time `t` (in model time units) into the day number without converting to days
//! (`TIME.FOR:981`). This port reproduces that, see `docs/FORTRAN_SOURCE_DEFECTS.md`.

use super::radiation::{cloudiness_factor, extraterrestrial_radiation, PI, SOLAR_CONSTANT};
use super::{MeteoError, RadiationParams, SunshineMode};

/// Unit conversion `[MJ/m2/d]` to `[W/m2]` (`TIME.FOR:1031`, `:1202`).
fn r_conv() -> f32 {
    1000000. / 86400.
}

/// Volumetric latent heat of vaporization of water [J/m3] (`TEMPER.FOR:310-320`, `xLatent`).
fn x_latent_f32(temp: f32) -> f32 {
    let row = (1. - 7.37e-6 * (temp - 4.).powi(2) + 3.79e-8 * (temp - 4.).powi(3)) * 1000.;
    let x_lw = 2.501e+06 - 2369.2 * temp;
    row * x_lw
}

/// Net longwave radiation [MJ/m2/d] (`RadLongNet1`, `TIME.FOR:1068-1082`).
pub fn rad_long_net1(
    temp_a: f32,
    rh_mean: f32,
    cover: f32,
    theta_t: f32,
    t_kelv_a: f32,
    t_kelv_s: f32,
) -> f32 {
    let sigma = 4.899e-09_f32;
    let es = 0.6108 * ((17.27 * temp_a) / (temp_a + 237.3)).exp();
    let ea = rh_mean / 100. * es;
    let epsi = 1.24 * (ea / t_kelv_a).powf(1. / 7.);
    let epsi_a = ((1. - 0.84 * cover) * epsi + 0.84 * cover).clamp(0., 1.);
    let epsi_s = (0.9 + 0.18 * theta_t).min(1.);
    let rlu = epsi_s * sigma * t_kelv_s.powi(4);
    let rld = epsi_a * sigma * t_kelv_a.powi(4);
    rld - rlu
}

/// Surface albedo of van Bavel and Hillel (1976) (`Evapor`, `TIME.FOR:1040-1043`).
pub fn surface_albedo(theta_t: f32) -> f32 {
    let mut albedo = 0.25;
    if theta_t > 0.25 {
        albedo = 0.1;
    }
    if theta_t > 0.1 && theta_t <= 0.25 {
        albedo = 0.35 - theta_t;
    }
    albedo
}

/// Soil surface resistance [s/m] of van de Griend and Owe (1994) (`Evapor`, `TIME.FOR:1054-1055`).
pub fn soil_surface_resistance(theta_t: f32) -> f32 {
    let mut r_s = 10.0_f32;
    if theta_t < 0.15 {
        r_s = 10.0 * (35.63 * (0.15 - theta_t)).exp();
    }
    r_s
}

/// Aerodynamic resistance to vapor flow [s/m] of Camillo and Gurney (1986) (`AeroRes`, `TIME.FOR:1088-1159`).
///
/// Neutral, stability-iterated (six passes, with the `rvMin`/`rvMax` early exits) and no-wind branches.
/// `temp_height` and `wind_height` are in cm.
pub fn aero_res(
    temp_height: f32,
    wind_height: f32,
    wind: f32,
    t_kelv_s: f32,
    t_kelv_a: f32,
    ca: f32,
    g: f32,
) -> f32 {
    let r_k = 0.41_f32;
    let zm = 0.001_f32;
    let zh = zm;
    let dl = 0.0_f32;
    let t_height = temp_height / 100.;
    let w_height = wind_height / 100.;

    if wind > 0. {
        if (t_kelv_s - t_kelv_a).abs() < 0.01 {
            // The atmosphere is neutral.
            return 1. / wind / r_k / r_k
                * ((t_height - dl) / zh).ln()
                * ((w_height - dl) / zm).ln();
        }
        let mut psim = 0.0_f32;
        let mut psih = 0.0_f32;
        let mut r_v = 0.0_f32;
        let mut rv_min = 0.0_f32;
        let mut rv_max = 0.0_f32;
        for i in 1..=6 {
            let uu = wind * r_k / (((w_height - dl + zm) / zm).ln() + psim);
            r_v = 1. / uu / r_k * (((t_height - dl + zh) / zh).ln() + psih);
            if i == 1 {
                rv_min = 0.1 * r_v;
                rv_max = 10.0 * r_v;
            } else if r_v > rv_max {
                return rv_max;
            } else if r_v < rv_min {
                return rv_min;
            }
            // Monin-Obukhov scaling length
            let mo = -ca * t_kelv_a * uu * uu * uu / r_k / g / (ca * (t_kelv_s - t_kelv_a) / r_v);
            let zeta = (t_height - dl) / mo;
            if zeta < 0. {
                // unstable
                let xx = (0.0_f32.max(1. - 16. * zeta)).powf(0.25);
                psih = -2. * ((1. + xx * xx) / 2.).ln();
                psim = -2. * ((1. + xx) / 2.).ln() - ((1. + xx * xx) / 2.).ln() + 2. * xx.atan()
                    - PI / 2.;
            } else if zeta > 0. {
                // stable
                if zeta < 1. {
                    psih = 5. * zeta;
                    psim = psih;
                } else {
                    psih = 5.;
                    psim = psih;
                }
            }
        }
        r_v
    } else {
        // no wind
        let diff0 = 2.12e-5_f32;
        let diff_t = diff0 * (t_kelv_a / 273.15).powi(2);
        t_height / diff_t
    }
}

/// Inputs of `Evapor` (argument list at `HYDRUS.FOR:408-413`, `TIME.FOR:913-921`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EvaporInput {
    /// Model time `t` in model time units (double precision in the source).
    pub t: f64,
    /// Surface soil temperature `TempS` [C].
    pub temp_s: f32,
    /// Maximum air temperature `TMaxA` [C] (interpolated).
    pub t_max_a: f32,
    /// Minimum air temperature `TMinA` [C] (interpolated).
    pub t_min_a: f32,
    /// Solar radiation `Rad` [MJ/m2/d] (interpolated).
    pub rad: f32,
    /// Surface pressure head `hTop` [L].
    pub h_top: f32,
    /// Air temperature measurement height `TempHeight` [cm].
    pub temp_height: f32,
    /// Wind speed measurement height `WindHeight` [cm].
    pub wind_height: f32,
    /// Wind speed `Wind` [m/s] (interpolated).
    pub wind: f32,
    /// Relative humidity `RHMean` [%] (interpolated).
    pub rh_mean: f32,
    /// Signed precipitation `Prec` as the source passes it (`rTop=-Prec+Evap1`).
    pub prec: f32,
    /// Heat record period `tPeriod`; only `0` is supported.
    pub t_period: f32,
    /// Latitude `Latitude` in `deg.min` form.
    pub latitude: f32,
    /// Sunshine hours `SunHours` [h] (interpolated).
    pub sun_hours: f32,
    /// Surface water content `ThetaT` [-].
    pub theta_t: f32,
    /// Length unit conversion `xConv` (model length per m).
    pub x_conv: f32,
    /// Time unit conversion `tConv` (seconds to model time).
    pub t_conv: f32,
    /// `iRadiation`; only `1` is supported.
    pub i_radiation: i32,
    /// `iSunSh`; only `0` is supported.
    pub i_sun_sh: i32,
    /// `iMetHour`; only `0` is supported.
    pub i_met_hour: i32,
    /// `lMetDaily`; only `false` is supported.
    pub l_met_daily: bool,
    /// Meteo.in radiation parameters (`ShortWaveRadA/B`, `LongWaveRadA/B`).
    pub params: RadiationParams,
}

/// Outputs of `Evapor`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EvaporOutput {
    /// Net shortwave radiation `Rns` [MJ/m2/d].
    pub rns: f32,
    /// Net longwave radiation `Rnl` [MJ/m2/d].
    pub rnl: f32,
    /// Net radiation `Rn` [MJ/m2/d].
    pub rn: f32,
    /// Sensible heat flux `SensFlux` [W/m2].
    pub sens_flux: f32,
    /// Evaporation flux `Evap` [kg/s/m2].
    pub evap: f32,
    /// Mass latent heat of vaporization `Lat` [J/kg].
    pub lat: f32,
    /// Aerodynamic resistance to heat flow `r_H` [s/m].
    pub r_h: f32,
    /// Latent heat constant `Const` in model units.
    pub const_: f32,
    /// Top water flux `rTop` [L/T], positive outward.
    pub r_top: f32,
    /// Soil heat flux `HeatFlux` (`HeatFl`) in model units, negative into the profile.
    pub heat_fl: f32,
    /// Air temperature `TempA` [C] (`TMean` for `tPeriod=0`).
    pub temp_a: f32,
}

/// Surface energy balance (`Evapor`, `TIME.FOR:913-1062`), `lMetDaily=f` selection.
pub fn evapor(input: &EvaporInput) -> Result<EvaporOutput, MeteoError> {
    if input.l_met_daily {
        return Err(MeteoError::EnergyBalanceDailyMeteoUnsupported);
    }
    if input.t_period > 0. {
        return Err(
            MeteoError::EnergyBalanceSinusoidalAirTemperatureUnsupported {
                t_period: input.t_period,
            },
        );
    }
    if input.i_radiation != 1 {
        return Err(MeteoError::EnergyBalanceRadiationUnsupported {
            i_radiation: input.i_radiation,
        });
    }
    if input.i_sun_sh != 0 {
        return Err(MeteoError::EnergyBalanceSunshineUnsupported {
            i_sun_sh: input.i_sun_sh,
        });
    }
    if input.i_met_hour != 0 {
        return Err(MeteoError::EnergyBalanceHourlyRadiationUnsupported {
            i_met_hour: input.i_met_hour,
        });
    }

    let g = 9.81_f32;
    let x_mol = 0.018015_f32;
    let r = 8.314_f32;
    let ca = 1200.0_f32;
    let x_conv = input.x_conv;
    let t_conv = input.t_conv;
    let temp_s = input.temp_s;

    // Hourly variations of atmospheric temperature (tPeriod=0: TempA=TMean).
    let t_mean = (input.t_max_a + input.t_min_a) / 2.;
    let temp_a = t_mean;
    let t_kelv_s = temp_s + 273.15;
    let t_kelv_a = temp_a + 273.15;
    let rovs_a = 0.001 * (31.3716 - 6014.79 / t_kelv_a - 0.00792495 * t_kelv_a).exp() / t_kelv_a;
    let rh_mean = input.rh_mean;
    let roa = rh_mean / 100. * rovs_a;

    // Net shortwave radiation (Cloud cover fraction to calculate Rnl).
    // SD-007: the day number takes the model time as is, without the conversion to days.
    let day_no = (input.t as f32) % 365.;
    let ext = extraterrestrial_radiation(input.latitude, day_no)?;
    let cloud = cloudiness_factor(
        SunshineMode::SunshineHours,
        input.sun_hours,
        ext.omega,
        &input.params,
    )?;
    // iRadiation=1 and iMetHour=0: hourly distribution of the daily radiation.
    let tt = input.rad / ext.ra;
    let hour_no = 24. * (day_no % 1.);
    let sine = ext.xx + ext.yy * (2. * PI / 24. * (hour_no - 12.)).cos();
    let rad_h = (SOLAR_CONSTANT * tt * sine).max(0.);

    let albedo = surface_albedo(input.theta_t);
    let rns = (1. - albedo) * rad_h;
    let rnl = rad_long_net1(
        temp_a,
        rh_mean,
        cloud.cover,
        input.theta_t,
        t_kelv_a,
        t_kelv_s,
    );
    let rn = rns + rnl;

    // Aerodynamic resistance to vapor flow.
    let r_v = aero_res(
        input.temp_height,
        input.wind_height,
        input.wind,
        t_kelv_s,
        t_kelv_a,
        ca,
        g,
    );
    let r_s = soil_surface_resistance(input.theta_t);

    // Aerodynamic resistances to heat transfer.
    let r_h = r_v;
    if !(r_h.is_finite() && r_h > 0.) {
        return Err(MeteoError::EnergyBalanceAerodynamicResistanceInvalid { r_h });
    }
    let sens_flux = ca * (temp_s - temp_a) / r_h;

    let h = input.h_top / x_conv;
    let hr = (h * x_mol * g / r / t_kelv_s).exp();
    let rovs_s = 0.001 * (31.3716 - 6014.79 / t_kelv_s - 0.00792495 * t_kelv_s).exp() / t_kelv_s;
    let rov = rovs_s * hr;
    let evap = (0.0_f32).max((rov - roa) / (r_v + r_s));
    let row = (1. - 7.37e-6 * (temp_s - 4.).powi(2) + 3.79e-8 * (temp_s - 4.).powi(3)) * 1000.;
    let lat = x_latent_f32(temp_a) / row;

    // Conversion from [MJ/m2/d] to [J/m2/s,W/m2]
    let r_conv = r_conv();
    let heat_flux = rn * r_conv - sens_flux - lat * evap;

    // Conversion to HYDRUS units
    let evap1 = evap / row * x_conv / t_conv;
    let const_ = lat * row / x_conv * t_conv / t_conv / t_conv / t_conv;
    let r_top = -input.prec + evap1;

    // Unit conversion from W/m2 [kg/s3] to [kg/T3]
    let heat_fl = -heat_flux / t_conv / t_conv / t_conv;

    Ok(EvaporOutput {
        rns,
        rnl,
        rn,
        sens_flux,
        evap,
        lat,
        r_h,
        const_,
        r_top,
        heat_fl,
        temp_a,
    })
}

/// Inputs of `UpdateEnergy` that are not mutated (`TIME.FOR:1166-1218`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UpdateEnergyInput {
    /// Water flux at the surface `vTop` as left by `WatFlow` [L/T] (positive outward).
    pub v_top: f32,
    /// Potential top flux `rTop` from `Evapor` [L/T].
    pub r_top: f32,
    /// Surface soil temperature `TempS` [C].
    pub temp_s: f32,
    /// Net radiation `Rn` [MJ/m2/d].
    pub rn: f32,
    /// Mass latent heat of vaporization `Lat` [J/kg].
    pub lat: f32,
    /// Length unit conversion `xConv`.
    pub x_conv: f32,
    /// Time unit conversion `tConv`.
    pub t_conv: f32,
    /// `Const` from `Evapor`.
    pub const_: f32,
    /// Aerodynamic resistance to heat flow `r_h` [s/m].
    pub r_h: f32,
    /// Distance between the first and second nodes `dz` [L].
    pub dz: f32,
    /// Thermal conductivity of the soil surface `rLamb` in model units.
    pub r_lamb: f32,
}

/// Adjusts evaporation and heat flux for the difference between potential and actual evaporation
/// (`UpdateEnergy`, `TIME.FOR:1166-1218`). Mutates `evap`, `sens_flux` and `heat_fl` and returns `Balance`
/// [MJ/m2/d]. The `write(43,...)` is not ported; see [`meteo_out_row`].
pub fn update_energy(
    input: &UpdateEnergyInput,
    evap: &mut f32,
    sens_flux: &mut f32,
    heat_fl: &mut f32,
) -> f32 {
    let t_conv = input.t_conv;
    let x_conv = input.x_conv;
    let v_top = input.v_top;
    let r_top = input.r_top;
    if r_top > 0. && r_top > v_top {
        let row = (1. - 7.37e-6 * (input.temp_s - 4.).powi(2)
            + 3.79e-8 * (input.temp_s - 4.).powi(3))
            * 1000.;
        let mut delta_e = (r_top - (0.0_f32).max(v_top)) * input.const_; // [kg/T3]
        delta_e = delta_e * t_conv * t_conv * t_conv; // to [kg/s3]
        if delta_e > 0. && v_top.abs() > 0. {
            let ca = 1200.0_f32;
            let cw = 4180000.0_f32;
            let r_lamb = input.r_lamb / x_conv * t_conv * t_conv * t_conv; // to [kg/m/s3/K]
            let delta_t = delta_e
                / (ca / input.r_h + r_lamb / (input.dz / x_conv) - cw * (v_top * t_conv / x_conv));
            let delta_sens = ca * delta_t / input.r_h;
            *sens_flux += delta_sens;
            *heat_fl -= (delta_e - delta_sens) / t_conv / t_conv / t_conv;
            *evap -= (r_top - (0.0_f32).max(v_top)) / x_conv * t_conv * row;
        }
    }

    // Conversion from [J/m2/s,W/m2] to [MJ/m2/d]
    let r_conv = r_conv();
    input.rn - *sens_flux / r_conv - input.lat * *evap / r_conv
        + *heat_fl / r_conv * t_conv * t_conv * t_conv
}

/// One `METEO.OUT` row (format 110, `TIME.FOR:1210-1211`), in the column order of the source `write(43,110)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeteoOutRow {
    /// Model time `t`.
    pub t: f64,
    /// `Rns` [MJ/m2/d].
    pub rns: f32,
    /// `Rnl` [MJ/m2/d].
    pub rnl: f32,
    /// `Rn` [MJ/m2/d].
    pub rn: f32,
    /// `SensFlux/rConv` [MJ/m2/d].
    pub sens_flux: f32,
    /// `Lat*Evap/rConv` [MJ/m2/d].
    pub lat_evap: f32,
    /// `HeatFl/rConv*tConv**3` [MJ/m2/d].
    pub heat_fl: f32,
    /// `Balance` [MJ/m2/d].
    pub balance: f32,
}

/// Builds the `METEO.OUT` row from the post-`UpdateEnergy` state (`TIME.FOR:1210-1211`).
#[allow(clippy::too_many_arguments)]
pub fn meteo_out_row(
    t: f64,
    rns: f32,
    rnl: f32,
    rn: f32,
    sens_flux: f32,
    lat: f32,
    evap: f32,
    heat_fl: f32,
    t_conv: f32,
    balance: f32,
) -> MeteoOutRow {
    let r_conv = r_conv();
    MeteoOutRow {
        t,
        rns,
        rnl,
        rn,
        sens_flux: sens_flux / r_conv,
        lat_evap: lat * evap / r_conv,
        heat_fl: heat_fl / r_conv * t_conv * t_conv * t_conv,
        balance,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values below come from `.development/34.3.1/expected.py` (untracked): an independent numpy
    // float32 evaluation of the Fortran source (TIME.FOR) step by step, not a copy of this module.
    // Comparison is relative (1e-4) because libm `exp`/`ln` may differ from numpy by an ulp and the
    // `AeroRes` loop feeds back.

    fn close(actual: f32, expected: f32, rel: f32) {
        let tol = rel * expected.abs().max(1e-30);
        assert!(
            (actual - expected).abs() <= tol,
            "actual {actual} expected {expected}"
        );
    }

    const T_CONV: f32 = 1.0 / 3600.0;

    fn input(t: f64, temp_s: f32, h_top: f32, theta_t: f32) -> EvaporInput {
        EvaporInput {
            t,
            temp_s,
            t_max_a: 18.0,
            t_min_a: 8.0,
            rad: 15.0,
            h_top,
            temp_height: 200.0,
            wind_height: 200.0,
            wind: 2.0,
            rh_mean: 60.0,
            prec: 0.0,
            t_period: 0.0,
            latitude: 45.30,
            sun_hours: 8.0,
            theta_t,
            x_conv: 100.0,
            t_conv: T_CONV,
            i_radiation: 1,
            i_sun_sh: 0,
            i_met_hour: 0,
            l_met_daily: false,
            params: RadiationParams::default(),
        }
    }

    #[test]
    fn rad_long_net1_matches_hand_value() {
        // expected.py rad_long_net1(TempA=13, RH=60, Cover=0.3, Th=0.2, TkA=286.15, TkS=283.15).
        close(
            rad_long_net1(13.0, 60.0, 0.3, 0.2, 286.15, 283.15),
            -7.824_339,
            1e-4,
        );
    }

    #[test]
    fn albedo_ranges() {
        // TIME.FOR:1040-1043 evaluated by hand: dry 0.25, middle 0.35-theta, wet 0.1; boundaries 0.1 and 0.25
        // belong to the lower range.
        assert_eq!(surface_albedo(0.05), 0.25);
        assert_eq!(surface_albedo(0.1), 0.25);
        assert_eq!(surface_albedo(0.2), 0.35 - 0.2);
        assert_eq!(surface_albedo(0.25), 0.35 - 0.25);
        assert_eq!(surface_albedo(0.3), 0.1);
    }

    #[test]
    fn soil_surface_resistance_ranges() {
        // expected.py: 10*exp(35.63*(0.15-theta)) for theta=0, 0.05, 0.1; 10 at and above 0.15.
        close(soil_surface_resistance(0.0), 2094.5322, 1e-4);
        close(soil_surface_resistance(0.05), 352.68857, 1e-4);
        close(soil_surface_resistance(0.1), 59.387592, 1e-4);
        assert_eq!(soil_surface_resistance(0.15), 10.0);
        assert_eq!(soil_surface_resistance(0.3), 10.0);
    }

    #[test]
    fn aero_res_branches() {
        // expected.py aero(): THeight=WHeight=2 m, Wind=2 m/s, TkA=286.15.
        // stable (TkS=283.15), unstable (TkS=298.15), neutral (|TkS-TkA|<0.01), no wind (TkS=298.15).
        close(
            aero_res(200., 200., 2., 283.15, 286.15, 1200., 9.81),
            311.244_6,
            1e-4,
        );
        close(
            aero_res(200., 200., 2., 298.15, 286.15, 1200., 9.81),
            100.843_11,
            1e-4,
        );
        close(
            aero_res(200., 200., 2., 286.155, 286.15, 1200., 9.81),
            171.843_3,
            1e-4,
        );
        close(
            aero_res(200., 200., 0., 298.15, 286.15, 1200., 9.81),
            85_962.5,
            1e-4,
        );
    }

    // State A: stable atmosphere (TempS 10 < TempA 13), dry surface. State B: unstable (TempS 25), wet surface.
    // t=2400.5 gives DayNo=210.5 (SD-007) and HourNo=12 (noon, so RadH>0). Values from expected.py evapor().
    #[test]
    fn evapor_stable_dry_state() {
        let o = evapor(&input(2400.5, 10.0, -15000.0, 0.05)).unwrap();
        close(o.rns, 30.632_923, 1e-4);
        close(o.rnl, -5.037_949_6, 1e-4);
        close(o.rn, 25.594_975, 1e-4);
        close(o.sens_flux, -11.566_465, 1e-4);
        close(o.evap, 3.738_215_6e-6, 1e-4);
        close(o.lat, 2_469_429.0, 1e-4);
        close(o.r_h, 311.244_6, 1e-4);
        close(o.const_, 3.199_557e14, 1e-4);
        close(o.r_top, 0.001_346_103_7, 1e-4);
        close(o.heat_fl, -1.393_023_7e13, 1e-4);
        assert_eq!(o.temp_a, 13.0);
    }

    #[test]
    fn evapor_unstable_wet_state() {
        let o = evapor(&input(2400.5, 25.0, -10.0, 0.3)).unwrap();
        close(o.rns, 36.759_506, 1e-4);
        close(o.rnl, -13.344_811, 1e-4);
        close(o.rn, 23.414_696, 1e-4);
        close(o.sens_flux, 142.796_06, 1e-4);
        close(o.evap, 1.465_685_5e-4, 1e-4);
        close(o.lat, 2_475_972.4, 1e-4);
        close(o.r_h, 100.843_11, 1e-4);
        close(o.const_, 3.199_557e14, 1e-4);
        close(o.r_top, 0.052_918_095, 1e-4);
        close(o.heat_fl, 1.094_980_5e13, 1e-4);
    }

    #[test]
    fn evapor_rejects_zero_aerodynamic_resistance() {
        // Neutral branch (TempS = TempA = 13) with both heights at the 0.1 cm roughness length:
        // both log factors are ln(1) = 0, so AeroRes returns 0 and SensFlux would divide by it.
        let mut i = input(2400.5, 13.0, -100.0, 0.2);
        i.temp_height = 0.1;
        i.wind_height = 0.1;
        assert_eq!(
            evapor(&i),
            Err(MeteoError::EnergyBalanceAerodynamicResistanceInvalid { r_h: 0.0 })
        );
    }

    #[test]
    fn evapor_rejects_unselected_selectors() {
        let base = input(2400.5, 10.0, -100.0, 0.2);
        let mut i = base;
        i.l_met_daily = true;
        assert_eq!(
            evapor(&i),
            Err(MeteoError::EnergyBalanceDailyMeteoUnsupported)
        );
        let mut i = base;
        i.i_radiation = 0;
        assert_eq!(
            evapor(&i),
            Err(MeteoError::EnergyBalanceRadiationUnsupported { i_radiation: 0 })
        );
        let mut i = base;
        i.i_sun_sh = 2;
        assert_eq!(
            evapor(&i),
            Err(MeteoError::EnergyBalanceSunshineUnsupported { i_sun_sh: 2 })
        );
        let mut i = base;
        i.i_met_hour = 1;
        assert_eq!(
            evapor(&i),
            Err(MeteoError::EnergyBalanceHourlyRadiationUnsupported { i_met_hour: 1 })
        );
        let mut i = base;
        i.t_period = 24.0;
        assert_eq!(
            evapor(&i),
            Err(MeteoError::EnergyBalanceSinusoidalAirTemperatureUnsupported { t_period: 24.0 })
        );
    }

    fn update_input(o: &EvaporOutput, v_top: f32) -> UpdateEnergyInput {
        UpdateEnergyInput {
            v_top,
            r_top: o.r_top,
            temp_s: 25.0,
            rn: o.rn,
            lat: o.lat,
            x_conv: 100.0,
            t_conv: T_CONV,
            const_: o.const_,
            r_h: o.r_h,
            dz: 1.0,
            r_lamb: 7e12,
        }
    }

    #[test]
    fn update_energy_without_correction_closes_the_balance() {
        // vTop = rTop: the correction branch is skipped, so Balance is the closure of the Evapor terms.
        // expected.py upd() gives -3.97e-7 MJ/m2/d; the bound is a few f32 ulps of Rn (about 23).
        let o = evapor(&input(2400.5, 25.0, -10.0, 0.3)).unwrap();
        let (mut evap, mut sens, mut heat) = (o.evap, o.sens_flux, o.heat_fl);
        let balance = update_energy(&update_input(&o, o.r_top), &mut evap, &mut sens, &mut heat);
        assert_eq!((evap, sens, heat), (o.evap, o.sens_flux, o.heat_fl));
        assert!(balance.abs() < 1e-4, "balance {balance}");
    }

    #[test]
    fn update_energy_correction_branch() {
        // vTop = 0.2*rTop (0.010583619): expected.py upd() gives the corrected terms below.
        let o = evapor(&input(2400.5, 25.0, -10.0, 0.3)).unwrap();
        let (mut evap, mut sens, mut heat) = (o.evap, o.sens_flux, o.heat_fl);
        let v_top = 0.2 * o.r_top;
        let balance = update_energy(&update_input(&o, v_top), &mut evap, &mut sens, &mut heat);
        close(evap, 2.931_371e-5, 1e-4);
        close(sens, 164.146_33, 1e-4);
        close(heat, -1.599_234_5e12, 1e-3);
        assert!(balance.abs() < 1e-4, "balance {balance}");

        let row = meteo_out_row(
            2400.5, o.rns, o.rnl, o.rn, sens, o.lat, evap, heat, T_CONV, balance,
        );
        close(row.sens_flux, 164.146_33 / (1000000. / 86400.), 1e-4);
        assert_eq!(row.balance, balance);
        assert_eq!(row.t, 2400.5);
    }

    #[test]
    fn update_energy_skips_when_rtop_not_above_vtop_or_not_positive() {
        let o = evapor(&input(2400.5, 25.0, -10.0, 0.3)).unwrap();
        let (mut evap, mut sens, mut heat) = (o.evap, o.sens_flux, o.heat_fl);
        let mut inp = update_input(&o, 0.0);
        inp.r_top = -0.1;
        update_energy(&inp, &mut evap, &mut sens, &mut heat);
        assert_eq!((evap, sens, heat), (o.evap, o.sens_flux, o.heat_fl));
    }

    #[test]
    fn source_defect_sd007_evapor_day_number_uses_model_time() {
        // SD-007 (TIME.FOR:981): for t in hours DayNo = mod(sngl(t),365.), not mod(t/24,365.).
        // Pin it through the radiation: t=2400.5 h gives DayNo 210.5 (the source defect), whereas the
        // conversion to days would give 100.0208. Reference Rns from expected.py (DayNo=210.5).
        let defect = evapor(&input(2400.5, 10.0, -15000.0, 0.05)).unwrap();
        let fixed = evapor(&input(2400.5 / 24.0, 10.0, -15000.0, 0.05)).unwrap();
        // The fixed-day input is t/24 passed as model time: it reaches DayNo = mod(t/24,365.).
        let day_defect = (2400.5_f64 as f32) % 365.0;
        let day_days = ((2400.5_f64 / 24.0) as f32) % 365.0;
        assert_eq!(day_defect, 210.5);
        assert_ne!(day_defect, day_days);
        // evapor with t in hours must equal the value for DayNo=210.5 and differ from DayNo=100.02.
        close(defect.rns, 30.632_923, 1e-4);
        assert!((defect.rns - fixed.rns).abs() > 1e-3);
    }
}

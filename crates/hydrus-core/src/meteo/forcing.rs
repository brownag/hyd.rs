//! Met-driven atmospheric forcing: `Meteo.in` records plus `ATMOSPH.IN` times and
//! precipitation become per-record rates and surface temperatures.
//!
//! The arithmetic follows `SetMeteo` in source order (ADR 0010, 0015): `rSoil = EvapP*rConv/TTConv`
//! with `rConv = 0.001*xConv` and `TTConv = 86400*tConv`, and the Dirichlet top temperature
//! `(TMax+TMin)/2` in single precision.

use core::fmt;

use super::{
    calculate_bare_soil_et, EvaporationInput, MeteoConfig, MeteoError, MeteoRecord, MeteoSite,
    RadiationDailyInput, RadiationMode, RelativeHumidityMode, SunshineMode,
};
use crate::error::WaterStepError;
use crate::forcing::{AtmosphericRates, ForcingEvent, ForcingSchedule, ForcingUnits};

/// The `ATMOSPH.IN` columns the met path reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtmosphericRecord {
    /// `tAtm`: time at the end of the record interval (model time units).
    pub t_atm: f64,
    /// `Prec`: precipitation; the sign is dropped (absolute value) as in the source path.
    pub precipitation: f64,
}

/// Errors raised while building met forcing.
#[derive(Clone, Debug, PartialEq)]
pub enum MetForcingError {
    /// A length/time conversion factor was not finite and positive.
    InvalidConversion { name: &'static str, value: f64 },
    /// A record endpoint is not finite or strictly greater than its predecessor.
    InvalidRecordTime { index: usize, time: f64 },
    /// The two decks have different record counts.
    RecordCountMismatch { meteo: usize, atmosphere: usize },
    /// `tAtm` differs between the decks at a record.
    TAtmMismatch {
        index: usize,
        meteo: f64,
        atmosphere: f64,
    },
    /// Bare-soil evaporation failed for a record.
    Evaporation { index: usize, source: MeteoError },
    /// The forcing schedule rejected the built rates.
    Schedule(WaterStepError),
    /// Both decks are empty.
    NoRecords,
    /// `lEnBal` selection outside the supported set (`iMetHour=1`).
    EnergyBalance(MeteoError),
}

impl fmt::Display for MetForcingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConversion { name, value } => {
                write!(f, "{name} must be finite and positive, got {value}")
            }
            Self::InvalidRecordTime { index, time } => write!(
                f,
                "record time at index {index} must be finite and strictly increasing, got {time}"
            ),
            Self::RecordCountMismatch { meteo, atmosphere } => write!(
                f,
                "record count mismatch: Meteo.in has {meteo}, ATMOSPH.IN has {atmosphere}"
            ),
            Self::TAtmMismatch {
                index,
                meteo,
                atmosphere,
            } => write!(
                f,
                "tAtm must agree in both decks: record {index} has {meteo} vs {atmosphere}"
            ),
            Self::Evaporation { index, source } => {
                write!(f, "evaporation failed at record {index}: {source}")
            }
            Self::Schedule(e) => write!(f, "forcing schedule rejected: {e:?}"),
            Self::NoRecords => write!(f, "no meteo records"),
            Self::EnergyBalance(e) => write!(f, "energy balance rejected: {e}"),
        }
    }
}

impl std::error::Error for MetForcingError {}

/// Per-record forcing for a `Meteo.in` run.
///
/// Evaporation uses fixed modes: `SolarRadiationInput`, `SunshineHours` and
/// `RelativeHumidityPercent`. These are the only modes evidenced (Gate A bare soil, daily
/// records); `MeteoConfig::i_sun_sh` and `i_rel_hum` are not consulted.
#[derive(Clone, Debug, PartialEq)]
pub struct MetForcing {
    records: Vec<(f64, AtmosphericRates)>,
    top_temperatures: Vec<f64>,
    energy: Option<EnergySeries>,
}

/// Raw series kept for `Evapor` when `lEnBal` is selected.
#[derive(Clone, Debug, PartialEq)]
struct EnergySeries {
    t_atm: Vec<f64>,
    meteo: Vec<MeteoRecord>,
    /// Signed `Prec` of each `ATMOSPH.IN` record.
    prec: Vec<f64>,
    i_met_hour: i32,
}

/// Per-time `Evapor` inputs of one step (`MeteoInt(3)`, `TIME.FOR:887-903`), single precision.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnergyMeteo {
    pub t_max_a: f32,
    pub t_min_a: f32,
    /// The later record's `Rad` (`lEnBal`, `TIME.FOR:896`).
    pub rad: f32,
    /// Wind speed [m/s] (`Wind_kmd/86.4`).
    pub wind: f32,
    pub rh_mean: f32,
    /// The later record's `SunHours` (`TIME.FOR:903`).
    pub sun_hours: f32,
    /// Signed `Prec` of the later record.
    pub prec: f32,
}

/// `MeteoInt(3)` line for one variable: `O+(N-O)*(sngl(t)-tO)/(tN-tO)`. `tO`, `tN` are
/// double in the source, so everything after `N-O` (single) is evaluated in double.
fn meteo_int(o: f32, n: f32, t: f32, t_o: f64, t_n: f64) -> f32 {
    let diff = f64::from(n - o);
    (f64::from(o) + diff * (f64::from(t) - t_o) / (t_n - t_o)) as f32
}

impl MetForcing {
    /// Build rates (cm/h when `x_conv`/`t_conv` convert cm and h) and top temperatures.
    pub fn new(
        config: &MeteoConfig,
        meteo: &[MeteoRecord],
        atmosphere: &[AtmosphericRecord],
        x_conv: f64,
        t_conv: f64,
    ) -> Result<Self, MetForcingError> {
        if meteo.len() != atmosphere.len() {
            return Err(MetForcingError::RecordCountMismatch {
                meteo: meteo.len(),
                atmosphere: atmosphere.len(),
            });
        }
        if meteo.is_empty() {
            return Err(MetForcingError::NoRecords);
        }
        for (name, value) in [("x_conv", x_conv), ("t_conv", t_conv)] {
            if !value.is_finite() || value <= 0.0 {
                return Err(MetForcingError::InvalidConversion { name, value });
            }
        }
        let mut previous_time = None;
        for (index, record) in atmosphere.iter().enumerate() {
            if !record.t_atm.is_finite()
                || previous_time.is_some_and(|previous| record.t_atm <= previous)
            {
                return Err(MetForcingError::InvalidRecordTime {
                    index,
                    time: record.t_atm,
                });
            }
            previous_time = Some(record.t_atm);
        }
        // SetMeteo conversion: rSoil = EvapP*rConv/TTConv, rConv = 0.001*xConv, TTConv = 86400*tConv.
        let r_conv = 0.001 * x_conv;
        let tt_conv = 86400.0 * t_conv;
        let site = MeteoSite {
            latitude: config.latitude,
            altitude: config.altitude,
            wind_height: config.wind_height,
            temp_height: config.temp_height,
        };
        let i_met_hour = 0;
        if config.l_en_bal {
            // `iMetHour` from the first record (`TIME.FOR:500-505`): `(tAtm-tInit) <= 0.9999*TTConv`.
            // `tInit` is taken as 0; `MetForcing::new` has no start time, and the driver rejects
            // `tInit != 0` (`EnergyBalanceNonzeroStartUnsupported`). `TTConv = 24.*60.*60.*tConv` is single precision.
            let tt_conv_f = 24.0_f32 * 60.0 * 60.0 * t_conv as f32;
            if atmosphere[0].t_atm <= f64::from(0.9999_f32 * tt_conv_f) {
                return Err(MetForcingError::EnergyBalance(
                    MeteoError::EnergyBalanceHourlyRadiationUnsupported { i_met_hour: 1 },
                ));
            }
        }
        let mut records = Vec::with_capacity(meteo.len());
        let mut top_temperatures = Vec::with_capacity(meteo.len());
        for (index, (a, m)) in atmosphere.iter().zip(meteo).enumerate() {
            if !m.t_atm_h.is_finite() || m.t_atm_h != a.t_atm as f32 {
                return Err(MetForcingError::TAtmMismatch {
                    index,
                    meteo: f64::from(m.t_atm_h),
                    atmosphere: a.t_atm,
                });
            }
            let result = calculate_bare_soil_et(
                &site,
                &EvaporationInput {
                    radiation: RadiationDailyInput {
                        day_no: (a.t_atm / tt_conv) as f32,
                        radiation_input: m.rad,
                        t_max: m.t_max,
                        t_min: m.t_min,
                        rh_input: m.rh_mean,
                        sun_hours: m.sun_hours,
                        radiation_mode: RadiationMode::SolarRadiationInput,
                        sunshine_mode: SunshineMode::SunshineHours,
                        rel_hum_mode: RelativeHumidityMode::RelativeHumidityPercent,
                    },
                    wind_km_d: m.wind_km_d,
                },
                &config.radiation,
            )
            .map_err(|source| MetForcingError::Evaporation { index, source })?;
            records.push((
                a.t_atm,
                AtmosphericRates {
                    precipitation: a.precipitation.abs(),
                    evaporation: f64::from(result.evap_p) * r_conv / tt_conv,
                },
            ));
            // `SetMeteo` receives tTop in its TAver slot: single-precision (TMax+TMin)/2.
            top_temperatures.push(f64::from((m.t_max + m.t_min) / 2.0_f32));
        }
        let energy = config.l_en_bal.then(|| EnergySeries {
            t_atm: atmosphere.iter().map(|a| a.t_atm).collect(),
            meteo: meteo.to_vec(),
            prec: atmosphere.iter().map(|a| a.precipitation).collect(),
            i_met_hour,
        });
        Ok(Self {
            records,
            top_temperatures,
            energy,
        })
    }

    /// `iMetHour` of an energy-balance forcing (always 0 once built); `None` without `lEnBal`.
    pub fn i_met_hour(&self) -> Option<i32> {
        self.energy.as_ref().map(|e| e.i_met_hour)
    }

    /// `Evapor` meteo inputs at model time `t` (`None` without `lEnBal`).
    ///
    /// `Meteo(3)` runs once per step at the new `t` (`HYDRUS.FOR:672`, `TIME.FOR:420`), so both
    /// passes of a step use the same values. For `t <= tAtm(1)` the source holds `O=N=record 1`;
    /// otherwise the window is the record pair whose later `tAtm` is the first `>= t`
    /// (a `t` past the last record returns the last record's values, not an extrapolation; the
    /// source would read past its last record there). `TMax`, `TMin`, `Wind`, `RHMean`
    /// interpolate linearly; `Rad`, `SunHours` and the signed `Prec` are the later record's.
    pub fn energy_meteo(&self, t: f64) -> Option<EnergyMeteo> {
        let e = self.energy.as_ref()?;
        let last = e.t_atm.len() - 1;
        let k = e.t_atm.partition_point(|&x| x < t).min(last);
        let n = &e.meteo[k];
        let wind = |r: &MeteoRecord| r.wind_km_d / 86.4_f32;
        let (t_max_a, t_min_a, w, rh_mean) = if k == 0 || t > e.t_atm[last] {
            (n.t_max, n.t_min, wind(n), n.rh_mean)
        } else {
            let o = &e.meteo[k - 1];
            let (t_o, t_n, ts) = (e.t_atm[k - 1], e.t_atm[k], t as f32);
            (
                meteo_int(o.t_max, n.t_max, ts, t_o, t_n),
                meteo_int(o.t_min, n.t_min, ts, t_o, t_n),
                meteo_int(wind(o), wind(n), ts, t_o, t_n),
                meteo_int(o.rh_mean, n.rh_mean, ts, t_o, t_n),
            )
        };
        Some(EnergyMeteo {
            t_max_a,
            t_min_a,
            rad: n.rad,
            wind: w,
            rh_mean,
            sun_hours: n.sun_hours,
            prec: e.prec[k] as f32,
        })
    }

    /// Per-record `(tAtm, rates)`.
    pub fn records(&self) -> &[(f64, AtmosphericRates)] {
        &self.records
    }

    /// Per-record Dirichlet top temperature, held over the record's interval.
    pub fn top_temperatures(&self) -> &[f64] {
        &self.top_temperatures
    }

    /// Forcing schedule; each record applies to the interval ending at its `tAtm`.
    pub fn schedule<'a>(
        &self,
        units: ForcingUnits<'a>,
    ) -> Result<ForcingSchedule<'a>, MetForcingError> {
        let events: Vec<ForcingEvent> = self
            .records
            .windows(2)
            .map(|w| ForcingEvent {
                time: w[0].0,
                rates: w[1].1,
            })
            .collect();
        ForcingSchedule::new(self.records[0].1, events, units).map_err(MetForcingError::Schedule)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meteo::parse_meteo_deck;
    use std::{fs, path::PathBuf};

    const X_CONV: f64 = 100.0;
    const T_CONV: f64 = 1.0 / 3600.0;
    const UNITS: ForcingUnits<'static> = ForcingUnits {
        time: "h",
        water_depth_rate: "cm/h",
    };

    fn case(name: &str) -> String {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../reference/vapor_fortran/cases/vapor_met_bare_soil_on")
            .join(name);
        fs::read_to_string(p).unwrap()
    }

    fn nums(line: &str) -> Vec<f64> {
        line.split_whitespace()
            .filter_map(|t| t.parse().ok())
            .collect()
    }

    fn decks() -> (MeteoConfig, Vec<MeteoRecord>, Vec<[f64; 11]>) {
        let (c, m) = parse_meteo_deck(&case("Meteo.in"), "Meteo.in").unwrap();
        let text = case("ATMOSPH.IN");
        let lines: Vec<&str> = text.lines().collect();
        let first = lines
            .iter()
            .position(|l| l.trim_start().starts_with("tAtm"))
            .unwrap()
            + 1;
        let mut atm = Vec::new();
        for line in &lines[first..] {
            let v = nums(line);
            if v.len() != 11 {
                break;
            }
            atm.push(<[f64; 11]>::try_from(v).unwrap());
        }
        (c, m, atm)
    }

    fn records(atm: &[[f64; 11]]) -> Vec<AtmosphericRecord> {
        atm.iter()
            .map(|a| AtmosphericRecord {
                t_atm: a[0],
                precipitation: a[1],
            })
            .collect()
    }

    #[test]
    fn matches_driver_arithmetic_exactly() {
        let (config, meteo, atm) = decks();
        assert_eq!(atm.len(), meteo.len());
        let forcing = MetForcing::new(&config, &meteo, &records(&atm), X_CONV, T_CONV).unwrap();

        // Oracle: verbatim copy of tests/support/vapor_met.rs:349-395 and :448-452.
        let r_conv = 0.001 * X_CONV;
        let tt_conv = 86400.0 * T_CONV;
        let site = MeteoSite {
            latitude: config.latitude,
            altitude: config.altitude,
            wind_height: config.wind_height,
            temp_height: config.temp_height,
        };
        assert_eq!(forcing.records().len(), atm.len());
        for (i, (a, m)) in atm.iter().zip(&meteo).enumerate() {
            let result = calculate_bare_soil_et(
                &site,
                &EvaporationInput {
                    radiation: RadiationDailyInput {
                        day_no: (a[0] / tt_conv) as f32,
                        radiation_input: m.rad,
                        t_max: m.t_max,
                        t_min: m.t_min,
                        rh_input: m.rh_mean,
                        sun_hours: m.sun_hours,
                        radiation_mode: RadiationMode::SolarRadiationInput,
                        sunshine_mode: SunshineMode::SunshineHours,
                        rel_hum_mode: RelativeHumidityMode::RelativeHumidityPercent,
                    },
                    wind_km_d: m.wind_km_d,
                },
                &config.radiation,
            )
            .unwrap();
            let want = AtmosphericRates {
                precipitation: a[1].abs(),
                evaporation: f64::from(result.evap_p) * r_conv / tt_conv,
            };
            let (t, got) = forcing.records()[i];
            assert_eq!(t.to_bits(), a[0].to_bits());
            assert_eq!(got.precipitation.to_bits(), want.precipitation.to_bits());
            assert_eq!(got.evaporation.to_bits(), want.evaporation.to_bits());
            let top = f64::from((m.t_max + m.t_min) / 2.0_f32);
            assert_eq!(forcing.top_temperatures()[i].to_bits(), top.to_bits());
        }
    }

    #[test]
    fn schedule_applies_each_record_to_interval_ending_at_its_t_atm() {
        let (config, meteo, atm) = decks();
        let forcing = MetForcing::new(&config, &meteo, &records(&atm), X_CONV, T_CONV).unwrap();
        let schedule = forcing.schedule(UNITS).unwrap();
        let recs = forcing.records();
        assert_eq!(schedule.initial, recs[0].1);
        assert_eq!(schedule.events.len(), recs.len() - 1);
        for (i, e) in schedule.events.iter().enumerate() {
            assert_eq!(e.time, recs[i].0);
            assert_eq!(e.rates, recs[i + 1].1);
        }
    }

    #[test]
    fn count_mismatch_is_typed() {
        let (config, meteo, atm) = decks();
        let mut a = records(&atm);
        a.pop();
        let n = meteo.len();
        assert_eq!(
            MetForcing::new(&config, &meteo, &a, X_CONV, T_CONV),
            Err(MetForcingError::RecordCountMismatch {
                meteo: n,
                atmosphere: n - 1
            })
        );
    }

    #[test]
    fn t_atm_mismatch_is_typed() {
        let (config, meteo, atm) = decks();
        let mut a = records(&atm);
        a[2].t_atm += 1.0;
        match MetForcing::new(&config, &meteo, &a, X_CONV, T_CONV) {
            Err(MetForcingError::TAtmMismatch { index: 2, .. }) => {}
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn decimal_t_atm_endpoints_pair_across_f32_and_f64() {
        let (config, mut meteo, atm) = decks();
        meteo.truncate(3);
        let mut a = records(&atm[..3]);
        for (i, t) in [0.1_f64, 0.2_f64, 0.3_f64].into_iter().enumerate() {
            meteo[i].t_atm_h = t as f32;
            a[i].t_atm = t;
        }
        let forcing = MetForcing::new(&config, &meteo, &a, X_CONV, T_CONV).unwrap();
        assert_eq!(forcing.records().len(), 3);
        assert_eq!(forcing.records()[0].0, 0.1_f64);
        assert_eq!(forcing.records()[1].0, 0.2_f64);
        assert_eq!(forcing.records()[2].0, 0.3_f64);

        // Genuinely different decimal endpoint is still rejected.
        a[1].t_atm = 0.2001_f64;
        assert!(matches!(
            MetForcing::new(&config, &meteo, &a, X_CONV, T_CONV),
            Err(MetForcingError::TAtmMismatch { index: 1, .. })
        ));
    }

    #[test]
    fn conversion_factors_must_be_finite_and_positive() {
        let (config, meteo, atm) = decks();
        for (name, value) in [
            ("x_conv", 0.0),
            ("x_conv", f64::NAN),
            ("x_conv", f64::INFINITY),
            ("t_conv", -1.0),
            ("t_conv", f64::NAN),
            ("t_conv", f64::INFINITY),
        ] {
            let (x_conv, t_conv) = if name == "x_conv" {
                (value, T_CONV)
            } else {
                (X_CONV, value)
            };
            assert!(matches!(
                MetForcing::new(&config, &meteo, &records(&atm), x_conv, t_conv),
                Err(MetForcingError::InvalidConversion {
                    name: actual_name,
                    value: actual_value
                }) if actual_name == name && actual_value.to_bits() == value.to_bits()
            ));
        }
    }

    #[test]
    fn all_record_times_must_be_finite_and_strictly_increasing() {
        let (config, meteo, atm) = decks();
        for (index, time) in [
            (0, f64::NAN),
            (0, f64::INFINITY),
            (1, 24.0),
            (atm.len() - 1, atm[atm.len() - 2][0]),
        ] {
            let mut a = records(&atm);
            a[index].t_atm = time;
            assert!(matches!(
                MetForcing::new(&config, &meteo, &a, X_CONV, T_CONV),
                Err(MetForcingError::InvalidRecordTime {
                    index: actual_index,
                    time: actual_time
                }) if actual_index == index && actual_time.to_bits() == time.to_bits()
            ));
        }
    }

    #[test]
    fn evaporation_failure_is_typed() {
        let (config, mut meteo, atm) = decks();
        meteo[1].wind_km_d = -1.0;
        match MetForcing::new(&config, &meteo, &records(&atm), X_CONV, T_CONV) {
            Err(MetForcingError::Evaporation { index: 1, .. }) => {}
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn empty_input_is_typed() {
        let (config, _, _) = decks();
        assert_eq!(
            MetForcing::new(&config, &[], &[], X_CONV, T_CONV),
            Err(MetForcingError::NoRecords)
        );
    }

    fn en_bal_forcing() -> (MetForcing, Vec<MeteoRecord>, Vec<AtmosphericRecord>) {
        let (mut config, meteo, atm) = decks();
        config.l_en_bal = true;
        let recs = records(&atm);
        (
            MetForcing::new(&config, &meteo, &recs, X_CONV, T_CONV).unwrap(),
            meteo,
            recs,
        )
    }

    #[test]
    fn energy_meteo_is_none_without_energy_balance() {
        let (config, meteo, atm) = decks();
        let f = MetForcing::new(&config, &meteo, &records(&atm), X_CONV, T_CONV).unwrap();
        assert_eq!(f.energy_meteo(1.0), None);
        assert_eq!(f.i_met_hour(), None);
    }

    #[test]
    fn energy_meteo_interpolates_between_records() {
        let (f, m, a) = en_bal_forcing();
        assert_eq!(f.i_met_hour(), Some(0));
        // First window and exact record times hold the record values.
        let first = f.energy_meteo(1.0).unwrap();
        assert_eq!(first.t_max_a, m[0].t_max);
        assert_eq!(first.rad, m[0].rad);
        assert_eq!(first.prec, a[0].precipitation as f32);
        let at1 = f.energy_meteo(a[1].t_atm).unwrap();
        assert_eq!(at1.t_max_a, m[1].t_max);
        assert_eq!(at1.rad, m[1].rad);
        assert_eq!(at1.sun_hours, m[1].sun_hours);
        assert_eq!(at1.wind, m[1].wind_km_d / 86.4_f32);
        // Interior of window (0,1]: temperature and wind interpolate, Rad is the later record's.
        let (t0, t1) = (a[0].t_atm, a[1].t_atm);
        let t = t0 + 0.25 * (t1 - t0);
        let mid = f.energy_meteo(t).unwrap();
        let expect = |o: f32, n: f32| (f64::from(o) + f64::from(n - o) * 0.25) as f32;
        assert!((mid.t_max_a - expect(m[0].t_max, m[1].t_max)).abs() < 1e-5);
        assert!((mid.t_min_a - expect(m[0].t_min, m[1].t_min)).abs() < 1e-5);
        assert!((mid.rh_mean - expect(m[0].rh_mean, m[1].rh_mean)).abs() < 1e-4);
        let w = expect(m[0].wind_km_d / 86.4, m[1].wind_km_d / 86.4);
        assert!((mid.wind - w).abs() < 1e-5);
        assert_eq!(mid.rad, m[1].rad);
        assert_eq!(mid.sun_hours, m[1].sun_hours);
        assert_eq!(mid.prec, a[1].precipitation as f32);
        // Past the last record: the last record.
        let end = f.energy_meteo(1.0e9).unwrap();
        assert_eq!(end.rad, m[m.len() - 1].rad);
    }

    #[test]
    fn energy_meteo_holds_the_last_record_past_its_endpoint() {
        let (mut config, mut m, atm) = decks();
        config.l_en_bal = true;
        let recs = records(&atm);
        let last = m.len() - 1;
        m[last - 1].rh_mean = 30.0;
        m[last].rh_mean = 0.0;
        m[last - 1].t_max = m[last].t_max + 5.0;
        let f = MetForcing::new(&config, &m, &recs, X_CONV, T_CONV).unwrap();
        let t_end = recs[last].t_atm;
        let past = f
            .energy_meteo(t_end + (t_end - recs[last - 1].t_atm))
            .unwrap();
        assert_eq!(past.rh_mean, 0.0);
        assert_eq!(past.t_max_a, m[last].t_max);
        assert_eq!(past.t_min_a, m[last].t_min);
        assert_eq!(past.wind, m[last].wind_km_d / 86.4_f32);
        assert_eq!(f.energy_meteo(t_end).unwrap().rh_mean, 0.0);
    }

    #[test]
    fn energy_balance_rejects_hourly_radiation_records() {
        let (mut config, meteo, atm) = decks();
        config.l_en_bal = true;
        let mut recs = records(&atm);
        recs[0].t_atm = 12.0; // <= 0.9999 day after tInit = 0
        let mut m = meteo;
        m[0].t_atm_h = 12.0;
        assert_eq!(
            MetForcing::new(&config, &m, &recs, X_CONV, T_CONV),
            Err(MetForcingError::EnergyBalance(
                MeteoError::EnergyBalanceHourlyRadiationUnsupported { i_met_hour: 1 }
            ))
        );
    }
}

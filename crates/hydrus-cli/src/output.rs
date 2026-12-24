//! Deterministic JSON summary (`hydrus-cli-summary-v1`) and text table formatters.

use std::fmt::{self, Write};

/// Simulation mode reported in `hydrus-cli-summary-v1`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SimulationMode {
    WaterOnly,
    WaterHysteresis,
    WaterDualPorosity,
    HeatOnly,
    VaporCoupled,
    VaporMet,
    VaporMetEnbal,
}

impl SimulationMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WaterOnly => "water_only",
            Self::WaterHysteresis => "water_hysteresis",
            Self::WaterDualPorosity => "water_dual_porosity",
            Self::HeatOnly => "heat_only",
            Self::VaporCoupled => "vapor_coupled",
            Self::VaporMet => "vapor_met",
            Self::VaporMetEnbal => "vapor_met_enbal",
        }
    }
}

/// Timestep control strategy requested by `--timestep-mode`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimestepMode {
    Adaptive,
    Fixed,
}

impl TimestepMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Adaptive => "adaptive",
            Self::Fixed => "fixed",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct UnitsSummary {
    pub length: String,
    pub time: String,
    pub mass: String,
    pub x_conv: f64,
    pub t_conv: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DomainSummary {
    pub node_count: usize,
    pub material_count: usize,
    pub z_bottom: f64,
    pub z_top: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeSummary {
    pub t_init: f64,
    pub t_max: f64,
    pub final_time: f64,
    pub timestep_mode: TimestepMode,
    pub accepted_steps: u64,
    pub cumulative_iterations: u64,
    pub retries: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BalanceSummary {
    pub cumulative_storage_change: f64,
    pub cumulative_boundary_flux: f64,
    pub cumulative_sink: f64,
    pub final_absolute_residual: f64,
    pub final_normalized_residual: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FinalStateSummary {
    pub head_min: f64,
    pub head_max: f64,
    pub theta_min: f64,
    pub theta_max: f64,
    pub temp_min_c: Option<f64>,
    pub temp_max_c: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintTimeSummary {
    pub time: f64,
    pub top_head: f64,
    pub bottom_head: f64,
    pub top_theta: f64,
    pub bottom_theta: f64,
    pub top_temp_c: Option<f64>,
    pub bottom_temp_c: Option<f64>,
    pub v_top: f64,
    pub v_bot: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnergyBalanceSummary {
    pub last_rns: f64,
    pub last_rnl: f64,
    pub last_rn: f64,
    pub last_sens_flux: f64,
    pub last_lat_evap: f64,
    pub last_heat_fl: f64,
    pub last_balance: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunSummary {
    pub mode: SimulationMode,
    pub units: UnitsSummary,
    pub domain: DomainSummary,
    pub time: TimeSummary,
    pub balance: BalanceSummary,
    pub final_state: FinalStateSummary,
    pub print_times: Vec<PrintTimeSummary>,
    pub energy_balance: Option<EnergyBalanceSummary>,
}

/// Top-first nodal row for `--profile-table`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProfileTableRow {
    pub node: usize,
    pub depth: f64,
    pub head: f64,
    pub theta: f64,
    pub temp_c: Option<f64>,
    pub v_total: f64,
}

/// Checkpoint row for `--tlevel-table`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TLevelTableRow {
    pub time: f64,
    pub dt: f64,
    pub iterations: u64,
    pub kod_top: i32,
    pub h_top: f64,
    pub v_top: f64,
    pub v_bot: f64,
    pub storage_chg: f64,
}

/// Complete simulation output bundle produced by `runner::run_case`.
#[derive(Clone, Debug, PartialEq)]
pub struct RunOutput {
    pub summary: RunSummary,
    pub profile_rows: Vec<ProfileTableRow>,
    pub tlevel_rows: Vec<TLevelTableRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NonFiniteOutputError {
    pub field: &'static str,
}

impl fmt::Display for NonFiniteOutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "non-finite output value in field '{}'", self.field)
    }
}

impl std::error::Error for NonFiniteOutputError {}

fn write_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_json_f64(
    out: &mut String,
    field: &'static str,
    value: f64,
) -> Result<(), NonFiniteOutputError> {
    if !value.is_finite() {
        return Err(NonFiniteOutputError { field });
    }
    let norm = if value == 0.0 { 0.0 } else { value };
    if norm.fract() == 0.0 && norm.abs() < 1e15 {
        let _ = write!(out, "{norm}.0");
    } else {
        let _ = write!(out, "{norm}");
    }
    Ok(())
}

fn write_json_opt_f64(
    out: &mut String,
    field: &'static str,
    value: Option<f64>,
) -> Result<(), NonFiniteOutputError> {
    match value {
        Some(v) => write_json_f64(out, field, v),
        None => {
            out.push_str("null");
            Ok(())
        }
    }
}

/// Format `RunSummary` as deterministic `hydrus-cli-summary-v1` JSON.
pub fn format_summary_json(summary: &RunSummary) -> Result<String, NonFiniteOutputError> {
    let mut out = String::with_capacity(2048);
    out.push_str("{\n");

    out.push_str("  \"schema_version\": ");
    write_json_str(&mut out, "hydrus-cli-summary-v1");
    out.push_str(",\n");

    out.push_str("  \"mode\": ");
    write_json_str(&mut out, summary.mode.as_str());
    out.push_str(",\n");

    out.push_str("  \"units\": { \"length\": ");
    write_json_str(&mut out, &summary.units.length);
    out.push_str(", \"time\": ");
    write_json_str(&mut out, &summary.units.time);
    out.push_str(", \"mass\": ");
    write_json_str(&mut out, &summary.units.mass);
    out.push_str(", \"x_conv\": ");
    write_json_f64(&mut out, "units.x_conv", summary.units.x_conv)?;
    out.push_str(", \"t_conv\": ");
    write_json_f64(&mut out, "units.t_conv", summary.units.t_conv)?;
    out.push_str(" },\n");

    out.push_str("  \"domain\": { \"node_count\": ");
    let _ = write!(out, "{}", summary.domain.node_count);
    out.push_str(", \"material_count\": ");
    let _ = write!(out, "{}", summary.domain.material_count);
    out.push_str(", \"z_bottom\": ");
    write_json_f64(&mut out, "domain.z_bottom", summary.domain.z_bottom)?;
    out.push_str(", \"z_top\": ");
    write_json_f64(&mut out, "domain.z_top", summary.domain.z_top)?;
    out.push_str(" },\n");

    out.push_str("  \"time\": { \"t_init\": ");
    write_json_f64(&mut out, "time.t_init", summary.time.t_init)?;
    out.push_str(", \"t_max\": ");
    write_json_f64(&mut out, "time.t_max", summary.time.t_max)?;
    out.push_str(", \"final_time\": ");
    write_json_f64(&mut out, "time.final_time", summary.time.final_time)?;
    out.push_str(", \"timestep_mode\": ");
    write_json_str(&mut out, summary.time.timestep_mode.as_str());
    out.push_str(", \"accepted_steps\": ");
    let _ = write!(out, "{}", summary.time.accepted_steps);
    out.push_str(", \"cumulative_iterations\": ");
    let _ = write!(out, "{}", summary.time.cumulative_iterations);
    out.push_str(", \"retries\": ");
    let _ = write!(out, "{}", summary.time.retries);
    out.push_str(" },\n");

    out.push_str("  \"balance\": { \"cumulative_storage_change\": ");
    write_json_f64(
        &mut out,
        "balance.cumulative_storage_change",
        summary.balance.cumulative_storage_change,
    )?;
    out.push_str(", \"cumulative_boundary_flux\": ");
    write_json_f64(
        &mut out,
        "balance.cumulative_boundary_flux",
        summary.balance.cumulative_boundary_flux,
    )?;
    out.push_str(", \"cumulative_sink\": ");
    write_json_f64(
        &mut out,
        "balance.cumulative_sink",
        summary.balance.cumulative_sink,
    )?;
    out.push_str(", \"final_absolute_residual\": ");
    write_json_f64(
        &mut out,
        "balance.final_absolute_residual",
        summary.balance.final_absolute_residual,
    )?;
    out.push_str(", \"final_normalized_residual\": ");
    write_json_f64(
        &mut out,
        "balance.final_normalized_residual",
        summary.balance.final_normalized_residual,
    )?;
    out.push_str(" },\n");

    out.push_str("  \"final_state\": { \"head_min\": ");
    write_json_f64(
        &mut out,
        "final_state.head_min",
        summary.final_state.head_min,
    )?;
    out.push_str(", \"head_max\": ");
    write_json_f64(
        &mut out,
        "final_state.head_max",
        summary.final_state.head_max,
    )?;
    out.push_str(", \"theta_min\": ");
    write_json_f64(
        &mut out,
        "final_state.theta_min",
        summary.final_state.theta_min,
    )?;
    out.push_str(", \"theta_max\": ");
    write_json_f64(
        &mut out,
        "final_state.theta_max",
        summary.final_state.theta_max,
    )?;
    out.push_str(", \"temp_min_c\": ");
    write_json_opt_f64(
        &mut out,
        "final_state.temp_min_c",
        summary.final_state.temp_min_c,
    )?;
    out.push_str(", \"temp_max_c\": ");
    write_json_opt_f64(
        &mut out,
        "final_state.temp_max_c",
        summary.final_state.temp_max_c,
    )?;
    out.push_str(" },\n");

    out.push_str("  \"print_times\": [");
    for (idx, pt) in summary.print_times.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("\n    {\n");
        out.push_str("      \"time\": ");
        write_json_f64(&mut out, "print_times.time", pt.time)?;
        out.push_str(",\n      \"top_head\": ");
        write_json_f64(&mut out, "print_times.top_head", pt.top_head)?;
        out.push_str(",\n      \"bottom_head\": ");
        write_json_f64(&mut out, "print_times.bottom_head", pt.bottom_head)?;
        out.push_str(",\n      \"top_theta\": ");
        write_json_f64(&mut out, "print_times.top_theta", pt.top_theta)?;
        out.push_str(",\n      \"bottom_theta\": ");
        write_json_f64(&mut out, "print_times.bottom_theta", pt.bottom_theta)?;
        out.push_str(",\n      \"top_temp_c\": ");
        write_json_opt_f64(&mut out, "print_times.top_temp_c", pt.top_temp_c)?;
        out.push_str(",\n      \"bottom_temp_c\": ");
        write_json_opt_f64(&mut out, "print_times.bottom_temp_c", pt.bottom_temp_c)?;
        out.push_str(",\n      \"v_top\": ");
        write_json_f64(&mut out, "print_times.v_top", pt.v_top)?;
        out.push_str(",\n      \"v_bot\": ");
        write_json_f64(&mut out, "print_times.v_bot", pt.v_bot)?;
        out.push_str("\n    }");
    }
    if !summary.print_times.is_empty() {
        out.push('\n');
        out.push_str("  ");
    }
    out.push_str("],\n");

    out.push_str("  \"energy_balance\": ");
    match summary.energy_balance {
        None => out.push_str("null"),
        Some(eb) => {
            out.push_str("{ \"last_rns\": ");
            write_json_f64(&mut out, "energy_balance.last_rns", eb.last_rns)?;
            out.push_str(", \"last_rnl\": ");
            write_json_f64(&mut out, "energy_balance.last_rnl", eb.last_rnl)?;
            out.push_str(", \"last_rn\": ");
            write_json_f64(&mut out, "energy_balance.last_rn", eb.last_rn)?;
            out.push_str(", \"last_sens_flux\": ");
            write_json_f64(&mut out, "energy_balance.last_sens_flux", eb.last_sens_flux)?;
            out.push_str(", \"last_lat_evap\": ");
            write_json_f64(&mut out, "energy_balance.last_lat_evap", eb.last_lat_evap)?;
            out.push_str(", \"last_heat_fl\": ");
            write_json_f64(&mut out, "energy_balance.last_heat_fl", eb.last_heat_fl)?;
            out.push_str(", \"last_balance\": ");
            write_json_f64(&mut out, "energy_balance.last_balance", eb.last_balance)?;
            out.push_str(" }");
        }
    }
    out.push_str("\n}\n");

    Ok(out)
}

/// Format top-first nodal profile table (`NOD_INF.OUT`-style).
pub fn format_profile_table(
    final_time: f64,
    time_unit: &str,
    rows: &[ProfileTableRow],
) -> Result<String, NonFiniteOutputError> {
    if !final_time.is_finite() {
        return Err(NonFiniteOutputError {
            field: "profile_table.final_time",
        });
    }
    let mut out = String::with_capacity(rows.len() * 80 + 128);
    let _ = writeln!(out, "# PROFILE TABLE (final t = {final_time} {time_unit})");
    out.push_str("Node        Depth            h        theta         Temp       v_total\n");
    for row in rows {
        for (name, val) in [
            ("profile.depth", row.depth),
            ("profile.head", row.head),
            ("profile.theta", row.theta),
            ("profile.v_total", row.v_total),
        ] {
            if !val.is_finite() {
                return Err(NonFiniteOutputError { field: name });
            }
        }
        let temp_str = match row.temp_c {
            Some(t) => {
                if !t.is_finite() {
                    return Err(NonFiniteOutputError {
                        field: "profile.temp_c",
                    });
                }
                format!("{t:>12.4}")
            }
            None => format!("{:>12}", "N/A"),
        };
        let _ = writeln!(
            out,
            "{:>4} {:>12.4} {:>12.4e} {:>12.6} {temp_str} {:>13.4e}",
            row.node, row.depth, row.head, row.theta, row.v_total
        );
    }
    Ok(out)
}

/// Format checkpoint time-level table (`T_LEVEL.OUT`-style).
pub fn format_tlevel_table(rows: &[TLevelTableRow]) -> Result<String, NonFiniteOutputError> {
    let mut out = String::with_capacity(rows.len() * 96 + 96);
    out.push_str("# T_LEVEL TABLE\n");
    out.push_str(
        "        Time        dt  Iter  KodTop       hTop        vTop        vBot    StorageChg\n",
    );
    for row in rows {
        for (name, val) in [
            ("tlevel.time", row.time),
            ("tlevel.dt", row.dt),
            ("tlevel.h_top", row.h_top),
            ("tlevel.v_top", row.v_top),
            ("tlevel.v_bot", row.v_bot),
            ("tlevel.storage_chg", row.storage_chg),
        ] {
            if !val.is_finite() {
                return Err(NonFiniteOutputError { field: name });
            }
        }
        let _ = writeln!(
            out,
            "{:>12.4} {:>9.6} {:>5} {:>7} {:>10.3e} {:>11.4e} {:>11.4e} {:>13.4e}",
            row.time,
            row.dt,
            row.iterations,
            row.kod_top,
            row.h_top,
            row.v_top,
            row.v_bot,
            row.storage_chg
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_summary(mode: SimulationMode) -> RunSummary {
        let with_temp = !matches!(
            mode,
            SimulationMode::WaterOnly
                | SimulationMode::WaterHysteresis
                | SimulationMode::WaterDualPorosity
        );
        RunSummary {
            mode,
            units: UnitsSummary {
                length: "cm".to_string(),
                time: "hours".to_string(),
                mass: "kg".to_string(),
                x_conv: 100.0,
                t_conv: 1.0 / 3600.0,
            },
            domain: DomainSummary {
                node_count: 41,
                material_count: 1,
                z_bottom: -40.0,
                z_top: 0.0,
            },
            time: TimeSummary {
                t_init: 0.0,
                t_max: 24.0,
                final_time: 24.0,
                timestep_mode: TimestepMode::Adaptive,
                accepted_steps: 240,
                cumulative_iterations: 480,
                retries: 1,
            },
            balance: BalanceSummary {
                cumulative_storage_change: 0.0,
                cumulative_boundary_flux: 0.0,
                cumulative_sink: 0.0,
                final_absolute_residual: 0.0,
                final_normalized_residual: 0.0,
            },
            final_state: FinalStateSummary {
                head_min: -100.0,
                head_max: -50.0,
                theta_min: 0.14,
                theta_max: 0.25,
                temp_min_c: with_temp.then_some(15.0),
                temp_max_c: with_temp.then_some(25.0),
            },
            print_times: vec![PrintTimeSummary {
                time: 24.0,
                top_head: -100.0,
                bottom_head: -50.0,
                top_theta: 0.14,
                bottom_theta: 0.25,
                top_temp_c: with_temp.then_some(25.0),
                bottom_temp_c: with_temp.then_some(15.0),
                v_top: -0.0,
                v_bot: 0.0,
            }],
            energy_balance: (mode == SimulationMode::VaporMetEnbal).then_some(
                EnergyBalanceSummary {
                    last_rns: 1.0,
                    last_rnl: -0.5,
                    last_rn: 0.5,
                    last_sens_flux: 0.1,
                    last_lat_evap: 0.2,
                    last_heat_fl: 0.2,
                    last_balance: 0.0,
                },
            ),
        }
    }

    #[test]
    fn json_summary_is_deterministic_and_handles_nulls() {
        let water_json_a = format_summary_json(&sample_summary(SimulationMode::WaterOnly)).unwrap();
        let water_json_b = format_summary_json(&sample_summary(SimulationMode::WaterOnly)).unwrap();
        assert_eq!(water_json_a, water_json_b);
        assert!(water_json_a.contains("\"schema_version\": \"hydrus-cli-summary-v1\""));
        assert!(water_json_a.contains("\"mode\": \"water_only\""));
        assert!(water_json_a.contains("\"temp_min_c\": null"));
        assert!(water_json_a.contains("\"top_temp_c\": null"));
        assert!(water_json_a.contains("\"energy_balance\": null"));
        assert!(water_json_a.contains("\"v_top\": 0.0"));

        for (mode, label) in [
            (SimulationMode::WaterHysteresis, "water_hysteresis"),
            (SimulationMode::WaterDualPorosity, "water_dual_porosity"),
        ] {
            let mode_json = format_summary_json(&sample_summary(mode)).unwrap();
            assert!(mode_json.contains("\"schema_version\": \"hydrus-cli-summary-v1\""));
            assert!(mode_json.contains(&format!("\"mode\": \"{label}\"")));
            assert!(mode_json.contains("\"temp_min_c\": null"));
            assert!(mode_json.contains("\"top_temp_c\": null"));
            assert!(mode_json.contains("\"energy_balance\": null"));
        }

        let enbal_json =
            format_summary_json(&sample_summary(SimulationMode::VaporMetEnbal)).unwrap();
        assert!(enbal_json.contains("\"mode\": \"vapor_met_enbal\""));
        assert!(enbal_json.contains("\"last_balance\": 0.0"));
    }

    #[test]
    fn json_rejects_non_finite_floats() {
        let mut s = sample_summary(SimulationMode::WaterOnly);
        s.final_state.head_min = f64::NAN;
        let err = format_summary_json(&s).unwrap_err();
        assert_eq!(err.field, "final_state.head_min");
    }

    #[test]
    fn json_escapes_strings() {
        let mut s = sample_summary(SimulationMode::WaterOnly);
        s.units.length = "cm\"\\\n\t".to_string();
        let json = format_summary_json(&s).unwrap();
        assert!(json.contains("\"length\": \"cm\\\"\\\\\\n\\t\""));
    }

    #[test]
    fn text_tables_format_cleanly() {
        let profile = format_profile_table(
            24.0,
            "hours",
            &[
                ProfileTableRow {
                    node: 1,
                    depth: 0.0,
                    head: -100.0,
                    theta: 0.14,
                    temp_c: None,
                    v_total: 0.0,
                },
                ProfileTableRow {
                    node: 2,
                    depth: -10.0,
                    head: -80.0,
                    theta: 0.18,
                    temp_c: Some(20.0),
                    v_total: -1.5e-3,
                },
            ],
        )
        .unwrap();
        assert!(profile.contains("# PROFILE TABLE (final t = 24 hours)"));
        assert!(profile.contains("N/A"));
        assert!(profile.contains("20.0000"));

        let tlevel = format_tlevel_table(&[TLevelTableRow {
            time: 24.0,
            dt: 0.1,
            iterations: 2,
            kod_top: -4,
            h_top: -100.0,
            v_top: 0.0,
            v_bot: 0.0,
            storage_chg: 0.0,
        }])
        .unwrap();
        assert!(tlevel.contains("# T_LEVEL TABLE"));
        assert!(tlevel.contains("24.0000"));
    }
}

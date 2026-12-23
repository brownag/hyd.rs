//! Zero-dependency CLI entry point for legacy HYDRUS-1D case directories (`std::env::args`).

mod output;
mod runner;

use std::fmt;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use output::{format_profile_table, format_summary_json, format_tlevel_table, TimestepMode};
use runner::{run_case_dir, CliError, RunOptions};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
Usage:
  hydrus-cli run <CASE_DIR> [OPTIONS]
  hydrus-cli --help | -h
  hydrus-cli --version | -V

Options:
  --json                         Emit deterministic JSON summary (default)
  --no-json                      Suppress JSON summary output
  --profile-table                Emit final nodal profile text table
  --tlevel-table                 Emit checkpoint time-level text table
  --out-dir <DIR>                Write summary.json / profile.txt / t_level.txt to <DIR>
  --timestep-mode <adaptive|fixed>
                                 Timestep strategy (default: adaptive)
  --max-steps <N>                Stop after at most <N> accepted steps
";

#[derive(Clone, Debug, PartialEq, Eq)]
enum Command {
    Help,
    Version,
    Run(RunArgs),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RunArgs {
    case_dir: PathBuf,
    emit_json: bool,
    profile_table: bool,
    tlevel_table: bool,
    out_dir: Option<PathBuf>,
    timestep_mode: TimestepMode,
    max_steps: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ArgError {
    message: String,
}

impl ArgError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

fn parse_args<I>(args: I) -> Result<Command, ArgError>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let _prog = iter.next();
    let Some(first) = iter.next() else {
        return Err(ArgError::new(
            "missing subcommand (expected 'run <CASE_DIR>')",
        ));
    };

    match first.as_str() {
        "--help" | "-h" => {
            if let Some(extra) = iter.next() {
                return Err(ArgError::new(format!(
                    "unexpected argument '{extra}' after {first}"
                )));
            }
            return Ok(Command::Help);
        }
        "--version" | "-V" => {
            if let Some(extra) = iter.next() {
                return Err(ArgError::new(format!(
                    "unexpected argument '{extra}' after {first}"
                )));
            }
            return Ok(Command::Version);
        }
        "run" => {}
        other => {
            return Err(ArgError::new(format!(
                "unknown subcommand '{other}' (expected 'run')"
            )));
        }
    }

    let mut case_dir: Option<PathBuf> = None;
    let mut emit_json = true;
    let mut profile_table = false;
    let mut tlevel_table = false;
    let mut out_dir: Option<PathBuf> = None;
    let mut timestep_mode = TimestepMode::Adaptive;
    let mut max_steps: Option<usize> = None;

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--version" | "-V" => return Ok(Command::Version),
            "--json" => emit_json = true,
            "--no-json" => emit_json = false,
            "--profile-table" => profile_table = true,
            "--tlevel-table" => tlevel_table = true,
            "--out-dir" => {
                let val = iter
                    .next()
                    .ok_or_else(|| ArgError::new("--out-dir requires a directory argument"))?;
                out_dir = Some(PathBuf::from(val));
            }
            "--timestep-mode" => {
                let val = iter.next().ok_or_else(|| {
                    ArgError::new("--timestep-mode requires 'adaptive' or 'fixed'")
                })?;
                timestep_mode = parse_timestep_mode(&val)?;
            }
            "--max-steps" => {
                let val = iter
                    .next()
                    .ok_or_else(|| ArgError::new("--max-steps requires an integer argument"))?;
                max_steps = Some(parse_max_steps(&val)?);
            }
            _ if arg.starts_with("--out-dir=") => {
                let val = &arg["--out-dir=".len()..];
                if val.is_empty() {
                    return Err(ArgError::new("--out-dir requires a non-empty directory"));
                }
                out_dir = Some(PathBuf::from(val));
            }
            _ if arg.starts_with("--timestep-mode=") => {
                let val = &arg["--timestep-mode=".len()..];
                timestep_mode = parse_timestep_mode(val)?;
            }
            _ if arg.starts_with("--max-steps=") => {
                let val = &arg["--max-steps=".len()..];
                max_steps = Some(parse_max_steps(val)?);
            }
            _ if arg.starts_with('-') => {
                return Err(ArgError::new(format!("unknown option '{arg}'")));
            }
            _ => {
                if case_dir.is_some() {
                    return Err(ArgError::new(format!(
                        "unexpected positional argument '{arg}'"
                    )));
                }
                case_dir = Some(PathBuf::from(arg));
            }
        }
    }

    let case_dir =
        case_dir.ok_or_else(|| ArgError::new("missing <CASE_DIR> argument after 'run'"))?;

    Ok(Command::Run(RunArgs {
        case_dir,
        emit_json,
        profile_table,
        tlevel_table,
        out_dir,
        timestep_mode,
        max_steps,
    }))
}

fn parse_timestep_mode(val: &str) -> Result<TimestepMode, ArgError> {
    match val {
        "adaptive" => Ok(TimestepMode::Adaptive),
        "fixed" => Ok(TimestepMode::Fixed),
        _ => Err(ArgError::new(format!(
            "invalid --timestep-mode '{val}' (expected 'adaptive' or 'fixed')"
        ))),
    }
}

fn parse_max_steps(val: &str) -> Result<usize, ArgError> {
    val.parse::<usize>().map_err(|_| {
        ArgError::new(format!(
            "invalid --max-steps '{val}' (expected non-negative integer)"
        ))
    })
}

fn write_output_file(path: PathBuf, content: &str) -> Result<(), CliError> {
    fs::write(&path, content).map_err(|e| CliError::Io {
        path,
        message: e.to_string(),
    })
}

fn execute_run(args: &RunArgs) -> Result<(), CliError> {
    let run = run_case_dir(
        &args.case_dir,
        RunOptions {
            timestep_mode: args.timestep_mode,
            max_steps: args.max_steps,
        },
    )?;

    let json_text = if args.emit_json {
        Some(format_summary_json(&run.summary)?)
    } else {
        None
    };
    let profile_text = if args.profile_table {
        Some(format_profile_table(
            run.summary.time.final_time,
            &run.summary.units.time,
            &run.profile_rows,
        )?)
    } else {
        None
    };
    let tlevel_text = if args.tlevel_table {
        Some(format_tlevel_table(&run.tlevel_rows)?)
    } else {
        None
    };

    if let Some(dir) = &args.out_dir {
        fs::create_dir_all(dir).map_err(|e| CliError::Io {
            path: dir.clone(),
            message: e.to_string(),
        })?;
        if let Some(text) = json_text {
            write_output_file(dir.join("summary.json"), &text)?;
        }
        if let Some(text) = profile_text {
            write_output_file(dir.join("profile.txt"), &text)?;
        }
        if let Some(text) = tlevel_text {
            write_output_file(dir.join("t_level.txt"), &text)?;
        }
    } else {
        if let Some(text) = json_text {
            print!("{text}");
        }
        if let Some(text) = profile_text {
            print!("{text}");
        }
        if let Some(text) = tlevel_text {
            print!("{text}");
        }
    }
    Ok(())
}

fn run_with_args<I>(args: I) -> i32
where
    I: IntoIterator<Item = String>,
{
    match parse_args(args) {
        Ok(Command::Help) => {
            print!("{USAGE}");
            0
        }
        Ok(Command::Version) => {
            println!("hydrus-cli {VERSION}");
            0
        }
        Ok(Command::Run(run_args)) => match execute_run(&run_args) {
            Ok(()) => 0,
            Err(err) => {
                eprintln!("error: {err}");
                err.exit_code()
            }
        },
        Err(err) => {
            eprintln!("error: {err}\n\n{USAGE}");
            2
        }
    }
}

fn main() -> ExitCode {
    let code = run_with_args(std::env::args());
    ExitCode::from(code as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn parses_help_and_version() {
        assert_eq!(parse_args(s(&["hydrus-cli", "--help"])), Ok(Command::Help));
        assert_eq!(parse_args(s(&["hydrus-cli", "-h"])), Ok(Command::Help));
        assert_eq!(
            parse_args(s(&["hydrus-cli", "--version"])),
            Ok(Command::Version)
        );
        assert_eq!(parse_args(s(&["hydrus-cli", "-V"])), Ok(Command::Version));
    }

    #[test]
    fn parses_run_defaults_and_options() {
        let cmd = parse_args(s(&["hydrus-cli", "run", "/tmp/case"])).unwrap();
        assert_eq!(
            cmd,
            Command::Run(RunArgs {
                case_dir: PathBuf::from("/tmp/case"),
                emit_json: true,
                profile_table: false,
                tlevel_table: false,
                out_dir: None,
                timestep_mode: TimestepMode::Adaptive,
                max_steps: None,
            })
        );

        let cmd2 = parse_args(s(&[
            "hydrus-cli",
            "run",
            "/tmp/case",
            "--no-json",
            "--profile-table",
            "--tlevel-table",
            "--out-dir",
            "/tmp/out",
            "--timestep-mode",
            "fixed",
            "--max-steps",
            "42",
        ]))
        .unwrap();
        assert_eq!(
            cmd2,
            Command::Run(RunArgs {
                case_dir: PathBuf::from("/tmp/case"),
                emit_json: false,
                profile_table: true,
                tlevel_table: true,
                out_dir: Some(PathBuf::from("/tmp/out")),
                timestep_mode: TimestepMode::Fixed,
                max_steps: Some(42),
            })
        );
    }

    #[test]
    fn rejects_bad_cli_args_with_exit_code_2() {
        assert_eq!(run_with_args(s(&["hydrus-cli"])), 2);
        assert_eq!(run_with_args(s(&["hydrus-cli", "unknown"])), 2);
        assert_eq!(run_with_args(s(&["hydrus-cli", "run"])), 2);
        assert_eq!(
            run_with_args(s(&["hydrus-cli", "run", "dir", "--bogus"])),
            2
        );
        assert_eq!(
            run_with_args(s(&["hydrus-cli", "run", "dir", "--timestep-mode", "bogus"])),
            2
        );
        assert_eq!(
            run_with_args(s(&["hydrus-cli", "run", "dir", "--max-steps", "abc"])),
            2
        );
    }

    #[test]
    fn out_dir_writes_summary_profile_and_tlevel_files() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let base = std::env::temp_dir().join(format!("hydrus_cli_main_out_{nanos}"));
        let case_dir = base.join("case");
        let out_dir = base.join("out");
        fs::create_dir_all(&case_dir).unwrap();
        fs::write(
            case_dir.join("SELECTOR.IN"),
            "\
Pcp_File_Version=4
*** BLOCK A: BASIC INFORMATION *****************************************
test water
unit test
LUnit TUnit MUnit
cm
hours
kg
lWat lChem lTemp SinkF lRoot ShortO lWDep lScreen AtmBC lEquil
t f f f f f f f f f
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
",
        )
        .unwrap();
        fs::write(
            case_dir.join("PROFILE.DAT"),
            "\
Pcp_File_Version=4
1
test profile
3 0 0 1 x h Mat Lay Beta Axz Bxz Dxz
1 0.0 -10.0 1 1 0.0 1.0 1.0 1.0
2 -1.0 -10.0 1 1 0.0 1.0 1.0 1.0
3 -2.0 -10.0 1 1 0.0 1.0 1.0 1.0
0
",
        )
        .unwrap();

        let code = run_with_args(vec![
            "hydrus-cli".to_string(),
            "run".to_string(),
            case_dir.to_string_lossy().into_owned(),
            "--profile-table".to_string(),
            "--tlevel-table".to_string(),
            "--out-dir".to_string(),
            out_dir.to_string_lossy().into_owned(),
        ]);
        assert_eq!(code, 0);

        let summary = fs::read_to_string(out_dir.join("summary.json")).unwrap();
        let profile = fs::read_to_string(out_dir.join("profile.txt")).unwrap();
        let tlevel = fs::read_to_string(out_dir.join("t_level.txt")).unwrap();
        assert!(summary.contains("\"schema_version\": \"hydrus-cli-summary-v1\""));
        assert!(profile.contains("# PROFILE TABLE"));
        assert!(tlevel.contains("# T_LEVEL TABLE"));

        let _ = fs::remove_dir_all(&base);
    }
}

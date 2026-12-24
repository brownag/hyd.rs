use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "hydrus_cli_e2e_{tag}_{}_{}_{}",
            std::process::id(),
            nanos,
            seq
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, rel: &str, content: &str) {
        fs::write(self.path.join(rel), content).expect("write temp case file");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn cli_bin() -> &'static str {
    env!("CARGO_BIN_EXE_hydrus-cli")
}

fn run_cli(args: &[&str]) -> Output {
    Command::new(cli_bin())
        .args(args)
        .output()
        .expect("spawn hydrus-cli")
}

fn run_cli_case(case_dir: &Path, extra_args: &[&str]) -> Output {
    let case_str = case_dir.to_string_lossy().into_owned();
    let mut args = vec!["run", &case_str];
    args.extend_from_slice(extra_args);
    run_cli(&args)
}

fn stdout_str(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("utf8 stdout")
}

fn stderr_str(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("utf8 stderr")
}

fn assert_exit_code(out: &Output, expected: i32, context: &str) {
    let code = out.status.code().unwrap_or(-1);
    assert_eq!(
        code,
        expected,
        "{context}: expected exit code {expected}, got {code}\nstdout:\n{}\nstderr:\n{}",
        stdout_str(out),
        stderr_str(out)
    );
}

fn assert_json_summary_envelope(json: &str, expected_mode: &str) {
    assert!(
        json.starts_with("{\n") && json.trim_end().ends_with('}'),
        "not a JSON object:\n{json}"
    );
    for needle in [
        "\"schema_version\": \"hydrus-cli-summary-v1\"",
        &format!("\"mode\": \"{expected_mode}\""),
        "\"units\": {",
        "\"domain\": {",
        "\"time\": {",
        "\"balance\": {",
        "\"final_state\": {",
        "\"print_times\": [",
        "\"energy_balance\": ",
    ] {
        assert!(json.contains(needle), "missing '{needle}' in JSON:\n{json}");
    }
    for bad in ["NaN", "inf", "-inf", "Infinity"] {
        assert!(!json.contains(bad), "non-finite marker '{bad}' in JSON");
    }
}

fn count_occurrences(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

struct SelectorSpec<'a> {
    flag_line1: &'a str,
    flag_line2: &'a str,
    n_mat: usize,
    cos_alpha: &'a str,
    top_bc_line: &'a str,
    bot_bc_line: &'a str,
    model_line: &'a str,
    extra_b_lines: &'a str,
    trailing_sections: &'a str,
}

impl Default for SelectorSpec<'_> {
    fn default() -> Self {
        Self {
            flag_line1: "t f f f f f f f f f",
            flag_line2: "f f f f f f",
            n_mat: 1,
            cos_alpha: "1",
            top_bc_line: "f f 1 f",
            bot_bc_line: "f f f f 1 f 0",
            model_line: "0 0",
            extra_b_lines: "",
            trailing_sections: "",
        }
    }
}

fn water_selector(spec: SelectorSpec<'_>) -> String {
    format!(
        "\
Pcp_File_Version=4
*** BLOCK A: BASIC INFORMATION *****************************************
E2E synthetic water deck
cli_e2e test
LUnit TUnit MUnit
cm
hours
kg
lWat lChem lTemp SinkF lRoot ShortO lWDep lScreen AtmBC lEquil
{}
lSnow lHP1 lMeteo lVapor lActiveU lFluxes
{}
NMat NLay CosAlpha
{} 1 {}
*** BLOCK B: WATER FLOW INFORMATION ************************************
MaxIt TolTh TolH
20 0.001 1
TopInf WLayer KodTop InitCond
{}
BotInf qGWLF FreeD SeepF KodBot DrainF hSeep
{}
{}hTab1 hTabN
0.0001 100
Model Hysteresis
{}
thr ths Alfa n Ks l
0.08 0.43 0.015 1.875 0.43 0.5
*** BLOCK C: TIME INFORMATION ******************************************
dt dtMin dtMax DMul DMul2 ItMin ItMax MPL
0.05 0.005 0.2 1.2 0.5 1 20 2
tInit tMax
0 0.4
lPrintD nPrintSteps tPrintInterval lEnter
f 1 0.2 f
TPrint(1...MPL)
0.2 0.4
{}*** END OF INPUT FILE 'SELECTOR.IN' ************************************
",
        spec.flag_line1,
        spec.flag_line2,
        spec.n_mat,
        spec.cos_alpha,
        spec.top_bc_line,
        spec.bot_bc_line,
        spec.extra_b_lines,
        spec.model_line,
        spec.trailing_sections
    )
}

fn water_profile_5_nodes() -> &'static str {
    "\
Pcp_File_Version=4
1
5-node water profile
5 0 0 1 x h Mat Lay Beta Axz Bxz Dxz
1 0.0 -100.0 1 1 0.0 1.0 1.0 1.0
2 -5.0 -100.0 1 1 0.0 1.0 1.0 1.0
3 -10.0 -100.0 1 1 0.0 1.0 1.0 1.0
4 -15.0 -100.0 1 1 0.0 1.0 1.0 1.0
5 -20.0 -100.0 1 1 0.0 1.0 1.0 1.0
0
"
}

fn base_water_case(tag: &str) -> TempDir {
    let dir = TempDir::new(tag);
    dir.write("SELECTOR.IN", &water_selector(SelectorSpec::default()));
    dir.write("PROFILE.DAT", water_profile_5_nodes());
    dir
}

fn assert_water_spec_exit(tag: &str, spec: SelectorSpec<'_>, expected_code: i32, context: &str) {
    let dir = TempDir::new(tag);
    dir.write("SELECTOR.IN", &water_selector(spec));
    dir.write("PROFILE.DAT", water_profile_5_nodes());
    assert_exit_code(&run_cli_case(dir.path(), &[]), expected_code, context);
}

#[test]
fn cli_help_and_version_succeed() {
    for flag in ["--help", "-h"] {
        let out = run_cli(&[flag]);
        assert_exit_code(&out, 0, flag);
        assert!(stdout_str(&out).contains("Usage:\n  hydrus-cli run <CASE_DIR>"));
    }
    for flag in ["--version", "-V"] {
        let out = run_cli(&[flag]);
        assert_exit_code(&out, 0, flag);
        assert!(stdout_str(&out).starts_with("hydrus-cli "));
    }
}

#[test]
fn water_only_fixed_and_adaptive_runs_emit_deterministic_json_and_tables() {
    let case_dir = base_water_case("water_fixed_adaptive");

    let run1 = run_cli_case(case_dir.path(), &[]);
    assert_exit_code(&run1, 0, "water_only adaptive run 1");
    let json1 = stdout_str(&run1);
    assert_json_summary_envelope(&json1, "water_only");
    assert!(json1.contains("\"node_count\": 5"));
    assert!(json1.contains("\"final_time\": 0.4"));
    assert!(json1.contains("\"timestep_mode\": \"adaptive\""));
    assert!(json1.contains("\"temp_min_c\": null"));
    assert!(json1.contains("\"energy_balance\": null"));
    assert_eq!(count_occurrences(&json1, "\"top_head\":"), 2);

    let run2 = run_cli_case(case_dir.path(), &["--json"]);
    assert_exit_code(&run2, 0, "water_only adaptive run 2");
    assert_eq!(
        json1,
        stdout_str(&run2),
        "JSON summary must be deterministic"
    );

    let fixed_out = run_cli_case(
        case_dir.path(),
        &["--timestep-mode", "fixed", "--max-steps", "4"],
    );
    assert_exit_code(&fixed_out, 0, "water_only fixed max-steps");
    let fixed_json = stdout_str(&fixed_out);
    assert_json_summary_envelope(&fixed_json, "water_only");
    assert!(fixed_json.contains("\"timestep_mode\": \"fixed\""));
    assert!(fixed_json.contains("\"accepted_steps\": 4"));

    let out_dir = TempDir::new("water_out_dir");
    let file_out = run_cli_case(
        case_dir.path(),
        &[
            "--profile-table",
            "--tlevel-table",
            "--out-dir",
            &out_dir.path().to_string_lossy(),
        ],
    );
    assert_exit_code(&file_out, 0, "water_only out-dir");
    assert!(stdout_str(&file_out).is_empty());

    let summary_file = fs::read_to_string(out_dir.path().join("summary.json")).unwrap();
    let profile_file = fs::read_to_string(out_dir.path().join("profile.txt")).unwrap();
    let tlevel_file = fs::read_to_string(out_dir.path().join("t_level.txt")).unwrap();
    assert_eq!(summary_file, json1);
    assert!(profile_file.contains("# PROFILE TABLE (final t = 0.4 hours)"));
    assert!(profile_file.contains("N/A"));
    assert!(tlevel_file.contains("# T_LEVEL TABLE"));

    let stdout_tables = run_cli_case(
        case_dir.path(),
        &["--no-json", "--profile-table", "--tlevel-table"],
    );
    assert_exit_code(&stdout_tables, 0, "water_only stdout tables");
    let tables_text = stdout_str(&stdout_tables);
    assert!(!tables_text.contains("\"schema_version\""));
    assert!(tables_text.contains("# PROFILE TABLE"));
    assert!(tables_text.contains("# T_LEVEL TABLE"));
}

#[test]
fn water_only_atmospheric_free_drainage_runs_end_to_end() {
    let dir = TempDir::new("water_atm_freed");
    dir.write(
        "SELECTOR.IN",
        &water_selector(SelectorSpec {
            flag_line1: "t f f f f f f f t f",
            top_bc_line: "t f -4 f",
            bot_bc_line: "f f t f -5 f 0",
            ..SelectorSpec::default()
        }),
    );
    dir.write("PROFILE.DAT", water_profile_5_nodes());
    dir.write(
        "ATMOSPH.IN",
        "\
Pcp_File_Version=4
*** BLOCK I: ATMOSPHERIC INFORMATION ***********************************
MaxAL
2
DailyVar SinusVar lLAI lBCCycles lInterc
f f f f f
hCritS
0
tAtm Prec rSoil rRoot hCritA rB hB ht
0.2 0.01 0.0 0.0 10000 0 0 0
0.4 0.0 0.005 0.0 10000 0 0 0
end
",
    );

    let out = run_cli_case(dir.path(), &["--profile-table", "--tlevel-table"]);
    assert_exit_code(&out, 0, "water_only atmospheric free drainage");
    let text = stdout_str(&out);
    assert_json_summary_envelope(text.split("# PROFILE TABLE").next().unwrap(), "water_only");
    assert!(text.contains("\"final_time\": 0.4"));
    assert_eq!(count_occurrences(&text, "\"top_head\":"), 2);
    assert!(text.contains("# PROFILE TABLE"));
    assert!(text.contains("# T_LEVEL TABLE"));
}

#[test]
fn water_only_atmospheric_wlayer_false_sheds_runoff_and_recovers_to_evaporation() {
    let dir = TempDir::new("water_atm_runoff");
    dir.write(
        "SELECTOR.IN",
        &water_selector(SelectorSpec {
            flag_line1: "t f f f f f f f t f",
            top_bc_line: "t f -4 f",
            bot_bc_line: "f f t f -5 f 0",
            ..SelectorSpec::default()
        }),
    );
    dir.write("PROFILE.DAT", water_profile_5_nodes());
    dir.write(
        "ATMOSPH.IN",
        "\
Pcp_File_Version=4
*** BLOCK I: ATMOSPHERIC INFORMATION ***********************************
MaxAL
2
DailyVar SinusVar lLAI lBCCycles lInterc
f f f f f
hCritS
0
tAtm Prec rSoil rRoot hCritA rB hB ht
0.2 50.0 0.0 0.0 10000 0 0 0
0.4 0.0 0.05 0.0 10000 0 0 0
end
",
    );

    let out = run_cli_case(dir.path(), &["--tlevel-table"]);
    assert_exit_code(&out, 0, "water_only atmospheric WLayer=false runoff");
    let text = stdout_str(&out);
    let tlevel = text
        .split("# T_LEVEL TABLE")
        .nth(1)
        .expect("missing T_LEVEL TABLE");
    let rows: Vec<Vec<&str>> = tlevel
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("Time"))
        .map(|l| l.split_whitespace().collect())
        .collect();
    assert!(!rows.is_empty(), "expected T_LEVEL rows");
    // Columns: 0=Time, 1=dt, 2=Iter, 3=KodTop, 4=hTop, 5=vTop, 6=vBot, 7=StorageChg.
    // Intense rain (50 > Ks) must trigger ponded head (KodTop == 4) during [0, 0.2],
    // and WLayer=false must shed runoff and transition back to atmospheric flux (-4)
    // once evaporation starts in (0.2, 0.4].
    let saw_ponded_during_rain = rows.iter().any(|cols| {
        let t: f64 = cols[0].parse().unwrap();
        t <= 0.2 + 1e-9 && cols[3] == "4"
    });
    let final_row = rows.last().unwrap();
    let final_h_top: f64 = final_row[4].parse().unwrap();
    assert!(
        saw_ponded_during_rain,
        "expected ponded mode (KodTop=4) during intense rain, got rows: {rows:?}"
    );
    assert_eq!(
        final_row[3], "-4",
        "expected WLayer=false to recover to AtmosphericFlux (-4) under evaporation, got: {final_row:?}"
    );
    assert!(
        final_h_top < 0.0,
        "expected negative top head after runoff + evaporation, got {final_h_top}"
    );
}

#[test]
fn committed_heat_only_cases_run_end_to_end() {
    let root = repo_root();
    for case_name in [
        "heat_dir_top_dir_bot_default",
        "heat_flux_top_dir_bot_campbell",
    ] {
        let case_dir = root.join("reference/heat_fortran/cases").join(case_name);
        let out = run_cli_case(&case_dir, &[]);
        assert_exit_code(&out, 0, case_name);
        let json = stdout_str(&out);
        assert_json_summary_envelope(&json, "heat_only");
        assert!(
            json.contains("\"final_time\": 24.0"),
            "{case_name}:\n{json}"
        );
        assert!(json.contains("\"energy_balance\": null"));
        assert!(!json.contains("\"temp_min_c\": null"));
        assert_eq!(count_occurrences(&json, "\"top_temp_c\":"), 3);
    }
}

#[test]
fn committed_vapor_coupled_cases_run_end_to_end() {
    let root = repo_root();
    for case_name in ["vapor_free_drainage_on", "vapor_heatbc_df_on"] {
        let case_dir = root.join("reference/vapor_fortran/cases").join(case_name);
        let out = run_cli_case(&case_dir, &[]);
        assert_exit_code(&out, 0, case_name);
        let json = stdout_str(&out);
        assert_json_summary_envelope(&json, "vapor_coupled");
        assert!(
            json.contains("\"final_time\": 240.0"),
            "{case_name}:\n{json}"
        );
        assert!(json.contains("\"energy_balance\": null"));
        assert!(!json.contains("\"temp_min_c\": null"));
        assert_eq!(count_occurrences(&json, "\"top_temp_c\":"), 4);
    }
}

#[test]
fn committed_vapor_met_bare_soil_on_runs_end_to_end() {
    let case_dir = repo_root().join("reference/vapor_fortran/cases/vapor_met_bare_soil_on");
    let run1 = run_cli_case(&case_dir, &[]);
    assert_exit_code(&run1, 0, "vapor_met_bare_soil_on run 1");
    let json1 = stdout_str(&run1);
    assert_json_summary_envelope(&json1, "vapor_met");
    assert!(json1.contains("\"node_count\": 41"));
    assert!(json1.contains("\"final_time\": 240.0"));
    assert!(json1.contains("\"energy_balance\": null"));
    assert_eq!(count_occurrences(&json1, "\"top_temp_c\":"), 10);

    let out_dir = TempDir::new("vapor_met_out");
    let run2 = run_cli_case(
        &case_dir,
        &[
            "--profile-table",
            "--tlevel-table",
            "--out-dir",
            &out_dir.path().to_string_lossy(),
        ],
    );
    assert_exit_code(&run2, 0, "vapor_met_bare_soil_on out-dir");
    assert!(stdout_str(&run2).is_empty());
    let summary2 = fs::read_to_string(out_dir.path().join("summary.json")).unwrap();
    let profile2 = fs::read_to_string(out_dir.path().join("profile.txt")).unwrap();
    let tlevel2 = fs::read_to_string(out_dir.path().join("t_level.txt")).unwrap();
    assert_eq!(summary2, json1, "vapor_met JSON must be deterministic");
    assert!(profile2.contains("# PROFILE TABLE (final t = 240 hours)"));
    assert!(!profile2.contains("N/A"));
    assert!(tlevel2.contains("# T_LEVEL TABLE"));
    assert_eq!(tlevel2.lines().count(), 12);
}

#[test]
fn committed_vapor_met_enbal_bare_soil_on_runs_end_to_end() {
    let case_dir = repo_root().join("reference/vapor_fortran/cases/vapor_met_enbal_bare_soil_on");
    let run1 = run_cli_case(&case_dir, &[]);
    assert_exit_code(&run1, 0, "vapor_met_enbal_bare_soil_on run 1");
    let json1 = stdout_str(&run1);
    assert_json_summary_envelope(&json1, "vapor_met_enbal");
    assert!(json1.contains("\"node_count\": 41"));
    assert!(json1.contains("\"final_time\": 240.0"));
    assert!(!json1.contains("\"energy_balance\": null"));
    for field in [
        "\"last_rns\":",
        "\"last_rnl\":",
        "\"last_rn\":",
        "\"last_sens_flux\":",
        "\"last_lat_evap\":",
        "\"last_heat_fl\":",
        "\"last_balance\":",
    ] {
        assert!(json1.contains(field), "missing {field} in:\n{json1}");
    }
    assert_eq!(count_occurrences(&json1, "\"top_temp_c\":"), 10);

    let out_dir = TempDir::new("vapor_met_enbal_out");
    let run2 = run_cli_case(
        &case_dir,
        &[
            "--profile-table",
            "--tlevel-table",
            "--out-dir",
            &out_dir.path().to_string_lossy(),
        ],
    );
    assert_exit_code(&run2, 0, "vapor_met_enbal_bare_soil_on out-dir");
    assert!(stdout_str(&run2).is_empty());
    let summary2 = fs::read_to_string(out_dir.path().join("summary.json")).unwrap();
    let profile2 = fs::read_to_string(out_dir.path().join("profile.txt")).unwrap();
    let tlevel2 = fs::read_to_string(out_dir.path().join("t_level.txt")).unwrap();
    assert_eq!(
        summary2, json1,
        "vapor_met_enbal JSON must be deterministic"
    );
    assert!(profile2.contains("# PROFILE TABLE (final t = 240 hours)"));
    assert!(tlevel2.contains("# T_LEVEL TABLE"));
    assert_eq!(tlevel2.lines().count(), 12);
}

fn assert_committed_m7_m8_case(
    parent_rel: &str,
    case_name: &str,
    expected_mode: &str,
    expected_material_count: usize,
    expected_final_time: &str,
    expected_print_times: usize,
) {
    let case_dir = repo_root().join(parent_rel).join(case_name);
    let run1 = run_cli_case(&case_dir, &[]);
    assert_exit_code(&run1, 0, &format!("{case_name} adaptive run 1"));
    let json1 = stdout_str(&run1);
    assert_json_summary_envelope(&json1, expected_mode);
    assert!(
        json1.contains("\"node_count\": 21"),
        "{case_name} missing node_count=21:\n{json1}"
    );
    assert!(
        json1.contains(&format!("\"material_count\": {expected_material_count}")),
        "{case_name} missing material_count={expected_material_count}:\n{json1}"
    );
    assert!(
        json1.contains(&format!("\"final_time\": {expected_final_time}")),
        "{case_name} missing final_time={expected_final_time}:\n{json1}"
    );
    assert!(
        json1.contains("\"timestep_mode\": \"adaptive\""),
        "{case_name} missing adaptive timestep_mode:\n{json1}"
    );
    assert!(
        json1.contains("\"temp_min_c\": null"),
        "{case_name} expected temp_min_c=null:\n{json1}"
    );
    assert!(
        json1.contains("\"energy_balance\": null"),
        "{case_name} expected energy_balance=null:\n{json1}"
    );
    assert_eq!(
        count_occurrences(&json1, "\"top_head\":"),
        expected_print_times,
        "{case_name} print_times count mismatch:\n{json1}"
    );

    let out_dir = TempDir::new(&format!("{case_name}_out"));
    let run2 = run_cli_case(
        &case_dir,
        &[
            "--profile-table",
            "--tlevel-table",
            "--out-dir",
            &out_dir.path().to_string_lossy(),
        ],
    );
    assert_exit_code(&run2, 0, &format!("{case_name} out-dir"));
    assert!(stdout_str(&run2).is_empty(), "{case_name} out-dir stdout");

    let summary2 = fs::read_to_string(out_dir.path().join("summary.json")).unwrap();
    let profile2 = fs::read_to_string(out_dir.path().join("profile.txt")).unwrap();
    let tlevel2 = fs::read_to_string(out_dir.path().join("t_level.txt")).unwrap();
    assert_eq!(summary2, json1, "{case_name} JSON must be deterministic");
    assert!(
        profile2.contains("# PROFILE TABLE"),
        "{case_name} missing profile header"
    );
    assert!(
        profile2.contains("N/A"),
        "{case_name} expected N/A temperature in profile table"
    );
    assert!(
        tlevel2.contains("# T_LEVEL TABLE"),
        "{case_name} missing tlevel header"
    );
    assert_eq!(
        tlevel2.lines().count(),
        expected_print_times + 2,
        "{case_name} tlevel line count mismatch"
    );
}

#[test]
fn committed_hysteresis_cases_run_end_to_end() {
    for (case_name, final_time, mpl) in [
        ("hyst_cycle_i1", "18.0", 8),
        ("hyst_cycle_i2", "18.0", 8),
        ("hyst_cycle_i3_air", "24.0", 10),
        ("hyst_cycle_i3_noair", "15.0", 6),
        ("hyst_drain_i1", "24.0", 4),
        ("hyst_imbib_i1", "24.0", 4),
        ("hyst_imbib_i2", "24.0", 4),
    ] {
        assert_committed_m7_m8_case(
            "reference/hysteresis_fortran/cases",
            case_name,
            "water_hysteresis",
            1,
            final_time,
            mpl,
        );
    }
}

#[test]
fn committed_dual_porosity_cases_run_end_to_end() {
    for (case_name, material_count, final_time, mpl) in [
        ("dp_1_model6_wetting", 1, "4.0", 4),
        ("dp_2_model6_drainage", 1, "6.0", 4),
        ("dp_3_model6_zero_exchange", 1, "4.0", 4),
        ("dp_4_model7_head_exchange", 1, "3.0", 6),
        ("dp_5_model7_kssim_zero", 1, "4.0", 4),
        ("dp_6_initw_layered", 2, "4.0", 4),
        ("dp_7_retry_step", 1, "2.0", 2),
    ] {
        assert_committed_m7_m8_case(
            "reference/dual_porosity_fortran/cases",
            case_name,
            "water_dual_porosity",
            material_count,
            final_time,
            mpl,
        );
    }
}

#[test]
fn cli_usage_errors_return_exit_code_2() {
    let cases: &[&[&str]] = &[
        &[],
        &["bogus-subcommand"],
        &["run"],
        &["run", "/tmp/case", "--unknown-flag"],
        &["run", "/tmp/case", "--timestep-mode", "invalid"],
        &["run", "/tmp/case", "--max-steps", "not-a-number"],
        &["run", "/tmp/case", "extra-positional"],
        &["--help", "extra"],
    ];
    for args in cases {
        let out = run_cli(args);
        assert_exit_code(&out, 2, &format!("args={args:?}"));
        assert!(stderr_str(&out).contains("error:"));
    }
}

#[test]
fn io_errors_return_exit_code_3() {
    let missing_dir = std::env::temp_dir().join("hydrus_cli_e2e_definitely_missing_case_dir");
    let out = run_cli_case(&missing_dir, &[]);
    assert_exit_code(&out, 3, "missing case directory");
    assert!(stderr_str(&out).contains("I/O error"));

    let incomplete = TempDir::new("missing_profile");
    incomplete.write("SELECTOR.IN", &water_selector(SelectorSpec::default()));
    let out2 = run_cli_case(incomplete.path(), &[]);
    assert_exit_code(&out2, 3, "missing PROFILE.DAT");
    assert!(stderr_str(&out2).contains("PROFILE.DAT"));
}

#[test]
fn deck_parse_and_missing_auxiliary_file_errors_return_exit_code_4() {
    let bad_syntax = TempDir::new("bad_selector");
    bad_syntax.write("SELECTOR.IN", "not a valid hydrus selector deck");
    bad_syntax.write("PROFILE.DAT", water_profile_5_nodes());
    let out = run_cli_case(bad_syntax.path(), &[]);
    assert_exit_code(&out, 4, "malformed SELECTOR.IN");
    assert!(stderr_str(&out).contains("deck error"));

    let missing_atm = TempDir::new("missing_atmosph");
    missing_atm.write(
        "SELECTOR.IN",
        &water_selector(SelectorSpec {
            flag_line1: "t f f f f f f f t f",
            top_bc_line: "t f -4 f",
            bot_bc_line: "f f t f -5 f 0",
            ..SelectorSpec::default()
        }),
    );
    missing_atm.write("PROFILE.DAT", water_profile_5_nodes());
    let out_atm = run_cli_case(missing_atm.path(), &[]);
    assert_exit_code(&out_atm, 4, "AtmBC=t missing ATMOSPH.IN");
    assert!(stderr_str(&out_atm).contains("ATMOSPH.IN"));

    let missing_meteo = TempDir::new("missing_meteo");
    let met_dir = repo_root().join("reference/vapor_fortran/cases/vapor_met_bare_soil_on");
    missing_meteo.write(
        "SELECTOR.IN",
        &fs::read_to_string(met_dir.join("SELECTOR.IN")).unwrap(),
    );
    missing_meteo.write(
        "PROFILE.DAT",
        &fs::read_to_string(met_dir.join("PROFILE.DAT")).unwrap(),
    );
    missing_meteo.write(
        "ATMOSPH.IN",
        &fs::read_to_string(met_dir.join("ATMOSPH.IN")).unwrap(),
    );
    let out_met = run_cli_case(missing_meteo.path(), &[]);
    assert_exit_code(&out_met, 4, "lMeteo=t missing Meteo.in");
    assert!(stderr_str(&out_met).contains("Meteo.in"));
}

#[test]
fn committed_2node_smoke_and_lchem_cases_return_exit_code_5() {
    let root = repo_root();

    let smoke_dir = root.join("reference/fortran_reference/smoke");
    let smoke_out = run_cli_case(&smoke_dir, &[]);
    assert_exit_code(&smoke_out, 5, "2-node smoke case");
    assert!(
        stderr_str(&smoke_out).contains("at least 3 nodes"),
        "stderr:\n{}",
        stderr_str(&smoke_out)
    );

    let solute_dir = root.join("reference/fortran_reference/solute/example3");
    let solute_out = run_cli_case(&solute_dir, &[]);
    assert_exit_code(&solute_out, 5, "lChem=t solute example3");
    assert!(
        stderr_str(&solute_out).contains("lChem"),
        "stderr:\n{}",
        stderr_str(&solute_out)
    );
}

#[test]
fn unsupported_flags_and_boundaries_return_exit_code_5() {
    let root = repo_root();
    let heat_dir = root.join("reference/heat_fortran/cases/heat_dir_top_dir_bot_default");
    let met_dir = root.join("reference/vapor_fortran/cases/vapor_met_bare_soil_on");

    // 1. lWat = false
    assert_water_spec_exit(
        "unsup_lwat",
        SelectorSpec {
            flag_line1: "f f f f f f f f f f",
            ..SelectorSpec::default()
        },
        5,
        "lWat=f",
    );

    // 2. lSnow = true (with lTemp = true so INPUT.FOR does not clear lSnow)
    let d_snow = TempDir::new("unsup_lsnow");
    let heat_sel = fs::read_to_string(heat_dir.join("SELECTOR.IN")).unwrap();
    d_snow.write(
        "SELECTOR.IN",
        &heat_sel.replacen(
            "lSnow lHP1 lMeteo lVapor lActiveU lFluxes\nf f f f f f",
            "lSnow lHP1 lMeteo lVapor lActiveU lFluxes\nt f f f f f",
            1,
        ),
    );
    d_snow.write(
        "PROFILE.DAT",
        &fs::read_to_string(heat_dir.join("PROFILE.DAT")).unwrap(),
    );
    assert_exit_code(&run_cli_case(d_snow.path(), &[]), 5, "lSnow=t");

    // 3. lWDep = true
    assert_water_spec_exit(
        "unsup_lwdep",
        SelectorSpec {
            flag_line1: "t f f f f f t f f f",
            ..SelectorSpec::default()
        },
        5,
        "lWDep=t",
    );

    // 4. lRoot = true (with valid RootIn section)
    assert_water_spec_exit(
        "unsup_lroot",
        SelectorSpec {
            flag_line1: "t f f f t f f f f f",
            trailing_sections: "\
*** BLOCK D: ROOT GROWTH INFORMATION ***********************************
iRootIn
2
iRFak tRMin tRMed tRHarv xRMin xRMed xRMax tRPeriod
0 0 0 1 0 0 10 365
",
            ..SelectorSpec::default()
        },
        5,
        "lRoot=t",
    );

    // 5. SinkF = true (with valid SinkIn section)
    assert_water_spec_exit(
        "unsup_sinkf",
        SelectorSpec {
            flag_line1: "t f f t f f f f f f",
            trailing_sections: "\
*** BLOCK G: ROOT WATER UPTAKE INFORMATION *****************************
iMoSink OmegaC
0 1.0
P0 P2H P2L P3 r2H r2L
-10 -200 -800 -8000 0.5 0.1
POptm(1...NMat)
-25
",
            ..SelectorSpec::default()
        },
        5,
        "SinkF=t",
    );

    // 6. WLayer = true
    assert_water_spec_exit(
        "unsup_wlayer",
        SelectorSpec {
            top_bc_line: "f t 1 f",
            ..SelectorSpec::default()
        },
        5,
        "WLayer=t",
    );

    // 7. KodTop = 0 (lVarBC)
    assert_water_spec_exit(
        "unsup_kodtop0",
        SelectorSpec {
            top_bc_line: "f f 0 f",
            ..SelectorSpec::default()
        },
        5,
        "KodTop=0",
    );

    // 8. DrainF = true (with valid drain block)
    assert_water_spec_exit(
        "unsup_drainf",
        SelectorSpec {
            bot_bc_line: "f f f f -1 t 0",
            extra_b_lines: "\
iPosDr
1
zBotDr rSpacing Entres
-50 100 10
KDr
1.0
",
            ..SelectorSpec::default()
        },
        5,
        "DrainF=t",
    );

    // 9. iModel = 8 (dual permeability, permanently rejected)
    assert_water_spec_exit(
        "unsup_imodel8",
        SelectorSpec {
            model_line: "8 0",
            ..SelectorSpec::default()
        },
        5,
        "iModel=8",
    );

    // 10. SeepF = true
    assert_water_spec_exit(
        "unsup_seepf",
        SelectorSpec {
            bot_bc_line: "f f f t -2 f 0",
            ..SelectorSpec::default()
        },
        5,
        "SeepF=t",
    );

    // 11. qGWLF = true
    assert_water_spec_exit(
        "unsup_qgwlf",
        SelectorSpec {
            bot_bc_line: "f t f f -7 f 0",
            extra_b_lines: "\
GWL0L Aqh Bqh
0 -0.1 -0.01
",
            ..SelectorSpec::default()
        },
        5,
        "qGWLF=t",
    );

    // 12. ATMOSPH.IN lDayVar = true
    let d_dayvar = TempDir::new("unsup_dayvar");
    d_dayvar.write(
        "SELECTOR.IN",
        &water_selector(SelectorSpec {
            flag_line1: "t f f f f f f f t f",
            top_bc_line: "t f -4 f",
            bot_bc_line: "f f t f -5 f 0",
            ..SelectorSpec::default()
        }),
    );
    d_dayvar.write("PROFILE.DAT", water_profile_5_nodes());
    d_dayvar.write(
        "ATMOSPH.IN",
        "\
Pcp_File_Version=4
*** BLOCK I: ATMOSPHERIC INFORMATION ***********************************
MaxAL
1
DailyVar SinusVar lLAI lBCCycles lInterc
t f f f f
hCritS
0
tAtm Prec rSoil rRoot hCritA rB hB ht
0.2 0.0 0.0 0.0 10000 0 0 0
end
",
    );
    assert_exit_code(
        &run_cli_case(d_dayvar.path(), &[]),
        5,
        "ATMOSPH.IN lDayVar=t",
    );

    // 13. Meteo.in iRadiation = 2
    let d_irad = TempDir::new("unsup_iradiation");
    d_irad.write(
        "SELECTOR.IN",
        &fs::read_to_string(met_dir.join("SELECTOR.IN")).unwrap(),
    );
    d_irad.write(
        "PROFILE.DAT",
        &fs::read_to_string(met_dir.join("PROFILE.DAT")).unwrap(),
    );
    d_irad.write(
        "ATMOSPH.IN",
        &fs::read_to_string(met_dir.join("ATMOSPH.IN")).unwrap(),
    );
    let meteo_text = fs::read_to_string(met_dir.join("Meteo.in")).unwrap();
    d_irad.write("Meteo.in", &meteo_text.replacen("10 1 f", "10 2 f", 1));
    assert_exit_code(
        &run_cli_case(d_irad.path(), &[]),
        5,
        "Meteo.in iRadiation=2",
    );

    // 14. lMeteo = true && lVapor = false
    let d_met_novap = TempDir::new("unsup_met_novapor");
    let met_sel = fs::read_to_string(met_dir.join("SELECTOR.IN")).unwrap();
    d_met_novap.write(
        "SELECTOR.IN",
        &met_sel.replacen("f f t t f f", "f f t f f f", 1),
    );
    d_met_novap.write(
        "PROFILE.DAT",
        &fs::read_to_string(met_dir.join("PROFILE.DAT")).unwrap(),
    );
    d_met_novap.write(
        "ATMOSPH.IN",
        &fs::read_to_string(met_dir.join("ATMOSPH.IN")).unwrap(),
    );
    d_met_novap.write("Meteo.in", &meteo_text);
    assert_exit_code(
        &run_cli_case(d_met_novap.path(), &[]),
        5,
        "lMeteo=t with lVapor=f",
    );

    // 15. Hysteresis + heat (iHyst=1, lTemp=true)
    let heat_prof = fs::read_to_string(heat_dir.join("PROFILE.DAT")).unwrap();
    let d_hyst_heat = TempDir::new("unsup_hyst_heat");
    d_hyst_heat.write(
        "SELECTOR.IN",
        &heat_sel.replacen(
            "Model Hysteresis\n0 0\nthr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 0.43 0.5",
            "Model Hysteresis\n0 1\nIKappa\n-1\nthr thsD AlfaD n Ks l thsM thsW AlfaW KsW\n0.08 0.43 0.025 1.8 1.5 0.5 0.43 0.36 0.05 0.9",
            1,
        ),
    );
    d_hyst_heat.write("PROFILE.DAT", &heat_prof);
    let out_hyst_heat = run_cli_case(d_hyst_heat.path(), &[]);
    assert_exit_code(&out_hyst_heat, 5, "hysteresis + heat");
    assert!(
        stderr_str(&out_hyst_heat).contains("hysteresis"),
        "stderr:\n{}",
        stderr_str(&out_hyst_heat)
    );

    // 16. Dual-porosity + heat (iModel=6, lTemp=true)
    let d_dp_heat = TempDir::new("unsup_dp_heat");
    d_dp_heat.write(
        "SELECTOR.IN",
        &heat_sel.replacen(
            "Model Hysteresis\n0 0\nthr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 0.43 0.5",
            "Model Hysteresis\n6 0\nthr ths Alfa n Ks l QrIm QsIm Omega\n0.08 0.43 0.015 1.875 0.43 0.5 0.05 0.25 0.1",
            1,
        ),
    );
    d_dp_heat.write("PROFILE.DAT", &heat_prof);
    let out_dp_heat = run_cli_case(d_dp_heat.path(), &[]);
    assert_exit_code(&out_dp_heat, 5, "dual-porosity + heat");
    assert!(
        stderr_str(&out_dp_heat).contains("dual-porosity"),
        "stderr:\n{}",
        stderr_str(&out_dp_heat)
    );

    // 17. Hysteresis + dual-porosity (iModel=6, iHyst=1)
    let d_hyst_dp = TempDir::new("unsup_hyst_dp");
    d_hyst_dp.write(
        "SELECTOR.IN",
        &water_selector(SelectorSpec::default()).replacen(
            "Model Hysteresis\n0 0\nthr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 0.43 0.5",
            "Model Hysteresis\n6 1\nIKappa\n-1\nthr thsD AlfaD n Ks l thsM thsW AlfaW KsW\n0.08 0.43 0.025 1.8 1.5 0.5 0.43 0.36 0.05 0.9",
            1,
        ),
    );
    d_hyst_dp.write("PROFILE.DAT", water_profile_5_nodes());
    let out_hyst_dp = run_cli_case(d_hyst_dp.path(), &[]);
    assert_exit_code(&out_hyst_dp, 5, "hysteresis + dual-porosity");
    assert!(
        stderr_str(&out_hyst_dp).contains("iModel=6"),
        "stderr:\n{}",
        stderr_str(&out_hyst_dp)
    );

    // 18. NMat > 1 with heat (NMat=2, lTemp=true)
    let d_heat_nmat2 = TempDir::new("unsup_heat_nmat2");
    d_heat_nmat2.write(
        "SELECTOR.IN",
        &heat_sel
            .replacen("NMat NLay CosAlpha\n1 1 1", "NMat NLay CosAlpha\n2 1 1", 1)
            .replacen(
                "thr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 0.43 0.5",
                "thr ths Alfa n Ks l\n0.08 0.43 0.015 1.875 0.43 0.5\n0.05 0.38 0.020 1.600 0.20 0.5",
                1,
            )
            .replacen(
                "0.5 0.2 0.0 0.3 0.5 0.1 1.0 1.0 1.0",
                "0.5 0.2 0.0 0.3 0.5 0.1 1.0 1.0 1.0\n0.5 0.2 0.0 0.3 0.5 0.1 1.0 1.0 1.0",
                1,
            ),
    );
    d_heat_nmat2.write("PROFILE.DAT", &heat_prof);
    let out_heat_nmat2 = run_cli_case(d_heat_nmat2.path(), &[]);
    assert_exit_code(&out_heat_nmat2, 5, "NMat > 1 with heat");
    assert!(
        stderr_str(&out_heat_nmat2).contains("NMat"),
        "stderr:\n{}",
        stderr_str(&out_heat_nmat2)
    );
}

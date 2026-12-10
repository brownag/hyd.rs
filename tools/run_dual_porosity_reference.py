#!/usr/bin/env python3
"""Produce source-matched dual-porosity (iDualPor=1,2) fixtures from the pinned Fortran build."""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CASES = ROOT / "reference/dual_porosity_fortran/cases"
FIXTURES = ROOT / "reference/dual_porosity_fortran/fixtures"
DEFAULT_BUILD = ROOT / ".development/35.9.1/reference-build"

EXPECTED_CASES = (
    "dp_1_model6_wetting",
    "dp_2_model6_drainage",
    "dp_3_model6_zero_exchange",
    "dp_4_model7_head_exchange",
    "dp_5_model7_kssim_zero",
    "dp_6_initw_layered",
    "dp_7_retry_step",
)

TIME_RE = re.compile(r"^\s*Time:\s*(\S+)\s*$", re.I)
BAL_TIME_RE = re.compile(r"^\s*Time\s+\[T\]\s+(\S+)\s*$", re.I)
CALC_TIME_RE = re.compile(r"^\s*Calculation time \[sec\]\s+(\S+)\s*$", re.I)

BAL_PATTERNS = [
    ("area", re.compile(r"^\s*Area\s+\[L\]\s+(.*)$", re.I)),
    ("w_volume", re.compile(r"^\s*W-volume\s+\[L\]\s+(.*)$", re.I)),
    ("w_volume_im", re.compile(r"^\s*W-volumeI\s*\[L\]\s+(.*)$", re.I)),
    ("in_flow", re.compile(r"^\s*In-flow\s+\[L/T\]\s+(.*)$", re.I)),
    ("h_mean", re.compile(r"^\s*h\s+Mean\s+\[L\]\s+(.*)$", re.I)),
    ("top_flux", re.compile(r"^\s*Top\s+Flux\s+\[L/T\]\s+(.*)$", re.I)),
    ("bot_flux", re.compile(r"^\s*Bot\s+Flux\s+\[L/T\]\s+(.*)$", re.I)),
    ("wat_bal_t", re.compile(r"^\s*WatBalT\s+\[L\]\s+(.*)$", re.I)),
    ("wat_bal_r", re.compile(r"^\s*WatBalR\s+\[%\]\s+(.*)$", re.I)),
]

T_LEVEL_FORMAT_170 = "format 170: f13.4,11e13.5,2e13.5,5e13.5,i7,e13.5,f11.3"
T_LEVEL_HEADER_RE = re.compile(
    r"^\s*Time\s+rTop\s+rRoot\s+vTop\s+vRoot\s+vBot\b.*\bTLevel\b.*\bSnowLayer\s*$"
)
T_LEVEL_FIELDS = (
    ("time", 0, 13, "float"),
    ("r_top", 13, 26, "float"),
    ("r_root", 26, 39, "float"),
    ("v_top", 39, 52, "float"),
    ("v_root", 52, 65, "float"),
    ("v_bot", 65, 78, "float"),
    ("sum_r_top", 78, 91, "float"),
    ("sum_r_root", 91, 104, "float"),
    ("sum_v_top", 104, 117, "float"),
    ("sum_v_root", 117, 130, "float"),
    ("sum_v_bot", 130, 143, "float"),
    ("h_top", 143, 156, "float"),
    ("h_root", 156, 169, "float"),
    ("h_bot", 169, 182, "float"),
    ("run_off", 182, 195, "float"),
    ("sum_run_off", 195, 208, "float"),
    ("volume", 208, 221, "float"),
    ("sum_infil", 221, 234, "float"),
    ("sum_evap", 234, 247, "float"),
    ("t_level", 247, 254, "int"),
    ("cum_wtrans", 254, 267, "float"),
    ("snow_layer", 267, 278, "float"),
)
T_LEVEL_ROW_WIDTH = 278

RUN_INF_HEADER_RE = re.compile(
    r"^\s*TLevel\s+Time\s+dt\s+Iter\s+ItCum\s+KodT\s+KodB\s+Convergency\s*$"
)
RUN_INF_WIDTHS = (9, 15, 13, 5, 9, 6, 6, 6)

NOD_INF_DUAL_POR_HEADER_RE = re.compile(
    r"^\s*Node\s+Depth\s+Head\s+Moisture\s+WTrans\s+Im\.Moist\.\s+Flux\b"
)


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def finite_number(text: str, label: str) -> float:
    try:
        value = float(text.replace("D", "E").replace("d", "e"))
    except ValueError as exc:
        raise ValueError(f"malformed {label} field {text!r}") from exc
    if not math.isfinite(value):
        raise ValueError(f"nonfinite {label} field {text!r}")
    return value


def parse_fortran_bool(token: str, label: str) -> bool:
    lowered = token.strip().lower()
    if lowered in ("t", ".true.", "true"):
        return True
    if lowered in ("f", ".false.", "false"):
        return False
    raise ValueError(f"invalid Fortran boolean {token!r} for {label}")


def validate_dual_porosity_selector(selector_text: str) -> dict:
    """Validate water-only iModel in {6, 7}, iHyst == 0 in SELECTOR.IN."""
    lines = selector_text.splitlines()

    def next_data_line(header_prefix: str) -> str:
        for idx, line in enumerate(lines):
            if line.strip().startswith(header_prefix):
                if idx + 1 >= len(lines):
                    raise ValueError(f"missing data line after {header_prefix!r}")
                return lines[idx + 1].strip()
        raise ValueError(f"missing header {header_prefix!r} in SELECTOR.IN")

    flags1 = next_data_line("lWat ").split()
    if len(flags1) < 10:
        raise ValueError(f"truncated process-flag row in SELECTOR.IN: {flags1!r}")
    l_wat = parse_fortran_bool(flags1[0], "lWat")
    l_chem = parse_fortran_bool(flags1[1], "lChem")
    l_temp = parse_fortran_bool(flags1[2], "lTemp")
    l_wdep = parse_fortran_bool(flags1[6], "lWDep")
    atm_bc = parse_fortran_bool(flags1[8], "AtmBC")
    if not l_wat or l_chem or l_temp or l_wdep:
        raise ValueError(
            f"dual-porosity fixture must be water-only (lWat=t, lChem=f, lTemp=f, lWDep=f); got {flags1!r}"
        )

    flags2 = next_data_line("lSnow ").split()
    if len(flags2) < 6:
        raise ValueError(f"truncated secondary-flag row in SELECTOR.IN: {flags2!r}")
    if any(parse_fortran_bool(tok, name) for tok, name in zip(flags2[:6], ("lSnow", "lHP1", "lMeteo", "lVapor", "lActiveU", "lFluxes"))):
        raise ValueError(f"secondary physics flags must all be false; got {flags2!r}")

    mat_line = next_data_line("NMat ").split()
    if len(mat_line) < 3:
        raise ValueError(f"truncated NMat line: {mat_line!r}")
    n_mat = int(mat_line[0])
    cos_alpha = float(mat_line[2])
    if cos_alpha > 1.0:
        raise ValueError(f"centrifugal mode (CosAlpha > 1) is unsupported: {cos_alpha}")

    top_line = next_data_line("TopInf ").split()
    if len(top_line) < 4:
        raise ValueError(f"truncated TopInf line: {top_line!r}")
    l_init_w = parse_fortran_bool(top_line[3], "InitCond")

    model_line = next_data_line("Model ").split()
    if len(model_line) < 2:
        raise ValueError(f"truncated Model Hysteresis line: {model_line!r}")
    i_model = int(model_line[0])
    i_hyst = int(model_line[1])
    if i_model not in (6, 7):
        raise ValueError(f"expected dual-porosity iModel in {{6, 7}}, got {i_model}")
    if i_hyst != 0:
        raise ValueError(f"hysteresis must be disabled (iHyst=0) for dual-porosity, got {i_hyst}")

    return {
        "i_model": i_model,
        "i_dual_por": 1 if i_model == 6 else 2,
        "i_hyst": i_hyst,
        "n_mat": n_mat,
        "l_init_w": l_init_w,
        "atm_bc": atm_bc,
    }


def parse_nod_inf(source: str | Path) -> list[dict]:
    """Parse NOD_INF.OUT dual-porosity blocks (OUTPUT.FOR:832-835,864-867,898-902)."""
    if isinstance(source, Path):
        if not source.is_file() or not source.stat().st_size:
            raise RuntimeError(f"required output absent/empty: {source.name}")
        text = source.read_text(errors="strict")
    else:
        text = source
    if not text:
        raise ValueError("empty NOD_INF.OUT")

    blocks: list[dict] = []
    current: dict | None = None
    seen_times: set[float] = set()
    saw_dual_por_header = False

    for raw in text.splitlines():
        match = TIME_RE.match(raw)
        if match:
            if current is not None:
                raise ValueError("Time block started before previous block ended")
            t = finite_number(match.group(1), "time")
            if t in seen_times:
                raise ValueError(f"duplicate time {t}")
            seen_times.add(t)
            current = {"time": t, "nodes": [], "saw_header": False}
            continue
        if current is None:
            continue
        if NOD_INF_DUAL_POR_HEADER_RE.match(raw):
            saw_dual_por_header = True
            current["saw_header"] = True
            continue
        if raw.strip().lower() == "end":
            if not current["saw_header"]:
                raise ValueError(f"missing dual-porosity WTrans/Im.Moist. header at time {current['time']}")
            if not current["nodes"]:
                raise ValueError("empty time block")
            blocks.append(current)
            current = None
            continue
        node_text = raw[:4].strip()
        if not node_text.isdigit():
            continue
        if len(raw) < 111:
            raise ValueError(f"truncated fixed-width output row (len={len(raw)} < 111)")
        if "*" in raw[:111]:
            raise ValueError("Fortran field overflow in NOD_INF.OUT row")
        node = int(node_text)
        if any(r["node"] == node for r in current["nodes"]):
            raise ValueError(f"duplicate node {node} at time {current['time']}")
        row = {
            "node": node,
            "depth": finite_number(raw[5:15], "depth"),
            "head": finite_number(raw[16:27], "head"),
            "mobile_moisture": finite_number(raw[28:34], "mobile_moisture"),
            "w_trans": finite_number(raw[35:47], "w_trans"),
            "immobile_moisture": finite_number(raw[47:59], "immobile_moisture"),
            "flux": finite_number(raw[59:71], "flux"),
            "s_trans": finite_number(raw[71:83], "s_trans"),
            "kappa": int(raw[83:91].strip()),
            "v_ks_top": finite_number(raw[91:103], "v_ks_top"),
            "temperature": finite_number(raw[103:111], "temperature"),
        }
        current["nodes"].append(row)

    if current is not None:
        raise ValueError("time block missing end marker")
    if not blocks:
        raise ValueError("NOD_INF.OUT contains no Time blocks")
    if not saw_dual_por_header:
        raise ValueError("NOD_INF.OUT missing dual-porosity WTrans/Im.Moist. header")

    identity = [(r["node"], r["depth"]) for r in blocks[0]["nodes"]]
    if len({r["node"] for r in blocks[0]["nodes"]}) != len(identity):
        raise ValueError("duplicate node identity")
    for block in blocks[1:]:
        if [(r["node"], r["depth"]) for r in block["nodes"]] != identity:
            raise ValueError("missing, reordered, or changed node identities across times")
    return blocks


def parse_balance(source: str | Path) -> list[dict]:
    """Parse BALANCE.OUT blocks; requires W-volumeI when dual porosity is active."""
    if isinstance(source, Path):
        if not source.is_file() or not source.stat().st_size:
            raise RuntimeError(f"required output absent/empty: {source.name}")
        text = source.read_text(errors="strict")
    else:
        text = source
    if not text or not text.endswith("\n"):
        raise ValueError("malformed or truncated BALANCE.OUT")

    lines = text.splitlines()
    nonempty = [line.strip() for line in lines if line.strip()]
    if not nonempty:
        raise ValueError("empty BALANCE.OUT")
    m_term = CALC_TIME_RE.match(nonempty[-1])
    if not m_term:
        raise ValueError("missing or malformed calculation-time completion record in BALANCE.OUT")
    calc_time = finite_number(m_term.group(1), "calculation time")
    if calc_time < 0:
        raise ValueError("negative calculation time")

    blocks, current, seen_times = [], None, set()
    for line in lines:
        stripped = line.strip()
        m_time = BAL_TIME_RE.match(line)
        if m_time:
            if current is not None:
                raise ValueError("Time block started before previous block ended")
            t = finite_number(m_time.group(1), "time")
            if t in seen_times:
                raise ValueError(f"duplicate balance time {t}")
            seen_times.add(t)
            current = {"time": t, "raw": {}, "sub_regions": {}}
            continue
        if current is None:
            continue
        if "*" in line:
            raise ValueError("Fortran field overflow in BALANCE.OUT row")
        if stripped.startswith("Sub-region num."):
            current["sub_regions_idx"] = [int(tok) for tok in stripped.split()[2:] if tok.isdigit()]
            continue
        if stripped.startswith("---"):
            if current["raw"]:
                req = ("area", "w_volume", "w_volume_im", "in_flow", "h_mean", "top_flux", "bot_flux")
                for k in req:
                    if k not in current["raw"]:
                        raise ValueError(f"truncated balance block at time {current['time']}: missing {k}")
                if current["time"] > 0 and "wat_bal_t" not in current["raw"]:
                    raise ValueError(f"truncated balance block at time {current['time']}: missing wat_bal_t")

                row = {
                    "time": current["time"],
                    "area": current["raw"]["area"][0],
                    "w_volume": current["raw"]["w_volume"][0],
                    "w_volume_im": current["raw"]["w_volume_im"][0],
                    "in_flow": current["raw"]["in_flow"][0],
                    "h_mean": current["raw"]["h_mean"][0],
                    "top_flux": current["raw"]["top_flux"][0],
                    "bot_flux": current["raw"]["bot_flux"][0],
                    "wat_bal_t": current["raw"]["wat_bal_t"][0] if "wat_bal_t" in current["raw"] else None,
                    "wat_bal_r": current["raw"]["wat_bal_r"][0] if "wat_bal_r" in current["raw"] else None,
                    "sub_regions": current["sub_regions"],
                }
                blocks.append(row)
                current = None
            continue

        for key, pat in BAL_PATTERNS:
            m = pat.match(line)
            if m:
                tokens = [finite_number(tok, key) for tok in m.group(1).split()]
                if not tokens:
                    raise ValueError(f"empty tokens for {key} at time {current['time']}")
                current["raw"][key] = tokens
                if len(tokens) > 1:
                    current["sub_regions"][key] = tokens[1:]
                break

    if current is not None:
        raise ValueError("balance block missing end marker")
    if not blocks:
        raise ValueError("BALANCE.OUT contains no Time blocks")
    return blocks


def parse_t_level(source: str | Path) -> list[dict]:
    """Parse T_LEVEL.OUT format-170 rows after the format-130 header."""
    if isinstance(source, Path):
        if not source.is_file() or not source.stat().st_size:
            raise RuntimeError(f"required output absent/empty: {source.name}")
        text = source.read_text(errors="strict")
    else:
        text = source
    if not text:
        raise ValueError("empty T_LEVEL.OUT")

    rows: list[dict] = []
    in_table = False
    ended = False
    prev_time: float | None = None
    prev_t_level: int | None = None
    for raw in text.splitlines():
        stripped = raw.strip()
        if not in_table:
            if T_LEVEL_HEADER_RE.match(raw):
                in_table = True
            continue
        if not stripped or stripped.startswith("[T]"):
            continue
        if stripped.lower() == "end":
            ended = True
            break
        if "*" in raw:
            raise ValueError("Fortran field overflow in T_LEVEL.OUT row")
        if len(raw) < T_LEVEL_ROW_WIDTH:
            raise ValueError(f"truncated T_LEVEL.OUT row (len={len(raw)} < {T_LEVEL_ROW_WIDTH})")
        row: dict[str, float | int] = {}
        for name, start, end, kind in T_LEVEL_FIELDS:
            cell = raw[start:end]
            if kind == "int":
                try:
                    row[name] = int(cell.strip())
                except ValueError as exc:
                    raise ValueError(f"malformed {name} field {cell!r}") from exc
            else:
                row[name] = finite_number(cell, name)
        t = float(row["time"])
        tl = int(row["t_level"])
        if prev_time is not None and t <= prev_time:
            raise ValueError(f"duplicate or non-increasing time {t} after {prev_time}")
        if prev_t_level is not None and tl != prev_t_level + 1:
            raise ValueError(f"t_level must increase by 1: got {tl} after {prev_t_level}")
        prev_time = t
        prev_t_level = tl
        rows.append(row)

    if not in_table:
        raise ValueError("missing T_LEVEL.OUT format-130 header")
    if not ended:
        raise ValueError("T_LEVEL.OUT missing standalone end marker")
    if not rows:
        raise ValueError("T_LEVEL.OUT contains no data rows")
    return rows


def parse_run_inf(source: str | Path) -> list[dict]:
    """Parse RUN_INF.OUT step rows (OUTPUT.FOR format 200: i9,e15.7,e13.5,i5,i9,2i6,l6) up to `end`."""
    if isinstance(source, Path):
        if not source.is_file() or not source.stat().st_size:
            raise RuntimeError(f"required output absent/empty: {source.name}")
        text = source.read_text(errors="strict")
    else:
        text = source
    if not text:
        raise ValueError("empty RUN_INF.OUT")

    rows: list[dict] = []
    in_table = ended = False
    for raw in text.splitlines():
        stripped = raw.strip()
        if not in_table:
            in_table = bool(RUN_INF_HEADER_RE.match(raw))
            continue
        if not stripped:
            continue
        if stripped.lower() == "end":
            ended = True
            break
        if "*" in raw:
            raise ValueError("Fortran field overflow in RUN_INF.OUT row")
        if len(raw) < sum(RUN_INF_WIDTHS):
            raise ValueError(f"truncated RUN_INF.OUT row (len={len(raw)})")
        fields, pos = [], 0
        for width in RUN_INF_WIDTHS:
            fields.append(raw[pos:pos + width])
            pos += width
        flag = fields[7].strip()
        if flag not in ("T", "F"):
            raise ValueError(f"bad Convergency flag {flag!r}")
        try:
            ints = [int(fields[i]) for i in (0, 3, 4, 5, 6)]
        except ValueError as exc:
            raise ValueError(f"malformed integer in RUN_INF.OUT row: {raw!r}") from exc
        row = {
            "t_level": ints[0],
            "time": finite_number(fields[1], "time"),
            "dt": finite_number(fields[2], "dt"),
            "iter": ints[1],
            "it_cum": ints[2],
            "kod_t": ints[3],
            "kod_b": ints[4],
            "convergency": flag == "T",
        }
        if rows and (row["t_level"] != rows[-1]["t_level"] + 1 or row["time"] <= rows[-1]["time"]):
            raise ValueError(f"non-consecutive RUN_INF.OUT row {row['t_level']}")
        rows.append(row)

    if not in_table:
        raise ValueError("missing RUN_INF.OUT header")
    if not ended:
        raise ValueError("RUN_INF.OUT missing standalone end marker")
    if not rows:
        raise ValueError("RUN_INF.OUT contains no data rows")
    return rows


def find_output(run_dir: Path, prefix: str, name: str) -> Path:
    want = f"{prefix}\\{name}".lower()
    for path in run_dir.iterdir():
        if path.name.lower() == want:
            return path
    return run_dir / f"{prefix}\\{name}"


def load_build(directory: Path) -> dict:
    build_path, staged_path = directory / "build-manifest.json", directory / "staging-manifest.json"
    build, staged = json.loads(build_path.read_text()), json.loads(staged_path.read_text())
    exe = directory / "hydrus-reference"
    if sha256(exe) != build["executable_sha256"]:
        raise RuntimeError("reference executable hash mismatch")
    return {
        "build": build,
        "staged": staged,
        "exe": exe,
        "build_manifest_sha256": sha256(build_path),
        "staging_manifest_sha256": sha256(staged_path),
    }


def run_case(case_id: str, task_base: Path, build_dir: Path, timeout: int | None) -> Path:
    case_dir = CASES / case_id
    spec = json.loads((case_dir / "fixture.json").read_text())
    if spec.get("case_id") != case_id:
        raise ValueError(f"case id mismatch in {case_dir}")
    config = spec["runner"]
    output_path = FIXTURES / f"{case_id}.json"
    if output_path.exists():
        raise FileExistsError(f"refusing to overwrite fixture: {output_path}")
    run_root = task_base / case_id
    if run_root.exists():
        raise FileExistsError(f"refusing to overwrite run root: {run_root}")

    selector_text = (case_dir / "SELECTOR.IN").read_text()
    sel_info = validate_dual_porosity_selector(selector_text)
    info = load_build(build_dir)

    run_dir = run_root / "run"
    committed = run_root / "committed-inputs"
    run_dir.mkdir(parents=True)
    committed.mkdir()
    hashes = {}
    for name in config["inputs"]:
        src, dst = case_dir / name, committed / name
        shutil.copyfile(src, dst)
        if src.read_bytes() != dst.read_bytes():
            raise RuntimeError(f"input copy differs: {name}")
        hashes[name] = sha256(dst)

    prefix = config["data_prefix"]
    for name, alias in config.get("aliases", {}).items():
        shutil.copyfile(committed / name, run_dir / f"{prefix}\\{alias}")
    shutil.copyfile(committed / "LEVEL_01.DIR", run_dir / f"{prefix}\\LEVEL_01.DIR")

    command = [str(info["exe"]), prefix]
    done = subprocess.run(command, cwd=run_dir, text=True, capture_output=True, timeout=timeout)
    (run_root / "stdout.txt").write_text(done.stdout)
    (run_root / "stderr.txt").write_text(done.stderr)
    if done.returncode:
        raise RuntimeError(f"{case_id}: executable exited {done.returncode}; retained at {run_root}")
    if (run_dir / f"{prefix}\\Error.msg").exists():
        raise RuntimeError(f"{case_id}: source reported Error.msg; retained at {run_root}")

    required_outputs = (
        ("NOD_INF.OUT", "end"),
        ("BALANCE.OUT", "Calculation time"),
        ("T_LEVEL.OUT", "end"),
        ("RUN_INF.OUT", "end"),
    )
    outputs = {}
    for name, marker in required_outputs:
        path = find_output(run_dir, prefix, name)
        if not path.is_file() or not path.stat().st_size:
            raise RuntimeError(f"{case_id}: required output absent/empty: {name}")
        raw = path.read_text(errors="strict")
        if not raw.endswith("\n") or marker.lower() not in raw.lower():
            raise ValueError(f"{case_id}: malformed or truncated {name}")
        outputs[name] = path

    nod_blocks = parse_nod_inf(outputs["NOD_INF.OUT"])
    balance_rows = parse_balance(outputs["BALANCE.OUT"])
    t_level_rows = parse_t_level(outputs["T_LEVEL.OUT"])
    run_inf_rows = parse_run_inf(outputs["RUN_INF.OUT"])

    staged, build = info["staged"], info["build"]
    input_mapping = {"selector": "SELECTOR.IN", "profile": "PROFILE.DAT", "level_file": "LEVEL_01.DIR"}
    if "ATMOSPH.IN" in config["inputs"]:
        input_mapping["atmosph"] = "ATMOSPH.IN"

    record = {
        "schema_version": 1,
        "case_id": case_id,
        "source_matched": True,
        "evidence_class": "pinned-fortran-dual-porosity",
        "i_model": sel_info["i_model"],
        "i_dual_por": sel_info["i_dual_por"],
        "l_init_w": sel_info["l_init_w"],
        "source_input_mapping": input_mapping,
        "time_points": [b["time"] for b in nod_blocks],
        "node_numbers": [r["node"] for r in nod_blocks[0]["nodes"]],
        "node_depths": [r["depth"] for r in nod_blocks[0]["nodes"]],
        "head": [[r["head"] for r in b["nodes"]] for b in nod_blocks],
        "mobile_moisture": [[r["mobile_moisture"] for r in b["nodes"]] for b in nod_blocks],
        "immobile_moisture": [[r["immobile_moisture"] for r in b["nodes"]] for b in nod_blocks],
        "w_trans": [[r["w_trans"] for r in b["nodes"]] for b in nod_blocks],
        "flux": [[r["flux"] for r in b["nodes"]] for b in nod_blocks],
        "balance_rows": balance_rows,
        "t_level_rows": t_level_rows,
        "run_inf_rows": run_inf_rows,
        "output_formats": {
            "NOD_INF.OUT": "source formats 113/120/130; head f11.3/e11.4, mobile_moisture f6.4, w_trans e12.4, immobile_moisture e12.4, flux e12.4",
            "T_LEVEL.OUT": T_LEVEL_FORMAT_170,
            "BALANCE.OUT": "SubReg/TLInf balance blocks with W-volume and W-volumeI",
            "RUN_INF.OUT": "format 200: i9,e15.7,e13.5,i5,i9,2i6,l6",
        },
        "manifest": {
            "source_and_archive_sha256": staged["source_and_archive_sha256"],
            "patch_sha256": build["patch_sha256"],
            "executable_sha256": build["executable_sha256"],
            "build_manifest_sha256": info["build_manifest_sha256"],
            "staging_manifest_sha256": info["staging_manifest_sha256"],
            "compiler": build["gnu_fortran_version"],
            "host_os": build["host_os"],
            "host_architecture": build["host_architecture"],
            "flags": build["flags"],
            "command": ["hydrus-reference", prefix],
            "input_sha256": hashes,
            "output_sha256": {name: sha256(path) for name, path in outputs.items()},
            "selector_sha256": hashlib.sha256(selector_text.encode()).hexdigest(),
            "profile_sha256": sha256(case_dir / "PROFILE.DAT"),
            "runner_sha256": sha256(Path(__file__)),
        },
    }
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n")
    return output_path


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--case", action="append")
    group.add_argument("--all", action="store_true")
    parser.add_argument("--build-dir", type=Path, default=DEFAULT_BUILD)
    parser.add_argument("--task-base", type=Path, required=True)
    parser.add_argument("--timeout-seconds", type=int)
    args = parser.parse_args(argv)

    development = (ROOT / ".development").resolve()
    task_base_resolved = args.task_base.resolve()
    if task_base_resolved == development or development not in task_base_resolved.parents:
        parser.error("--task-base must be below .development/")

    cases = sorted(p.name for p in CASES.iterdir() if p.is_dir()) if args.all else args.case
    expected = set(EXPECTED_CASES)
    if not cases or not set(cases) <= expected:
        parser.error(f"cases must be a non-empty subset of: {', '.join(EXPECTED_CASES)}")

    args.task_base.mkdir(parents=True, exist_ok=False)
    for case in cases:
        out = run_case(case, args.task_base, args.build_dir.resolve(), args.timeout_seconds)
        print(f"wrote {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

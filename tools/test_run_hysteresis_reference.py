"""Unit and fixture provenance tests for tools/run_hysteresis_reference.py."""
from __future__ import annotations

import hashlib
import io
import json
import subprocess
import tempfile
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from unittest import mock

from tools import run_hysteresis_reference as hyst


def nod_row(
    node: int,
    depth: float,
    head: float = -10.0,
    moisture: float = 0.3500,
    k: float = 0.25,
    c: float = 0.01,
    flux: float = -0.05,
    sink: float = 0.0,
    kappa: int = -1,
    v_ks_top: float = -0.03,
    temp: float = 20.00,
    fmt130: bool = False,
) -> str:
    head_s = f"{head:11.4e}" if fmt130 else f"{head:11.3f}"
    tail_s = f"  {v_ks_top:10.3f}" if fmt130 else f" {v_ks_top:11.3e}"
    line = (
        f"{node:4d} {depth:10.4f} {head_s} {moisture:6.4f} "
        f"{k:12.4e}{c:12.4e}{flux:12.4e}{sink:12.4e}"
        f"{kappa:8d}{tail_s}{temp:8.2f}"
    )
    assert len(line) == hyst.NOD_INF_ROW_WIDTH, len(line)
    return line


def nod_blocks(blocks: list[tuple[float, list[str]]]) -> str:
    out = []
    for t, rows in blocks:
        out.append(f" Time:{t:14.4f}")
        out.append(" Node      Depth      Head Moisture       K          C         Flux        Sink         Kappa   v/KsTop   Temp")
        out.extend(rows)
        out.append("end")
    return "\n".join(out) + "\n"


def t_level_row(
    time: float = 0.5,
    t_level: int = 1,
    v_top: float = -0.05,
    v_bot: float = -0.01,
    volume: float = 5.0,
) -> str:
    line = (
        f"{time:13.4f}"
        f"{0.0:13.5e}{0.0:13.5e}{v_top:13.5e}{0.0:13.5e}{v_bot:13.5e}"
        f"{0.0:13.5e}{0.0:13.5e}{v_top*time:13.5e}{0.0:13.5e}{v_bot*time:13.5e}"
        f"{-10.0:13.5e}{0.0:13.5e}{-50.0:13.5e}"
        f"{0.0:13.5e}{0.0:13.5e}{volume:13.5e}{0.0:13.5e}{0.0:13.5e}"
        f"{t_level:7d}{0.0:13.5e}{0.0:11.3f}"
    )
    assert len(line) == hyst.T_LEVEL_ROW_WIDTH, len(line)
    return line


def t_level_text(rows: list[str]) -> str:
    header = "         Time          rTop        rRoot        vTop        vRoot        vBot   sum_rTop  sum_rRoot   sum_vTop  sum_vRoot   sum_vBot         hTop       hRoot        hBot      RunOff   sum_RunOff      Volume   sum_Infil    sum_Evap TLevel   CumWTrans  SnowLayer"
    return "\n".join([header, "          [T]         [L/T]", *rows, "end"]) + "\n"


def run_inf_row(t_level: int = 1, time: float = 0.5, dt: float = 0.5, iter_w: int = 4, conv: str = "T") -> str:
    return f"{t_level:9d}{time:15.7e}{dt:13.5e}{iter_w:5d}{iter_w:9d}{1:6d}{-5:6d}{conv:>6}"


def run_inf_text(rows: list[str]) -> str:
    header = "    TLevel      Time          dt      Iter    ItCum  KodT  KodB  Convergency"
    return "\n".join([header, *rows, "end"]) + "\n"


def balance_text(wat_bal_t: float = 0.0, wat_bal_r: float = 0.0) -> str:
    return "\n".join([
        "----------------------------------------------------------",
        " Time       [T]        0.0000",
        "----------------------------------------------------------",
        " Area     [L]         2.00000e+01",
        " W-volume [L]         5.00000e+00",
        " In-flow  [L/T]      -1.00000e-02",
        " h Mean   [L]        -1.00000e+02",
        " Top Flux [L/T]      -1.00000e-02",
        " Bot Flux [L/T]      -1.00000e-02",
        "----------------------------------------------------------",
        "----------------------------------------------------------",
        " Time       [T]        1.0000",
        "----------------------------------------------------------",
        " Area     [L]         2.00000e+01",
        " W-volume [L]         5.01000e+00",
        " In-flow  [L/T]      -1.00000e-02",
        " h Mean   [L]        -9.00000e+01",
        " Top Flux [L/T]      -1.00000e-02",
        " Bot Flux [L/T]      -1.00000e-02",
        f" WatBalT  [L]         {wat_bal_t:12.5e}",
        f" WatBalR  [%]               {wat_bal_r:5.3f}",
        "----------------------------------------------------------",
        " Calculation time [sec]   0.01",
    ]) + "\n"


class NodInfParserTests(unittest.TestCase):
    def test_parses_formats_120_and_130_with_hysteresis_columns(self):
        text = nod_blocks([
            (0.0, [nod_row(1, 0.0, head=-10.0, k=0.12, c=0.02, kappa=-1), nod_row(2, -1.0, head=-1.5e6, k=1e-8, c=1e-7, kappa=1, fmt130=True)]),
            (2.0, [nod_row(1, 0.0, head=-5.0, k=0.24, c=0.03, kappa=1), nod_row(2, -1.0, head=-1.2e6, k=2e-8, c=2e-7, kappa=-1, fmt130=True)]),
        ])
        blocks = hyst.parse_nod_inf(text)
        self.assertEqual([b["time"] for b in blocks], [0.0, 2.0])
        self.assertEqual(blocks[0]["nodes"][0]["k"], 0.12)
        self.assertEqual(blocks[0]["nodes"][0]["c"], 0.02)
        self.assertEqual(blocks[0]["nodes"][0]["kappa"], -1)
        self.assertEqual(blocks[1]["nodes"][0]["kappa"], 1)
        self.assertEqual(blocks[0]["nodes"][1]["head"], -1.5e6)

    def test_rejects_invalid_kappa(self):
        bad = nod_row(1, 0.0, kappa=0)
        with self.assertRaisesRegex(ValueError, "invalid kappa"):
            hyst.parse_nod_inf(nod_blocks([(0.0, [bad])]))

    def test_rejects_overflow_truncation_missing_end_and_nonfinite(self):
        with self.assertRaisesRegex(ValueError, "overflow"):
            hyst.parse_nod_inf(nod_blocks([(0.0, [nod_row(1, 0.0).replace("0.3500", "******")])]))
        with self.assertRaisesRegex(ValueError, "truncated"):
            hyst.parse_nod_inf(nod_blocks([(0.0, ["   1 short"])]))
        with self.assertRaisesRegex(ValueError, "missing end"):
            hyst.parse_nod_inf(" Time: 0.0\n" + nod_row(1, 0.0) + "\n")
        with self.assertRaisesRegex(ValueError, "nonfinite"):
            hyst.parse_nod_inf(nod_blocks([(0.0, [nod_row(1, 0.0).replace("-10.000", "    NaN")])]))

    def test_rejects_duplicate_time_duplicate_node_and_node_mismatch(self):
        with self.assertRaisesRegex(ValueError, "duplicate time"):
            hyst.parse_nod_inf(nod_blocks([(0.0, [nod_row(1, 0.0)]), (0.0, [nod_row(1, 0.0)])]))
        with self.assertRaisesRegex(ValueError, "duplicate node"):
            hyst.parse_nod_inf(nod_blocks([(0.0, [nod_row(1, 0.0), nod_row(1, -1.0)])]))
        with self.assertRaisesRegex(ValueError, "node identities"):
            hyst.parse_nod_inf(nod_blocks([(0.0, [nod_row(1, 0.0)]), (1.0, [nod_row(2, 0.0)])]))


class AuxiliaryOutputParserTests(unittest.TestCase):
    def test_parses_t_level_balance_and_run_inf(self):
        tl = hyst.parse_t_level(t_level_text([t_level_row(0.5, 1), t_level_row(1.0, 2)]))
        self.assertEqual([r["t_level"] for r in tl], [1, 2])
        bal = hyst.parse_balance(balance_text())
        self.assertEqual([b["time"] for b in bal], [0.0, 1.0])
        ri = hyst.parse_run_inf(run_inf_text([run_inf_row(1, 0.5), run_inf_row(2, 1.0)]))
        self.assertTrue(all(r["convergency"] for r in ri))

    def test_rejects_malformed_auxiliary_outputs(self):
        with self.assertRaisesRegex(ValueError, "end"):
            hyst.parse_t_level(t_level_text([t_level_row()]).replace("\nend\n", "\n"))
        with self.assertRaisesRegex(ValueError, "calculation-time"):
            hyst.parse_balance(balance_text().replace("Calculation time [sec]   0.01", "EOF"))
        with self.assertRaisesRegex(ValueError, "Convergency"):
            hyst.parse_run_inf(run_inf_text([run_inf_row(conv="X")]))


class CliAndSafetyTests(unittest.TestCase):
    BASE = str(hyst.ROOT / ".development/35.3.2/unit-test-never-created")

    def test_rejects_unknown_case_and_outside_development_task_base(self):
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            hyst.main(["--case", "hyst_unknown", "--build-dir", "unused", "--task-base", self.BASE])
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            hyst.main(["--all", "--build-dir", "unused", "--task-base", "/tmp/outside-dev"])

    def test_all_dispatches_all_seven_cases(self):
        called = []
        with mock.patch.object(hyst, "run_case", side_effect=lambda c, *a, **kw: called.append(c) or Path(c)), \
             mock.patch.object(Path, "mkdir"), mock.patch("builtins.print"):
            rc = hyst.main(["--all", "--build-dir", "unused", "--task-base", self.BASE])
        self.assertEqual(rc, 0)
        self.assertEqual(sorted(called), sorted(hyst.EXPECTED_CASES))

    def test_load_build_rejects_executable_hash_mismatch(self):
        with tempfile.TemporaryDirectory() as tmp:
            bdir = Path(tmp)
            (bdir / "hydrus-reference").write_bytes(b"fake-exe")
            (bdir / "staging-manifest.json").write_text("{}", encoding="utf-8")
            (bdir / "build-manifest.json").write_text(json.dumps({"executable_sha256": "0" * 64}), encoding="utf-8")
            with self.assertRaisesRegex(RuntimeError, "hash mismatch"):
                hyst.load_build(bdir)

    def test_timeout_expired_is_reported_cleanly(self):
        with tempfile.TemporaryDirectory() as tmp:
            tbase = Path(tmp) / "runs"
            bdir = Path(tmp) / "build"
            bdir.mkdir()
            exe = bdir / "hydrus-reference"
            exe.write_bytes(b"exe")
            (bdir / "staging-manifest.json").write_text("{}", encoding="utf-8")
            (bdir / "build-manifest.json").write_text(
                json.dumps({"executable_sha256": hashlib.sha256(b"exe").hexdigest()}),
                encoding="utf-8",
            )
            with mock.patch.object(
                hyst.subprocess,
                "run",
                side_effect=subprocess.TimeoutExpired(cmd=[str(exe)], timeout=30),
            ), mock.patch.object(hyst, "FIXTURES", Path(tmp) / "fixtures"):
                with self.assertRaisesRegex(RuntimeError, "timed out after 30s"):
                    hyst.run_case("hyst_drain_i1", tbase, bdir, timeout=30)


class CaseDeckInvariantTests(unittest.TestCase):
    EXPECTED = {
        "hyst_drain_i1": (1, -1, False),
        "hyst_imbib_i1": (1, 1, False),
        "hyst_imbib_i2": (2, 1, False),
        "hyst_cycle_i1": (1, -1, True),
        "hyst_cycle_i2": (2, -1, True),
        "hyst_cycle_i3_air": (3, -1, True),
        "hyst_cycle_i3_noair": (3, 1, True),
    }

    def test_all_seven_case_decks_match_contract_invariants(self):
        for case_id, (want_hyst, want_kappa, want_atm) in self.EXPECTED.items():
            cdir = hyst.CASES / case_id
            spec = json.loads((cdir / "fixture.json").read_text(encoding="utf-8"))
            self.assertEqual(spec["case_id"], case_id)
            self.assertEqual(spec["runner"]["data_prefix"], case_id)
            if want_atm:
                self.assertIn("ATMOSPH.IN", spec["runner"]["inputs"])
                self.assertEqual(spec["runner"]["aliases"]["ATMOSPH.IN"], "ATMOSPH.IN")
            else:
                self.assertNotIn("ATMOSPH.IN", spec["runner"]["inputs"])

            sel_text = (cdir / "SELECTOR.IN").read_text(encoding="utf-8")
            i_model, i_hyst, i_kappa = hyst.extract_selector_hysteresis(sel_text)
            self.assertEqual((i_model, i_hyst, i_kappa), (0, want_hyst, want_kappa), case_id)
            self.assertIn("hTab1 hTabN\n0 0\n", sel_text, case_id)

            lines = [ln.strip() for ln in sel_text.splitlines()]
            mat_idx = lines.index("thr thsD AlfaD n Ks l thsM thsW AlfaW KsW") + 1
            par = [float(x) for x in lines[mat_idx].split()]
            qs_d, ks_d, qs_w, ks_w = par[1], par[4], par[7], par[9]
            if case_id in ("hyst_cycle_i1", "hyst_cycle_i2", "hyst_cycle_i3_air"):
                self.assertLess(qs_w, 0.999 * qs_d, case_id)
            if case_id == "hyst_cycle_i2":
                self.assertLess(ks_w, 0.999 * ks_d, case_id)
            if case_id == "hyst_cycle_i3_noair":
                self.assertEqual(qs_w, qs_d, case_id)

    def test_i1_and_i2_pairs_differ_only_in_title_and_ihyst(self):
        for a, b in (("hyst_imbib_i1", "hyst_imbib_i2"), ("hyst_cycle_i1", "hyst_cycle_i2")):
            self.assertEqual((hyst.CASES / a / "PROFILE.DAT").read_bytes(), (hyst.CASES / b / "PROFILE.DAT").read_bytes())
            self.assertEqual((hyst.CASES / a / "LEVEL_01.DIR").read_bytes(), (hyst.CASES / b / "LEVEL_01.DIR").read_bytes())
            if (hyst.CASES / a / "ATMOSPH.IN").exists():
                self.assertEqual((hyst.CASES / a / "ATMOSPH.IN").read_bytes(), (hyst.CASES / b / "ATMOSPH.IN").read_bytes())
            sa = (hyst.CASES / a / "SELECTOR.IN").read_text(encoding="utf-8").splitlines()
            sb = (hyst.CASES / b / "SELECTOR.IN").read_text(encoding="utf-8").splitlines()
            diffs = [i for i, (la, lb) in enumerate(zip(sa, sb)) if la != lb]
            self.assertEqual(len(sa), len(sb))
            # Title line + Model Hysteresis line only
            self.assertEqual(len(diffs), 2, diffs)


class CommittedFixtureManifestTests(unittest.TestCase):
    def test_committed_fixtures_verify_manifests_hashes_and_trajectories(self):
        source_manifest = json.loads((hyst.ROOT / "planning/master/SOURCE_MANIFEST.json").read_text(encoding="utf-8"))
        expected_source_hashes = {
            k: v
            for k, v in source_manifest.items()
            if k == "planning/H1D_Src.zip" or k.startswith("src_reference/")
        }
        runner_sha = hyst.sha256(Path(hyst.__file__))

        build_manifest_path = hyst.ROOT / ".development/35.3.2/reference-build/build-manifest.json"
        build_exe_sha = None
        if build_manifest_path.is_file():
            build_meta = json.loads(build_manifest_path.read_text(encoding="utf-8"))
            build_exe_sha = build_meta["executable_sha256"]
            exe_path = build_manifest_path.with_name("hydrus-reference")
            if exe_path.is_file():
                self.assertEqual(hyst.sha256(exe_path), build_exe_sha)

        shared_exec_shas = set()
        fixtures = {}
        for case_id in hyst.EXPECTED_CASES:
            fpath = hyst.FIXTURES / f"{case_id}.json"
            self.assertTrue(fpath.is_file(), f"missing fixture {fpath}")
            data = json.loads(fpath.read_text(encoding="utf-8"))
            fixtures[case_id] = data

            self.assertEqual(data["schema_version"], 1)
            self.assertEqual(data["case_id"], case_id)
            self.assertTrue(data["source_matched"])
            self.assertEqual(data["evidence_class"], "pinned-fortran-trajectory")

            manifest = data["manifest"]
            self.assertEqual(manifest["runner_sha256"], runner_sha, case_id)
            self.assertEqual(manifest["source_and_archive_sha256"], expected_source_hashes, case_id)
            shared_exec_shas.add(manifest["executable_sha256"])
            if build_exe_sha is not None:
                self.assertEqual(manifest["executable_sha256"], build_exe_sha, case_id)

            cdir = hyst.CASES / case_id
            for name, digest in manifest["input_sha256"].items():
                self.assertEqual(hyst.sha256(cdir / name), digest, f"{case_id}/{name}")
            self.assertEqual(manifest["selector_sha256"], hyst.sha256(cdir / "SELECTOR.IN"))
            self.assertEqual(manifest["profile_sha256"], hyst.sha256(cdir / "PROFILE.DAT"))

            self.assertTrue(all(r["convergency"] for r in data["run_inf_rows"]), case_id)
            self.assertLess(abs(data["balance_rows"][-1]["wat_bal_r"]), 0.5, case_id)

        self.assertEqual(len(shared_exec_shas), 1, "fixtures must share a single pinned executable SHA-256")

        # Trajectory discrimination checks
        self.assertTrue(all(k == -1 for row in fixtures["hyst_drain_i1"]["kappa"] for k in row))
        self.assertTrue(all(k == 1 for row in fixtures["hyst_imbib_i1"]["kappa"] for k in row))
        self.assertTrue(all(k == 1 for row in fixtures["hyst_imbib_i2"]["kappa"] for k in row))
        self.assertNotEqual(fixtures["hyst_imbib_i1"]["k"], fixtures["hyst_imbib_i2"]["k"])

        for cid in ("hyst_cycle_i1", "hyst_cycle_i2"):
            n0_k = [row[0] for row in fixtures[cid]["kappa"]]
            self.assertEqual(n0_k[0], -1)
            self.assertIn(1, n0_k)
            self.assertGreaterEqual(sum(1 for a, b in zip(n0_k, n0_k[1:]) if a != b), 3, cid)
        self.assertNotEqual(fixtures["hyst_cycle_i1"]["k"], fixtures["hyst_cycle_i2"]["k"])

        i3_air_k = [row[0] for row in fixtures["hyst_cycle_i3_air"]["kappa"]]
        i3_air_h = [row[0] for row in fixtures["hyst_cycle_i3_air"]["head"]]
        self.assertEqual(i3_air_k[0], -1)
        self.assertGreaterEqual(sum(1 for a, b in zip(i3_air_k, i3_air_k[1:]) if a != b), 5)
        self.assertIn(0.0, i3_air_h)
        self.assertLess(i3_air_h[-1], i3_air_h[0])

        i3_noair_k = [row[0] for row in fixtures["hyst_cycle_i3_noair"]["kappa"]]
        self.assertEqual(i3_noair_k[0], 1)
        self.assertIn(-1, i3_noair_k)
        self.assertEqual(i3_noair_k[-1], 1)


if __name__ == "__main__":
    unittest.main()

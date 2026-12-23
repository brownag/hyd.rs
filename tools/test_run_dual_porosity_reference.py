"""Parser, safety, case-deck, and fixture tests for the dual-porosity reference producer."""
from __future__ import annotations

import hashlib
import io
import json
import tempfile
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from unittest import mock

from tools import run_dual_porosity_reference as dp


def nod_row(
    node: int,
    depth: float,
    head: float = -100.0,
    moisture: float = 0.1456,
    w_trans: float = 1.234e-2,
    im_moisture: float = 0.1100,
    flux: float = -2.5e-2,
    s_trans: float = 0.0,
    kappa: int = -1,
    v_ks_top: float = -5.8e-2,
    temp: float = 20.0,
) -> str:
    line = (
        f"{node:4d} {depth:10.4f} {head:11.3f} {moisture:6.4f} "
        f"{w_trans:12.4e}{im_moisture:12.4e}{flux:12.4e}{s_trans:12.4e}"
        f"{kappa:8d} {v_ks_top:11.3e}{temp:8.2f}"
    )
    assert len(line) == 111, len(line)
    return line


def nod_blocks(
    rows: list[str],
    times: tuple[float, ...] = (0.5,),
    header: str = " Node      Depth      Head Moisture    WTrans    Im.Moist.     Flux       STrans        Kappa   v/KsTop   Temp",
) -> str:
    out = []
    for time in times:
        out.extend((f" Time:{time:14.4f}", header))
        out.extend(rows)
        out.append("end")
    return "\n".join(out) + "\n"


def balance_block(
    time: float = 0.0,
    area: float = 10.0,
    w_vol: float = 1.68,
    w_vol_im: float = 0.85,
    in_flow: float = 0.0,
    h_mean: float = -100.0,
    top_flux: float = 0.0,
    bot_flux: float = 0.1,
    wat_bal_t: float | None = None,
    wat_bal_r: float | None = None,
) -> str:
    lines = [
        "----------------------------------------------------------",
        f" Time       [T]{time:14.4f}",
        "----------------------------------------------------------",
        " Sub-region num.                     1",
        "----------------------------------------------------------",
        f" Area     [L]        {area:12.5e} {area:12.5e}",
        f" W-volume [L]        {w_vol:12.5e} {w_vol:12.5e}",
    ]
    if w_vol_im is not None:
        lines.append(f" W-volumeI[L]        {w_vol_im:12.5e} {w_vol_im:12.5e}")
    lines.extend([
        f" In-flow  [L/T]     {in_flow:12.5e} {in_flow:12.5e}",
        f" h Mean   [L]       {h_mean:12.5e} {h_mean:12.5e}",
        f" Top Flux [L/T]     {top_flux:12.5e}",
        f" Bot Flux [L/T]     {bot_flux:12.5e}",
    ])
    if wat_bal_t is not None:
        lines.append(f" WatBalT  [L]        {wat_bal_t:12.5e}")
    if wat_bal_r is not None:
        lines.append(f" WatBalR  [%]              {wat_bal_r:5.3f}")
    lines.append("----------------------------------------------------------")
    return "\n".join(lines)


def sample_balance(blocks: list[str] | None = None, calc_time: float = 0.01) -> str:
    if blocks is None:
        blocks = [balance_block(time=0.0), balance_block(time=1.0, wat_bal_t=0.0, wat_bal_r=0.0)]
    return " ******* Program HYDRUS\n\n" + "\n\n".join(blocks) + f"\n\n Calculation time [sec]   {calc_time:18.16f}\n"


def sample_t_level() -> str:
    header = "       Time          rTop        rRoot        vTop         vRoot        vBot       sum(rTop)   sum(rRoot)    sum(vTop)   sum(vRoot)    sum(vBot)      hTop         hRoot        hBot        RunOff    sum(RunOff)     Volume     sum(Infil)    sum(Evap) TLevel Cum(WTrans)  SnowLayer"
    units = "       [T]          [L/T]        [L/T]        [L/T]        [L/T]        [L/T]         [L]          [L]          [L]          [L]          [L]         [L]           [L]          [L]         [L/T]         [L]          [L]          [L]          [L]             [L]        [L]"
    row = (
        f"{0.05:13.4f}"
        + "".join(f"{0.1 * i:13.5e}" for i in range(18))
        + f"{1:7d}"
        + f"{0.0123:13.5e}"
        + f"{0.0:11.3f}"
    )
    assert len(row) == dp.T_LEVEL_ROW_WIDTH
    return "\n".join([header, units, row, "end"]) + "\n"


def sample_run_inf(t_level: int = 1, time: float = 0.05, dt: float = 0.05, iter_n: int = 4, it_cum: int = 4, conv: str = "T") -> str:
    header = "   TLevel       Time         dt     Iter    ItCum  KodT  KodB  Convergency"
    row = f"{t_level:9d}{time:15.7e}{dt:13.5e}{iter_n:5d}{it_cum:9d}{1:6d}{1:6d}{conv:>6}"
    return "\n".join([header, row, "end"]) + "\n"


class FixedWidthNodInfParserTests(unittest.TestCase):
    def test_parses_dual_porosity_blocks(self):
        text = nod_blocks([nod_row(1, 0.0, w_trans=0.02, im_moisture=0.12), nod_row(2, -0.5, w_trans=-0.01, im_moisture=0.14)], (0.5, 1.0))
        blocks = dp.parse_nod_inf(text)
        self.assertEqual([b["time"] for b in blocks], [0.5, 1.0])
        self.assertAlmostEqual(blocks[0]["nodes"][0]["w_trans"], 0.02)
        self.assertAlmostEqual(blocks[0]["nodes"][1]["immobile_moisture"], 0.14)

    def test_rejects_non_dual_porosity_header(self):
        single_header = " Node      Depth      Head Moisture       K          C         Flux        Sink         Kappa   v/KsTop   Temp"
        with self.assertRaisesRegex(ValueError, "WTrans/Im.Moist."):
            dp.parse_nod_inf(nod_blocks([nod_row(1, 0.0)], header=single_header))

    def test_rejects_overflow_truncation_and_nonfinite(self):
        with self.assertRaisesRegex(ValueError, "overflow"):
            dp.parse_nod_inf(nod_blocks([nod_row(1, 0.0).replace("  20.00", "*******")]))
        with self.assertRaisesRegex(ValueError, "truncated"):
            dp.parse_nod_inf(nod_blocks(["   1 short"]))
        with self.assertRaisesRegex(ValueError, "nonfinite"):
            dp.parse_nod_inf(nod_blocks([nod_row(1, 0.0).replace("  20.00", "    NaN")]))

    def test_rejects_missing_end_and_identity_mismatch(self):
        with self.assertRaisesRegex(ValueError, "missing end"):
            dp.parse_nod_inf(" Time: 0.5\n" + nod_row(1, 0.0) + "\n")
        text = nod_blocks([nod_row(1, 0.0)], (0.5,)) + nod_blocks([nod_row(2, 0.0)], (1.0,))
        with self.assertRaisesRegex(ValueError, "node identities"):
            dp.parse_nod_inf(text)


class BalanceTLevelRunInfParserTests(unittest.TestCase):
    def test_parses_balance_with_w_volume_im(self):
        rows = dp.parse_balance(sample_balance())
        self.assertEqual(len(rows), 2)
        self.assertEqual(rows[0]["w_volume_im"], 0.85)
        self.assertEqual(rows[1]["wat_bal_r"], 0.0)

    def test_rejects_balance_missing_w_volume_im(self):
        bad = sample_balance([balance_block(time=0.0, w_vol_im=None)])
        with self.assertRaisesRegex(ValueError, "missing w_volume_im"):
            dp.parse_balance(bad)

    def test_parses_t_level_and_run_inf(self):
        tl = dp.parse_t_level(sample_t_level())
        self.assertEqual(tl[0]["t_level"], 1)
        self.assertAlmostEqual(tl[0]["cum_wtrans"], 0.0123)
        ri = dp.parse_run_inf(sample_run_inf())
        self.assertTrue(ri[0]["convergency"])
        self.assertEqual(ri[0]["iter"], 4)

    def test_rejects_bad_convergency_flag(self):
        with self.assertRaisesRegex(ValueError, "Convergency"):
            dp.parse_run_inf(sample_run_inf(conv="X"))


class SelectorValidationTests(unittest.TestCase):
    BASE_SEL = (dp.CASES / "dp_1_model6_wetting/SELECTOR.IN").read_text()

    def test_accepts_model_6_and_7(self):
        info6 = dp.validate_dual_porosity_selector(self.BASE_SEL)
        self.assertEqual((info6["i_model"], info6["i_dual_por"]), (6, 1))
        sel7 = self.BASE_SEL.replace("Model Hysteresis\n6 0", "Model Hysteresis\n7 0")
        info7 = dp.validate_dual_porosity_selector(sel7)
        self.assertEqual((info7["i_model"], info7["i_dual_por"]), (7, 2))

    def test_rejects_durner_dual_perm_hysteresis_and_cross_physics(self):
        for bad_model in ("5 0", "8 0", "0 0"):
            with self.assertRaisesRegex(ValueError, "iModel"):
                dp.validate_dual_porosity_selector(self.BASE_SEL.replace("6 0", bad_model))
        with self.assertRaisesRegex(ValueError, "hysteresis"):
            dp.validate_dual_porosity_selector(self.BASE_SEL.replace("6 0", "6 1"))
        with self.assertRaisesRegex(ValueError, "water-only"):
            dp.validate_dual_porosity_selector(self.BASE_SEL.replace("t f f f f f f f f f", "t t f f f f f f f f"))
        with self.assertRaisesRegex(ValueError, "secondary physics"):
            dp.validate_dual_porosity_selector(self.BASE_SEL.replace("f f f f f f\nNMat", "f f f t f f\nNMat"))


class RunnerSafetyAndCliTests(unittest.TestCase):
    BASE = str(dp.ROOT / ".development/35.9.1/unit-test-never-created")

    def test_rejects_task_base_outside_development(self):
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            dp.main(["--all", "--build-dir", "unused", "--task-base", "/tmp/bad"])

    def test_rejects_unknown_case_id(self):
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            dp.main(["--case", "dp_unknown", "--build-dir", "unused", "--task-base", self.BASE])

    def test_all_dispatches_all_seven_cases(self):
        called = []
        argv = ["--all", "--build-dir", "unused", "--task-base", self.BASE]
        with mock.patch.object(dp, "run_case", side_effect=lambda c, *a: called.append(c) or Path(c)), \
             mock.patch.object(Path, "mkdir"), mock.patch("builtins.print"):
            self.assertEqual(dp.main(argv), 0)
        self.assertEqual(sorted(called), sorted(dp.EXPECTED_CASES))

    def test_run_case_refuses_to_overwrite_existing_fixture(self):
        with mock.patch.object(Path, "exists", return_value=True):
            with self.assertRaisesRegex(FileExistsError, "refusing to overwrite fixture"):
                dp.run_case("dp_1_model6_wetting", Path("tb"), Path("bd"), None)

    def test_load_build_rejects_executable_sha256_mismatch(self):
        with tempfile.TemporaryDirectory() as td:
            bd = Path(td)
            (bd / "build-manifest.json").write_text(json.dumps({"executable_sha256": "0" * 64}))
            (bd / "staging-manifest.json").write_text("{}")
            (bd / "hydrus-reference").write_bytes(b"not-the-binary")
            with self.assertRaisesRegex(RuntimeError, "hash mismatch"):
                dp.load_build(bd)


class CommittedCaseDecksAndFixturesTests(unittest.TestCase):
    def test_all_seven_cases_and_fixtures_exist_with_valid_manifests(self):
        for case_id in dp.EXPECTED_CASES:
            case_dir = dp.CASES / case_id
            spec = json.loads((case_dir / "fixture.json").read_text())
            self.assertEqual(spec["case_id"], case_id)
            self.assertEqual(spec["runner"]["data_prefix"], case_id)
            sel_info = dp.validate_dual_porosity_selector((case_dir / "SELECTOR.IN").read_text())

            fixture_path = dp.FIXTURES / f"{case_id}.json"
            self.assertTrue(fixture_path.is_file(), f"missing fixture {fixture_path}")
            fix = json.loads(fixture_path.read_text())
            self.assertEqual(fix["case_id"], case_id)
            self.assertTrue(fix["source_matched"])
            self.assertEqual(fix["evidence_class"], "pinned-fortran-dual-porosity")
            self.assertEqual(fix["i_model"], sel_info["i_model"])
            self.assertEqual(fix["i_dual_por"], sel_info["i_dual_por"])
            self.assertEqual(fix["l_init_w"], sel_info["l_init_w"])

            manifest = fix["manifest"]
            self.assertEqual(len(manifest["executable_sha256"]), 64)
            self.assertEqual(manifest["runner_sha256"], dp.sha256(Path(dp.__file__)))
            self.assertEqual(manifest["selector_sha256"], dp.sha256(case_dir / "SELECTOR.IN"))
            self.assertEqual(manifest["profile_sha256"], dp.sha256(case_dir / "PROFILE.DAT"))
            for inp in spec["runner"]["inputs"]:
                self.assertEqual(manifest["input_sha256"][inp], dp.sha256(case_dir / inp))
            for out_name in ("NOD_INF.OUT", "BALANCE.OUT", "T_LEVEL.OUT", "RUN_INF.OUT"):
                self.assertEqual(len(manifest["output_sha256"][out_name]), 64)

    def test_fixtures_exercise_dp1_through_dp7_signatures(self):
        def load(case_id: str) -> dict:
            return json.loads((dp.FIXTURES / f"{case_id}.json").read_text())

        # DP-1: wetting positive transfer
        dp1 = load("dp_1_model6_wetting")
        self.assertEqual(dp1["i_dual_por"], 1)
        self.assertGreater(max(v for row in dp1["w_trans"] for v in row), 0.0)
        self.assertGreater(dp1["immobile_moisture"][-1][0], dp1["immobile_moisture"][0][0])
        self.assertTrue(all(r["convergency"] for r in dp1["run_inf_rows"]))

        # DP-2: drainage negative transfer
        dp2 = load("dp_2_model6_drainage")
        self.assertEqual(dp2["i_dual_por"], 1)
        self.assertLess(min(v for row in dp2["w_trans"] for v in row), 0.0)
        self.assertLess(dp2["immobile_moisture"][-1][0], dp2["immobile_moisture"][0][0])
        self.assertTrue(all(r["convergency"] for r in dp2["run_inf_rows"]))

        # DP-3: zero-exchange control
        dp3 = load("dp_3_model6_zero_exchange")
        self.assertEqual(dp3["i_dual_por"], 1)
        self.assertTrue(all(v == 0.0 for row in dp3["w_trans"] for v in row))
        self.assertEqual(dp3["immobile_moisture"][-1], dp3["immobile_moisture"][0])
        self.assertTrue(all(r["convergency"] for r in dp3["run_inf_rows"]))

        # DP-4: head-driven bidirectional exchange + hCritA top-node shutoff
        dp4 = load("dp_4_model7_head_exchange")
        self.assertEqual(dp4["i_dual_por"], 2)
        self.assertEqual(dp4["w_trans"][1][0], 0.0)  # t=0.25 at hCritA=-1000
        self.assertEqual(dp4["w_trans"][2][0], 0.0)  # t=0.50 at hCritA=-1000
        self.assertGreater(max(v for row in dp4["w_trans"] for v in row), 0.0)
        self.assertLess(min(v for row in dp4["w_trans"] for v in row), 0.0)
        self.assertTrue(all(r["convergency"] for r in dp4["run_inf_rows"]))

        # DP-5: KsIm=0.0 triggers 1e-37 Ks floor (nonzero tiny w_trans)
        dp5 = load("dp_5_model7_kssim_zero")
        self.assertEqual(dp5["i_dual_por"], 2)
        max_wt5 = max(abs(v) for row in dp5["w_trans"] for v in row)
        self.assertGreater(max_wt5, 0.0)
        self.assertLess(max_wt5, 1.0e-30)

        # DP-6: lInitW=t proportional split and NMat=2
        dp6 = load("dp_6_initw_layered")
        self.assertTrue(dp6["l_init_w"])
        self.assertEqual(len(dp6["balance_rows"][0]["sub_regions"]["w_volume"]), 2)
        self.assertAlmostEqual(dp6["immobile_moisture"][0][0], 0.25 * 0.25 / (0.43 + 0.25), places=4)
        self.assertAlmostEqual(dp6["immobile_moisture"][0][-1], 0.35 * 0.20 / (0.38 + 0.20), places=4)

        # DP-7: Picard dt/3 retry occurred on step 1 and converged
        dp7 = load("dp_7_retry_step")
        step1 = dp7["run_inf_rows"][0]
        self.assertGreater(step1["it_cum"], step1["iter"])
        self.assertLess(step1["dt"], 0.5)
        self.assertTrue(all(r["convergency"] for r in dp7["run_inf_rows"]))


if __name__ == "__main__":
    unittest.main()

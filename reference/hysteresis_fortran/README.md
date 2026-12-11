# Full-executable hysteresis fixtures (`iHyst=1,2,3`, `iKappa=±1`)

The seven case decks under `cases/` are source-matched inputs for the unchanged,
staged HYDRUS reference executable (`iModel=0` van Genuchten, single-domain,
water-only, `LUnit=cm`, `TUnit=hours`, `MUnit=kg`, analytical `SetMat` with
`hTab1=0`, `hTabN=0` so `lTable=.false.`):

| Case ID | `iHyst` | `iKappa` | Trajectory & verification targets |
|---|---|---|---|
| `hyst_drain_i1` | `1` | `-1` | Monotonic drainage from `-5 cm` (`rTop=0.05`, free drainage bottom); `ParD` drying, no false reversal (`Kappa == -1`). |
| `hyst_imbib_i1` | `1` | `+1` | Monotonic wetting from `-150 cm` (`rTop=-0.05`, zero-flux bottom); `ParW` retention, `AKW=1` conductivity (`Kappa == +1`). |
| `hyst_imbib_i2` | `2` | `+1` | Identical to `hyst_imbib_i1` except `iHyst=2` (`AKW = KsW/KsD = 0.6`, distinct `K` from `hyst_imbib_i1`). |
| `hyst_cycle_i1` | `1` | `-1` | Atmospheric infiltration/evaporation cycle (`-1 -> +1 -> -1 -> +1 -> -1`) with `QsW < 0.999*QsD`, `Ths`/`AThS`/`ThRR` air entrapment. |
| `hyst_cycle_i2` | `2` | `-1` | Identical to `hyst_cycle_i1` except `iHyst=2` (`KsW < 0.999*KsD`, `Ks`/`AKS`/`ConR` conductivity hysteresis). |
| `hyst_cycle_i3_air` | `3` | `-1` | Lenhard multi-reversal atmospheric cycle with `QsW < QsD` (`SARWI = 0.2 > 0`), exercising `IPSW` `1->2->3->4->5`, `ILSW > 0` inner-loop closure, `HAW=0` closure, and main-drainage closure. |
| `hyst_cycle_i3_noair` | `3` | `+1` | Lenhard wetting-start cycle from `-200 cm` with `QsW == QsD` (`SARWI == 0`, `RAW == 0`, `+1 -> -1 -> +1`). |

Each fixture in `fixtures/<case_id>.json` records every printed `NOD_INF.OUT`
block (`head`, `moisture`, `k`, `c`, `flux`, `sink`, `kappa` in top-first
source node order), all `T_LEVEL.OUT` rows (format 170), `BALANCE.OUT` rows, and
`RUN_INF.OUT` rows, plus full source/build/input/output SHA-256 provenance.

From the repository root, stage and build as documented in
[`../fortran_reference/README.md`](../fortran_reference/README.md), then run:

```sh
python3 tools/run_hysteresis_reference.py --all --build-dir .development/35.3.2/reference-build --task-base .development/35.3.2/reference-runs
```

This is reference-only evidence labelled `pinned-fortran-trajectory`. It does not
establish Rust parity tolerances (`criteria.json` is deferred to Gate H-1 / `35.8.1`).

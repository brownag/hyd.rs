# M8 Dual-Porosity (`iDualPor=1,2`) Source Audit

Status: facts only. Governing plan: `planning/EXECUTION_PLAN_35.md` (task `35.1.4`, milestone G35 / M8). Nothing here modifies code or `reference/` artifacts. Source anchors are `FILE.FOR:line` in `src_reference/`; Rust anchors are `path:line` under `crates/hydrus-core/src/` unless another prefix is given.

---

## 1. Spec & Anchor Clarifications (`iModel` Taxonomy)

The task specification shorthand (`iModel=5` vs Durner `iModel=3` vs rejected dual-permeability `iModel=6`) differs from the actual integer codes in `src_reference/INPUT.FOR` and `src_reference/MATERIAL.FOR`. The table below reconciles the exact source codes (`INPUT.FOR:551-568,611-629`; `MATERIAL.FOR:3-9`):

| Spec shorthand | Exact source `iModel` | Remapped `iModel` / `iDualPor` | Source meaning | `NPar` | Anchor(s) |
| --- | --- | --- | --- | --- | --- |
| — | `0` | `iModel=0`, `iDualPor=0` | van Genuchten-Mualem (single-domain) | `6` | `INPUT.FOR:552,611-612`; `MATERIAL.FOR:3,30` |
| — | `1` | `iModel=1`, `iDualPor=0` | Modified van Genuchten (Vogel & Cislerova) | `10` | `INPUT.FOR:553,613-614`; `MATERIAL.FOR:4,38` |
| — | `2` | `iModel=2`, `iDualPor=0` | Brooks and Corey | `6` | `INPUT.FOR:554,611-612`; `MATERIAL.FOR:5,149` |
| Durner `iModel=3` | **`3`** | `iModel=3`, `iDualPor=0` | van Genuchten with 2 cm air-entry value (`rHEntry=0.02*xConv`) | `6` (computes `ParD(7,M)`) | `INPUT.FOR:555,610-612,638-640`; `MATERIAL.FOR:6,54` |
| — | `4` | `iModel=4`, `iDualPor=0` | Log-normal (Kosugi) | `6` | `INPUT.FOR:556,611-612`; `MATERIAL.FOR:7,159` |
| `iModel=5` (dual-por) | **`5`** | `iModel=5`, `iDualPor=0` | **Durner bimodal / dual-porosity retention & K function** (single water domain; no immobile storage or `DualPor` transfer) | `9` | `INPUT.FOR:557,615-616`; `MATERIAL.FOR:8,169-186,251-262,327-337,391-406` |
| — | **`6`** | **`iModel=0`, `iDualPor=1`** | Dual-porosity mobile/immobile system with water-content-driven transfer | `9` | `INPUT.FOR:558,617-620` |
| — | **`7`** | **`iModel=0`, `iDualPor=2`** | Dual-porosity mobile/immobile system with pressure-head-driven transfer | `11` | `INPUT.FOR:559,621-624` |
| rejected dual-perm `iModel=6` | **`8`** | stops immediately | Dual-permeability system (`'Dual-permeability models are implemented in different code !!'`) | — | `INPUT.FOR:560,562-568` |
| — | `9` (`nTabMod`) | `iModel=9`, `iDualPor=0` | General hydraulic tables (`Mater.in`) | `3` | `INPUT.FOR:561,625-626,1685` |
| — | `-1` | `iModel=-1` | Shlomo Orr fractal model (only in `MATERIAL.FOR`, comment lists `10`) | — | `MATERIAL.FOR:9,187-194,263-272,338-343,407-414` |

### 1.1 Durner (`iModel=5`) vs Mobile-Immobile Dual Porosity (`iDualPor=1,2`) vs Dual Permeability (`iModel=8`)

1. **Durner (`iModel=5`, `iDualPor=0`):** Uses a single pressure head `hNew(i)` and single water content `ThNew(i)` representing the weighted sum of two overlapping van Genuchten pore regions (`w1 = 1 - w2`, `w2 = Par(7)`, `Alfa2 = Par(8)`, `n2 = Par(9)`, `MATERIAL.FOR:170-186,252-262,328-337`). `FH(5, Qe, Par)` inverts `DoublePor` numerically via `xMualem` / `ZBRAK` / `ZBRENT` (`MATERIAL.FOR:391-406,642-799`). Because `iDualPor=0`, `InitDualPor` sets `ThNewIm=0`, `DualPor` does not run, and there is no immobile water array or mass transfer.
2. **Mobile-Immobile Dual Porosity (`iModel=6,7` -> `iModel=0`, `iDualPor=1,2`):** Partitions the pore space into a mobile (fracture/macropore) domain governed by Richards' equation (`iModel=0`, `ParD(1..6,M)`) and an immobile (matrix) storage domain (`ThNewIm`, `ThOldIm`, `ParD(7..11,M)`) with no vertical/advective flow inside the immobile domain, coupled strictly through the nodal exchange sink `SinkIm` (`WATFLOW.FOR:43-46,223,255,286,402,1027-1075`).
3. **Dual Permeability (`iModel=8`):** Represents two interacting flow domains (both solving Richards' equation). Unconditionally rejected in `MatIn` (`INPUT.FOR:562-568`) via `stop`.

### 1.2 `ParD(1..11, M)` Parameter Layout (`INPUT.FOR:615-624,714-723`)

| Slot | `iModel=5` (Durner, `NPar=9`) | `iModel=6` -> `iDualPor=1` (`NPar=9`) | `iModel=7` -> `iDualPor=2` (`NPar=11`) |
| --- | --- | --- | --- |
| `ParD(1,M)` | `Qr` (total) | `Qr` (mobile, `thr(M)` at `INPUT.FOR:796`) | `Qr` (mobile, `thr(M)` at `INPUT.FOR:796`) |
| `ParD(2,M)` | `Qs` (total) | `Qs` (mobile, `ths(M)` at `INPUT.FOR:797`) | `Qs` (mobile, `ths(M)` at `INPUT.FOR:797`) |
| `ParD(3,M)` | `Alfa` (subcurve 1) | `Alfa` (mobile) | `Alfa` (mobile) |
| `ParD(4,M)` | `n` (subcurve 1) | `n` (mobile) | `n` (mobile) |
| `ParD(5,M)` | `Ks` | `Ks` (mobile, `ConSat(M)` at `INPUT.FOR:793`) | `Ks` (mobile, `ConSat(M)` at `INPUT.FOR:793`) |
| `ParD(6,M)` | `l` (`BPar`) | `l` (`BPar`, mobile) | `l` (`BPar`, mobile; also passed as `Par(6)` to `FK` in `DualPor` at `WATFLOW.FOR:1050`) |
| `ParD(7,M)` | `W2` | `QrIm` (immobile residual $\theta_{r,\mathrm{im}}$) | `QrIm` (immobile residual $\theta_{r,\mathrm{im}}$) |
| `ParD(8,M)` | `Alfa2` | `QsIm` (immobile saturated $\theta_{s,\mathrm{im}}$) | `QsIm` (immobile saturated $\theta_{s,\mathrm{im}}$) |
| `ParD(9,M)` | `n2` | `Omega` ($\omega$, first-order water-content rate $[T^{-1}]$) | `Alfa2` ($\alpha_{\mathrm{im}}$, immobile VG $\alpha$) |
| `ParD(10,M)` | unused | unused | `n2` ($n_{\mathrm{im}}$, immobile VG $n$) |
| `ParD(11,M)` | unused | unused | `Omega` (immobile saturated conductivity $K_{s,\mathrm{im}}$ / interface $K_a$ in `[L/T]`; label in `116` format is `Omega` at `INPUT.FOR:723`, passed as `Par(5)=ParD(11,M)` to `FK` at `WATFLOW.FOR:1049`) |

Note on `INPUT.FOR:721-723` header format `116` vs `DualPor` usage: `I_CHECK.OUT` prints `ParD(9..11,M)` under column headers `Alfa2 n2 Omega`, where `ParD(11,M)` acts as `Par(5)` (`Ks`) of `FK(0, h, Par)` (`WATFLOW.FOR:1045-1052`; `MATERIAL.FOR:28`).

---

## 2. State Variables & Initialization

### 2.1 Variable Inventory & Precision

In `HYDRUS.FOR`, `INPUT.FOR`, `WATFLOW.FOR`, and `OUTPUT.FOR`, all arrays below use Fortran default `REAL` (`f32`) unless noted otherwise (`double precision` variables in `HYDRUS.FOR:65-67` are `P,R,S,Q,RTime1,t,tInit,tOld,RTime,tMax,tAtm,tPrint1,tAtm1,tAtm2,tAtmOld,tAtmN,tAtm2O,TPrint,tPrintInt`; `WATFLOW.FOR:21` adds `PB,RB,SB,PT,RT,ST,rMin`):

| Symbol | Dimensions / Type | Role | Initialized | Mutated | Rolled back / Reset |
| --- | --- | --- | --- | --- | --- |
| `iDualPor` | `integer` (`0,1,2`) | Dual-porosity mode selector | `Init`: `0` (`INPUT.FOR:1686`); `MatIn`: `1` or `2` (`INPUT.FOR:620,624`) | never | constant |
| `iModel` | `integer` | Hydraulic model (`0` after `MatIn` remap) | `MatIn` (`INPUT.FOR:551,619,623`) | never after `MatIn` | constant |
| `ThOld(NumNP)` | `REAL*4` | Accepted start-of-step mobile water content | `SetMat` at `HYDRUS.FOR:224-229` | `Update` copies `ThNew` (`WATFLOW.FOR:1108`) | untouched by failed trials |
| `ThNew(NumNP)` | `REAL*4` | Current trial / accepted end-of-step mobile water content | `HYDRUS.FOR:386` (`=ThOld`) | `Reset` (`WATFLOW.FOR:194`), `WatFlow` post-convergence (`:154`) | recomputed on retry from `ThOld` & `ThEq` |
| `ThOldIm(NumNP)` | `REAL*4` | Accepted start-of-step immobile water content | `InitDualPor` (`INPUT.FOR:526`) | `Update` copies `ThNewIm` (`WATFLOW.FOR:1112`) | untouched during `WatFlow` |
| `ThNewIm(NumNP)` | `REAL*4` | End-of-step immobile water content | `InitW` (`INPUT.FOR:484`) or `InitDualPor` (`:521,523`) | `DualPor` (`WATFLOW.FOR:1068`) | **not** reset on `WatFlow` retry (`goto 11`, see Section 3.2) |
| `SinkIm(NumNP)` | `REAL*4` | Mobile-to-immobile transfer rate density $[T^{-1}]$ ($>0$ mobile $\to$ immobile) | `InitDualPor` (`0.`, `INPUT.FOR:527`) | `DualPor` (`WATFLOW.FOR:1040,1053,1055,1060,1065`) | **not** recomputed on `WatFlow` retry (`goto 11`) |
| `WTransf` | `REAL*4` | Domain-integrated transfer rate $\int \mathrm{SinkIm}\,dx$ $[L/T]$ | `Init` (`0.`, `INPUT.FOR:1603`) | `DualPor` (`WATFLOW.FOR:1034,1070-1071`) | **not** recomputed on `WatFlow` retry (`goto 11`) |
| `CumQ(11)` | `REAL*4` | Cumulative water transfer $\sum WTransf \cdot dt$ $[L]$ | `Init` (`0.`, `INPUT.FOR:1621-1623`) | `TLInf` (`OUTPUT.FOR:81`) | only updated after `WatFlow` returns |
| `hNew, hOld, hTemp` | `REAL*4(NumNP)` | Pressure heads (current trial, old step, previous iterate) | `NodInf` (`INPUT.FOR:255,346-348`), `InitW` (`:489-496`) | `Gauss`, `Update`, `WatFlow:90-92` | `WatFlow:138-139` restores `hNew=hOld, hTemp=hOld` |
| `STrans(NumNP)` | `REAL*4` | Solute mass transfer sink (coupled `lChem` only) | `InitDualPor` (`0.`, `INPUT.FOR:528`) | `Solute`/`SorbConc` (`HYDRUS.FOR:514`) | out of G35 water-only scope |

### 2.2 Initialization Sequence (`HYDRUS.FOR:196-235`, `INPUT.FOR:472-532`)

1. **`NodInf` (`HYDRUS.FOR:196-200`, `INPUT.FOR:253-262,346-352`):** Reads `PROFILE.DAT` node coordinates bottom-up (`n = NumNP - n + 1`, so `x(1)` is bottom and `x(NumNP)` is top), fills `hOld(n)` with column 3 (`h` or total water content if `lInitW`), and sets `hNew(n) = hOld(n)`, `hTemp(n) = hOld(n)` (`INPUT.FOR:346-348`).
2. **`MatIn` (`HYDRUS.FOR:201-205`, `INPUT.FOR:551-668`):** Reads `iModel, iHyst`.
   - If `iModel == 8`, prints message and executes `stop` (`INPUT.FOR:562-568`).
   - If `iModel == 6`, sets `NPar = 9`, `iModel = 0`, `iDualPor = 1` (`INPUT.FOR:617-620`).
   - If `iModel == 7`, sets `NPar = 11`, `iModel = 0`, `iDualPor = 2` (`INPUT.FOR:621-624`).
   - Reads `ParD(1..NPar, M)` for `M = 1..NMat` when `iHyst == 0` (`INPUT.FOR:631-632`). Note: if `iHyst > 0`, `MatIn` (`INPUT.FOR:647-667`) reads 10 hysteresis slots into `ParD(1..7)` and `ParW(2,3,5)` and overwrites `ParD(8..10,M)` at `:660-662`, making `iHyst > 0` mutually incompatible with `iDualPor > 0` (`ParD(7..11)` collision).
3. **`InitW` (`HYDRUS.FOR:214-218`, `INPUT.FOR:472-504`):** Runs only when `lInitW == .true.` and `iModel < nTabMod`. Splits input `ThTotal = hNew(i)` proportionally to saturated capacities:
   - `hNew(i) = hNew(i) * ParD(2,M) / (ParD(2,M) + ParD(8,M))` (`INPUT.FOR:482`)
   - `ThMobile = hNew(i)` (`INPUT.FOR:483`)
   - `ThNewIm(i) = ThTotal - ThMobile` (`INPUT.FOR:484`)
   - Computes `Qe = min((hNew(i) - ParD(1,M))/(ParD(2,M) - ParD(1,M)), 1.)` (drying `Kappa=-1`, `INPUT.FOR:487`), errors (`ierr=1`) if `Qe < 0.` (`:488`), and inverts `hNew(i) = FH(iModel, Qe, ParD(1,M))` (`:489`), setting `hOld(i) = hTemp(i) = hNew(i)` (`:495-496`). Note: `InitW` does not clamp `ThNewIm(i)` to `[ParD(7,M), ParD(8,M)]`.
4. **`GenMat` (`HYDRUS.FOR:219-221`, `INPUT.FOR:790-809`):** Runs after `MatIn` remapped `iModel` to `0`, generating `ConTab`, `CapTab`, `TheTab` and setting `thr(M) = ParD(1,M)`, `ths(M) = ParD(2,M)`, `hSat(M) = FH(0, 1.0, ParD(1,M))` for the mobile domain only.
5. **`SetMat` (`HYDRUS.FOR:224-229`):** Evaluates initial `Con`, `Cap`, and `ThOld` from `hNew` (mobile domain).
6. **`InitDualPor` (`HYDRUS.FOR:234-235`, `INPUT.FOR:508-532`):** Always called after `SetMat`.
   - When `iDualPor == 0`: sets `ThNewIm(i) = 0.` (`INPUT.FOR:517`).
   - When `.not.lInitW`:
     - `iDualPor == 1`: `Se = (ThOld(i) - ParD(1,M)) / (ParD(2,M) - ParD(1,M))`; `ThNewIm(i) = ParD(7,M) + Se*(ParD(8,M) - ParD(7,M))` (`INPUT.FOR:519-521`). (Initializes immobile effective saturation equal to mobile effective saturation.)
     - `iDualPor == 2`: `ThNewIm(i) = FQ(0, hNew(i), ParD(7,M))` (`INPUT.FOR:522-523`). (Initializes immobile water content in pressure-head equilibrium with `hNew(i)` using `iModel=0` and `ParD(7..10,M)`.)
   - Sets `ThOldIm(i) = ThNewIm(i)`, `SinkIm(i) = 0.`, `STrans(i) = 0.` (`INPUT.FOR:526-528`).
7. **Initial `SubReg` & `ThNew` (`HYDRUS.FOR:372-389`):** `SubReg` at `PLevel=0` records initial `wVolI = Volume + VolumeIm` (`OUTPUT.FOR:644`) and `WatIn(i) = vNewi + vNewImi` (`OUTPUT.FOR:547`). Lines `:384-389` copy `ThNew(i) = ThOld(i)`.
8. **Chemistry override (`HYDRUS.FOR:278`):** When `lChem == .true.` and `iDualPor > 0`, `HYDRUS.FOR:278` forces `lEquil = .false.` after `ChemIn` (`:272-277`). (Out of scope for water-only G35; documented here as part of the `HYDRUS.FOR` contract.)

---

## 3. Call Order, Picard Loop, and Retry / Rollback Semantics

### 3.1 Per-Step Call Order (`HYDRUS.FOR:399-700`)

1. `HYDRUS.FOR:402-403`: `iTemp = 0`; label `13 continue`.
2. `HYDRUS.FOR:417-432`: `call WatFlow(..., iDualPor, ThNewIm, ThOldIm, SinkIm, ..., WTransf, ...)`.
   - Inside `WatFlow` (`WATFLOW.FOR:42-46`): `if(iDualPor.gt.0) call DualPor(...)` executes **once** at entry, **before** label `11 continue` (`:48`) and **before** `Iter = 0` (`:50`).
   - Inside Picard loop `12 continue` (`WATFLOW.FOR:60-130`):
     - `SetMat` (`:64-69`): evaluates mobile `Con`, `Cap`, `ThEq` at `hiM = 0.1*hi1 + 0.9*hi2` (`:476`).
     - `Reset` (`:78-84`): computes `ThNew(i) = ThOld(i) + (ThEq(i) - ThOld(i))*Rate` (`:194`), assembles tridiagonal `PB/RB/SB`, `P/R/S`, `PT/RT/ST`, subtracts `SinkIm(i)*dx` from `PB` (`:223`), `P(i)` (`:255`), and `PT` (`:286`), and computes `vTop` (`:293`) after `:286`.
     - `Shift` (`:86-89`): checks seepage face (`:373-390`, note `vBot` at `:377-378` omits `SinkIm(1)`) and atmospheric boundary (`:393-427`, `vTop` includes `-SinkIm(N)*dx/2.` at `:402`).
     - `hTemp = hNew` (`:90-92`), `Gauss` (`:93-94`), `hCritA`/`rMax` clamping (`:95-101`), `Iter = Iter + 1` (`:102`), convergence check `EpsTh <= TolTh`, `EpsH <= TolH` (`:106-126`).
   - Convergence acceptance (`WATFLOW.FOR:152-156`): updates `ThNew(i) = ThNew(i) + Cap(i)*(hNew(i) - hTemp(i))*Rate`.
3. `HYDRUS.FOR:482-487`: `SetSnk` (root uptake, uses mobile `ThNew`, not `ThNewIm`).
4. `HYDRUS.FOR:490-500`: `Temper` (heat; if `lVapor` or `lEnBal` and `iTemp < 1`, increments `iTemp` and jumps to `goto 13` at `:498`, which re-calls `WatFlow` and `DualPor` with unmodified `ThOldIm`).
5. `HYDRUS.FOR:503-519`: `Solute` (receives `ThOldIm`, `ThNewIm`, `SinkIm`, `STrans`).
6. `HYDRUS.FOR:530-570`: `TLInf` (`:530-538`), `ObsNod` (`:541-545`), `NodOut` (`:552-557`), `SubReg` (`:560-567`).
7. `HYDRUS.FOR:659-662`: `TmCont` selects next `dt` and advances `t = t + dt`.
8. `HYDRUS.FOR:695-698`: `call Update(...)` (`WATFLOW.FOR:1079-1126`):
   - Extrapolates `hNew` into `hTemp` / updates `hOld = hNew`, `hNew = hTemp` (`:1095-1105`).
   - Commits `ThOld(i) = ThNew(i)` (`:1108`) and `if(iDualPor.gt.0) ThOldIm(i) = ThNewIm(i)` (`:1112`).

### 3.2 Step Retry & Rollback (`WATFLOW.FOR:128-150`) vs `hydrus-core`

When Picard fails to converge (`Iter >= MaxIt` and `dt > dtMin`), `WATFLOW.FOR:136-150` performs an internal retry:

- Restores `hNew(i) = hOld(i)`, `hTemp(i) = hOld(i)`, `TempN(i) = TempO(i)` (`:138-140`), `KodTop = KTOld`, `KodBot = KBOld` (`:142-143`).
- Reduces timestep: `dt = amax1(dt/3, dtMin)`, `dtOpt = dt`, `t = tOld + dt` (`:144-146`), recomputes `Rate` (`:147`).
- Jumps to `goto 11` (`:149`), which lands at `WATFLOW.FOR:48` — **after** `call DualPor` (`:43-46`).
- **Consequence in Fortran:** `SinkIm`, `ThNewIm`, and `WTransf` are **not** recomputed with the reduced `dt` on `WatFlow` retries. `Reset` then uses the pre-retry `SinkIm(i)` over `dt_retry`, while `ThNewIm(i)` remains at `ThOldIm(i) + SinkIm(i) * dt_init` and `TLInf` accumulates `WTransf * dt_retry`.
- **When `dt <= dtMin` (`WATFLOW.FOR:131-134`):** `WatFlow` sets `ConvgF = .false.` and returns without updating `ThOldIm` (`Update` still runs at `HYDRUS.FOR:695` in Fortran unless `iNonConv >= 10` stops at `HYDRUS.FOR:438-446`).
- **Implication for `hydrus-core` (`water_state.rs:155-173`, `water_solver.rs:698-782`):**
  In `hydrus-core`, `advance_water_step_impl` snapshots `WaterState` at the start of each trial (`water_solver.rs:699`) and calls `workspace.restore(state)` on non-convergence (`:768`), returning `Err(WaterStepError::NonConverged)` if `next < policy.minimum_timestep` (`:771-777`) without mutating accepted state. ADR 0026 (`35.2.3`) must specify whether `DualPor` runs once before the retry loop (exact Fortran `goto 11` quirk) or per `dt` trial (mass-conserving across retries), and `WaterWorkspace` must snapshot/restore any accepted immobile state (`theta_immobile`) so failed steps (`NonConverged`) leave `WaterState` bit-identical to pre-step state.

---

## 4. Transfer Equations, Clamping, and Precision (`WATFLOW.FOR:1027-1075`)

`subroutine DualPor` (`WATFLOW.FOR:1027-1075`) initializes `WTransf = 0.` (`:1034`) and loops `i = 1..N`:

### 4.1 Immobile Effective Saturation (`WATFLOW.FOR:1036-1037`)

```fortran
M = MatNum(i)
SeIm = min(1., (ThOldIm(i) - ParD(7,M)) / (ParD(8,M) - ParD(7,M)))
```
$$\mathrm{Se}_{\mathrm{im}} = \min\!\left(1,\; \frac{\theta_{\mathrm{old},\mathrm{im},i} - \theta_{r,\mathrm{im},M}}{\theta_{s,\mathrm{im},M} - \theta_{r,\mathrm{im},M}}\right)$$

### 4.2 Water-Content-Driven Transfer (`iDualPor == 1`, `WATFLOW.FOR:1038-1042`)

```fortran
Se = min(1., (ThOld(i) - thr(M)) / (ths(M) - thr(M)))
SinkIm(i) = ParD(9,M) * (Se - SeIm)
DeltaTh = (Se - SeIm) / (ths(M) - thr(M) + ParD(8,M) - ParD(7,M)) *
          (ths(M) - thr(M)) * (ParD(8,M) - ParD(7,M))
```
- Uses `ThOld(i)` and `ThOldIm(i)` (explicit in time, independent of Picard iterates `hNew` and `ThNew`).
- $\mathrm{SinkIm}_i = \omega_M (\mathrm{Se} - \mathrm{Se}_{\mathrm{im}})$ $[T^{-1}]$, positive from mobile to immobile.
- $\Delta\theta = \frac{\mathrm{Se} - \mathrm{Se}_{\mathrm{im}}}{\Delta\theta_{m} + \Delta\theta_{\mathrm{im}}} \Delta\theta_{m}\Delta\theta_{\mathrm{im}}$ is the equilibrium transfer volume needed to equalize $\mathrm{Se}$ and $\mathrm{Se}_{\mathrm{im}}$ over one step, where $\Delta\theta_m = \theta_{s,M} - \theta_{r,M}$ and $\Delta\theta_{\mathrm{im}} = \theta_{s,\mathrm{im},M} - \theta_{r,\mathrm{im},M}$.

### 4.3 Pressure-Head-Driven Transfer (`iDualPor == 2`, `WATFLOW.FOR:1043-1056`)

```fortran
h = FH(iModel, SeIm, ParD(7,M))
Par(1) = ParD(7,M)
Par(2) = ParD(8,M)
Par(3) = ParD(9,M)
Par(4) = ParD(10,M)
Par(5) = ParD(11,M)
Par(6) = ParD(6,M)
CondM = FK(iModel,       h, Par)
CondF = FK(iModel, hNew(i), Par)
SinkIm(i) = 0.5 * (CondM + CondF) * (hNew(i) - h)
if(i.eq.N .and. abs(hCritA - hNew(N)).lt.-0.001*hCritA .and.
                abs(hCritA - h).lt.-0.01*hCritA) SinkIm(i) = 0.
```
- `FH(iModel, SeIm, ParD(7,M))` passes array element `ParD(7,M)` to `real Par(10)` (`MATERIAL.FOR:354`); for `iModel=0`, `FH` reads only `Par(1..4)` = `ParD(7..10,M)` (`MATERIAL.FOR:356-360,373-374`). Note: `FH` clamps `Qee` to `[QeeM, 0.999999999999999d0]` (`:373`), so if `SeIm <= 0` (`ThOldIm == ParD(7,M)`), `h = FH(...)` returns the dry floor `-1.d37` (`:374`).
- `FK` receives `Par(1..6)` with `Par(5) = ParD(11,M)` ($K_{s,\mathrm{im}}$) and `Par(6) = ParD(6,M)` (mobile `BPar` / tortuosity $l$).
- **Crucial `1.e-37` floor (`MATERIAL.FOR:28,79`):** `Ks = amax1(Par(5), 1.e-37)`. Even when `ParD(11,M) = 0.0`, `CondM` and `CondF` are at least `1.e-37`, yielding nonzero `SinkIm` ($\sim 10^{-36}$), as already verified in `planning/master/WATER_TRANSIENT_DIAGNOSIS_21R_MODEL7.md:42` and `solute_fortran_compat/dual_domain.rs:281`.
- **Top-node dry-atmosphere shutoff (`WATFLOW.FOR:1054-1055`):** At `i = N` (top node), if both `hNew(N)` and `h` are within `0.1%` (`-0.001*hCritA`) and `1%` (`-0.01*hCritA`) of `hCritA` (`hCritA < 0`), `SinkIm(N)` is forced to `0.`. Note `hNew(i)` is the value at `WatFlow` entry (the `Update` predictor from the previous step, `WATFLOW.FOR:1097-1103`).

### 4.4 Rate Clamping, Immobile Update, and Integral (`WATFLOW.FOR:1057-1072`)

- **Positive `SinkIm(i) > 0.` (`:1057-1061`, mobile $\to$ immobile):**
  `TrMaxIm = (ParD(8,M) - ThOldIm(i)) / dt`
  `if(iDualPor.eq.1) TrMaxIm = min(DeltaTh/dt, TrMaxIm)`
  `if(SinkIm(i).gt.TrMaxIm) SinkIm(i) = TrMaxIm`
- **Negative `SinkIm(i) < 0.` (`:1062-1066`, immobile $\to$ mobile):**
  `TrMaxIm = -(ths(M) - ThOld(i)) / dt`
  `if(iDualPor.eq.1) TrMaxIm = max(DeltaTh/dt, TrMaxIm)`
  `if(SinkIm(i).lt.TrMaxIm) SinkIm(i) = TrMaxIm`
- **Immobile update (`:1068`):**
  `ThNewIm(i) = max(min(ThOldIm(i) + SinkIm(i)*dt, ParD(8,M)), ParD(7,M))`
- **Domain integral (`:1070-1071`):**
  `if(i.ge.2) WTransf = WTransf + (SinkIm(i-1) + SinkIm(i))/2. * (x(i) - x(i-1))`
  (Notice line `1071` is an active continuation with `!` in column 6; ADR 0007).

### 4.5 Precision (`f32` vs `f64`)

- `DualPor` (`WATFLOW.FOR:1027-1075`) has no `implicit double precision`; all local variables and arguments (`ThOld`, `ThOldIm`, `ThNewIm`, `SinkIm`, `ParD`, `dt`, `hNew`, `hCritA`, `x`, `WTransf`, `Se`, `SeIm`, `DeltaTh`, `TrMaxIm`, `h`, `CondM`, `CondF`, `Par`) are single-precision `REAL*4` (`f32`).
- `FH` and `FK` (`MATERIAL.FOR:18,352`) declare `implicit double precision(A-H,O-Z)` while taking `real` arguments (`Qe, h, Par(10)`), converting internally to `f64` and narrowing return values via `sngl()` (`as f32`) at `MATERIAL.FOR:79,146,148,374`.
- Existing reference implementation for the `DualPor` kernel: `crates/hydrus-core/src/solute_fortran_compat/dual_domain.rs:107-315` reproduces these exact `f32`/`f64` boundaries using `DefaultReal`.

---

## 5. Water Mass-Balance Accounting (`WATFLOW.FOR`, `OUTPUT.FOR`)

### 5.1 Mobile PDE Nodal Equations (`WATFLOW.FOR:200-303, 393-427`)

In `Reset` (`WATFLOW.FOR:173-304`, with `lDensity=.false.`, `lVapor=.false.`, `lWTDep=.false.`, `lCentrif=.false.` for water-only G35):
- **Node `1` (bottom, `:200-223`, `dx = (x(2)-x(1))/2`):**
  `PB = B - Sink(1)*dx + F2*hNew(1) - (ThNew(1)-ThOld(1))*dx/dt + rBot`
  `if(iDualPor.gt.0) PB = PB - SinkIm(1)*dx` (`:223`)
- **Interior nodes `2..N-1` (`:230-256`, `dx = (dxA+dxB)/2`):**
  `P(i) = F2*hNew(i) - (ThNew(i)-ThOld(i))*dx/dt - B - Sink(i)*dx`
  `if(iDualPor.gt.0) P(i) = P(i) - SinkIm(i)*dx` (`:255`)
- **Node `N` (top, `:270-294`, `dx = (x(N)-x(N-1))/2`):**
  `PT = F2*hNew(N) - (ThNew(N)-ThOld(N))*dx/dt - Sink(N)*dx - B`
  `if(iDualPor.gt.0) PT = PT - SinkIm(N)*dx` (`:286`)
  `vTop = -sngl(ST)*hNew(N-1) - sngl(RT)*hNew(N) + sngl(PT)` (`:293`)
  `PT = PT - rTop` (`:294`)
- **`Shift` atmospheric boundary flux (`WATFLOW.FOR:400-402`, `dx = x(N)-x(N-1)`):**
  `vTop = -(Con(N)+Con(M))/2.*((hNew(N)-hNew(M))/dx + Grav) - (ThNew(N)-ThOld(N))*dx/2./dt - Sink(N)*dx/2.`
  `if(iDualPor.gt.0) vTop = vTop - SinkIm(N)*dx/2.` (`:402`)
  (Note: `Shift` seepage-face bottom check `vBot` at `:377-378` does **not** include `+ SinkIm(1)*dx/2.`.)

Summing the discrete nodal equations from `1` to `N` yields the mobile-domain discrete conservation identity (positive `vBot` into soil at bottom, positive `vTop` out of soil at top, positive `SinkIm` out of mobile into immobile):
$$\sum_{i=1}^{N} w_i (\theta_{m,i}^{n+1} - \theta_{m,i}^n) = (v_{\mathrm{bot}} - v_{\mathrm{top}} - v_{\mathrm{root}})\,\Delta t - \Delta t \sum_{i=1}^{N} w_i\,\mathrm{SinkIm}_i$$
where $w_1 = \frac{x_2-x_1}{2}$, $w_i = \frac{x_{i+1}-x_{i-1}}{2}$, $w_N = \frac{x_N-x_{N-1}}{2}$, and by trapezoidal rule $\sum_{i=1}^{N} w_i\,\mathrm{SinkIm}_i = \sum_{i=1}^{N-1} \frac{\mathrm{SinkIm}_i + \mathrm{SinkIm}_{i+1}}{2}(x_{i+1}-x_i) = \mathrm{WTransf}$.

### 5.2 `TLInf` & `SubReg` Balance Quantities (`OUTPUT.FOR`)

| Quantity | Routine | Formula & Anchors | Mobile / Immobile scope |
| --- | --- | --- | --- |
| `vT` (`vTop`) | `TLInf` | `OUTPUT.FOR:31-32,38`: includes `-SinkIm(N)*dxN/2.` | top boundary flux (+ out) |
| `vB` (`vBot`) | `TLInf` | `OUTPUT.FOR:36-37`: **omits** `+SinkIm(1)*dx1/2.` | bottom boundary flux (+ in) |
| `CumQ(11)` | `TLInf` | `CumQ(11) = CumQ(11) + WTransf*dt` (`OUTPUT.FOR:81`) | cumulative transfer ($M \to \mathrm{Im}$) |
| `wCumT`, `wCumA` | `TLInf` | `wCumT += (vBot - vTop - vRoot)*dt`; `wCumA += (\|vBot\|+\|vTop\|+\|vRoot\|)*dt` (`:82-83`) | net & absolute external fluxes |
| `Volume` (`TLInf`) | `TLInf` | `sum dx*(ThNew(i)+ThNew(j))/2. + dx*(ThNewIm(i)+ThNewIm(j))/2.` (`OUTPUT.FOR:137-151`) | **total** (mobile + immobile) |
| `Volume` (`SubReg`) | `SubReg` | `sum VNewi` (`OUTPUT.FOR:426`) | **mobile only** |
| `VolumeIm` | `SubReg` | `sum dx*(ThNewIm(i)+ThNewIm(j))/2.` (`OUTPUT.FOR:441`) | **immobile only** |
| `SubVol(Lay)`, `Change`, `SubCha(Lay)` | `SubReg` | sums `VNewi` (`:427-429`) and `VNewImi` (`:442-444`) | **total** (mobile + immobile) |
| `WatIn(i)`, `DeltW` | `SubReg` | `WatIn(i) = vNewi + vNewImi` at `PLevel=0` (`:547`); `DeltW += abs(WatIn(i) - vNewi - vNewImi)` (`:552`) | **total** (mobile + immobile) |
| `wVolI` | `SubReg` | `wVolI = Volume + VolumeIm` at `PLevel=0` (`OUTPUT.FOR:643-644`) | initial **total** storage |
| `wBalT`, `wBalR` | `SubReg` | `wBalT = Volume - wVolI - wCumT + VolumeIm` (`OUTPUT.FOR:656`); `wBalR = abs(wBalT)/amax1(DeltW, wCumA)*100.` (`:658-660`) | total-system water balance error |
| `NodOut` (`NOD_INF.OUT`) | `NodOut` | Prints `SinkIm(i)` (`WTrans`) and `ThNewIm(i)` (`Im.Moist.`) in columns 5–6 in place of `Con(i)` and `Cap(i)` when `iDualPor > 0` (`OUTPUT.FOR:746-757,832-833,898-902`) | per-node mobile `thN` + `SinkIm`, `ThNewIm` |
| `ObsNod` (`OBS_NODE.OUT`) | `ObsNod` | Prints `Th(i) = ThNew(Node(i)) + ThNewIm(Node(i))` (`OUTPUT.FOR:939-941`) | **total** water content at observation nodes |

---

## 6. Suspected Source Defects & Quirks (Flagged for Triage)

Per task constraints, none of these are edited here; they are recorded for `docs/FORTRAN_SOURCE_DEFECTS.md` triage and ADR 0026 (`35.2.3`) decisions:

1. **Q-1 — `WatFlow` `goto 11` retry skips `DualPor` (`WATFLOW.FOR:43-48,136-149`):** On non-convergence with `dt > dtMin`, `WatFlow` reduces `dt = amax1(dt/3, dtMin)` and jumps to `11 continue`, skipping `DualPor`. Consequently, `SinkIm` and `ThNewIm` stay evaluated at the initial `dt`, while `Reset` applies `SinkIm` over `dt_retry`, introducing a mobile/immobile storage mismatch $(\Delta t_{\mathrm{init}} - \Delta t_{\mathrm{retry}}) \sum_i w_i \mathrm{SinkIm}_i$ on any step that retries.
2. **Q-2 — `TLInf` `vB` and `Shift` `vBot` omit `SinkIm(1)*dx1/2.` (`OUTPUT.FOR:36-38`; `WATFLOW.FOR:377-378` vs `WATFLOW.FOR:223`):** `Reset` subtracts `SinkIm(1)*dx` from `PB`, and `TLInf` `vT` + `Shift` `vTop` include `-SinkIm(N)*dx/2.`, whereas `TLInf` `vB` and `Shift` `SeepF` `vBot` omit `+SinkIm(1)*dx1/2.`. Whenever `SinkIm(1) != 0` with Dirichlet bottom (`KodBot > 0`), `vBot` and `wCumT` / `wBalT` carry a bias of $\mathrm{SinkIm}(1)\frac{x_2-x_1}{2}\Delta t$.
3. **Q-3 — `iDualPor=2` negative `SinkIm` clamp omits `QrIm` floor (`WATFLOW.FOR:1062-1068`):** When `SinkIm(i) < 0` for `iDualPor=2`, `TrMaxIm = -(ths(M) - ThOld(i))/dt` only guards mobile oversaturation (`ths`), not immobile depletion below `ParD(7,M)` (`QrIm`). If `ThOldIm(i) + SinkIm(i)*dt < ParD(7,M)`, line `:1068` clamps `ThNewIm(i)` to `ParD(7,M)` while `Reset` still receives the unclamped `SinkIm(i)`, violating total-water mass balance. (In `iDualPor=1`, `DeltaTh/dt` keeps `ThOldIm + SinkIm*dt >= ParD(7,M)` whenever `Se >= 0`.)
4. **Q-4 — `hCritA` shutoff in `DualPor` (`WATFLOW.FOR:1054-1055`):** Checks `abs(hCritA - hNew(N)) < -0.001*hCritA` and `abs(hCritA - h) < -0.01*hCritA` (asymmetric `0.001` vs `0.01`, using pre-Picard `hNew(N)`).
5. **Q-5 — `InitW` un-clamped immobile split (`INPUT.FOR:481-485`):** `ThNewIm(i) = ThTotal - ThMobile` is not bounded to `[ParD(7,M), ParD(8,M)]`; if outside bounds on step 1, `SeIm` can be `< 0` (`WATFLOW.FOR:1037`) before `:1068` clamps `ThNewIm`.
6. **Q-6 — `TLInf` vs `SubReg` `Volume` definition & `lDensity` mismatch (`OUTPUT.FOR:145-150` vs `:426,436-441`):** `TLInf` sums mobile+immobile into `Volume` (with `lDensity` commented out on `VNewImi`), whereas `SubReg` separates `Volume` (mobile) and `VolumeIm` (immobile). (Water-only G35 has `lDensity=.false.`.)

---

## 7. Existing Rust Codebase Inventory & Cross-Physics Rejection Scope

- **`crates/hydrus-core/src/hydraulics/mod.rs:25-36`:** `HydraulicModelSelector` currently accepts only `0 => VanGenuchten` and rejects all other selectors with `HydraulicError::UnsupportedSelector`.
- **`crates/hydrus-core/src/water_solver.rs:26-50`:** `WaterProductConfig::new(i_model, domain_count)` enforces `i_model == 0` and `domain_count == 1`, rejecting anything else with `WaterStepError::UnsupportedConfiguration`.
- **`crates/hydrus-core/src/water_state.rs:8-174`:** `WaterState` stores `time`, `heads`, `water_contents`, `accounting`, `atmospheric`; `WaterWorkspace` snapshots and restores all accepted fields on trial failure (`:155-173`). No immobile-domain state exists yet in `WaterState` / `WaterWorkspace`.
- **`crates/hydrus-core/src/solute_fortran_compat/dual_domain.rs:107-315`:** Existing source-compatible `DualPor` implementation (`dual_porosity_exchange`, `retention_head`, `conductivity`) used by the solute-compat runner (`crates/hydrus-core/tests/solute_fortran_compat_harness.rs`). Kept intact per `AGENTS.md` / ADR 0015.
- **`crates/hydrus-core/src/heat/config.rs:23,51,176`:** Already rejects `i_dual_por != 0` with `HeatConfigError::DualPorosityNotSupported`.

### Typed Rejection Matrix (Decision D-4 & ADR 0021)

The G35 water-only dual-porosity product (`hydrus-core` public solver) must accept **only** water-only `iDualPor=1` (`iModel=6` -> `0`) and `iDualPor=2` (`iModel=7` -> `0`), and reject with typed errors (`HydraulicError` / `WaterStepError`):
1. `iModel=8` (dual-permeability) and any unsupported `iModel` selector (`1, 2, 3, 4, 5, 9, <0, >9`) at the dual-porosity selector/config boundary. (If Durner `iModel=5` is encountered, it must be explicitly distinguished from `iDualPor=1,2` and rejected unless separately enabled.)
2. Cross-physics combinations with `iDualPor > 0`: `iHyst > 0` (hysteresis), `lTemp` (heat), `lVapor` (vapor), `lEnBal` (surface energy balance), `lChem` (solute transport in public `WaterState` API; compat solute runner remains separate), `lDensity`, `lCentrif`, `lWTDep`, `TauW > 0`.
3. Invalid dual-porosity material parameters: non-finite values, `Qr >= Qs`, `QrIm >= QsIm`, `Alpha <= 0` or `n <= 1`, and for `iDualPor=2`: `Alfa2 <= 0`, `n2 <= 1`, `KsIm < 0`; for `iDualPor=1`: `Omega < 0`.
4. Invalid/mismatched immobile state lengths or non-finite initial `theta_immobile` (plus `theta_immobile` outside `[QrIm, QsIm]` if validated at state construction).

---

## 8. Test-Case Requirements (Waves 9–12)

To validate G35 (`35.9.1` reference fixtures, `35.9.2` kernels, `35.10.1` solver integration, `35.11.1` measurement, `35.12.1` acceptance), the test suite requires:

1. **Pinned Fortran Reference Cases (`tools/run_dual_porosity_reference.py`, `reference/dual_porosity_fortran/`):**
   - **DP-1 (`iDualPor=1`, positive exchange, wetting):** Based on `model6_exchange` (with `lChem=f`, `lWat=t`), Dirichlet wet bottom / negative initial head, verifying `SinkIm > 0`, immobile storage rise, and mobile sink response.
   - **DP-2 (`iDualPor=1`, reverse exchange, drainage):** Draining profile (`ThOldIm` wet, mobile drying) exercising `SinkIm < 0` and negative `DeltaTh` clamping (`WATFLOW.FOR:1062-1066`).
   - **DP-3 (`iDualPor=1`, zero exchange control):** `Omega = 0.0` (`ParD(9,M)=0`), verifying `SinkIm = 0`, `ThNewIm` stays constant, and mobile trajectory matches single-domain `iModel=0`.
   - **DP-4 (`iDualPor=2`, head-driven exchange, wetting & drainage):** Based on `model7_exchange` (`lChem=f`, `ParD(11,M) > 0`), plus a drainage or atmospheric-head case exercising `FH`/`FK` evaluation, positive/negative `SinkIm`, and `hCritA` surface shutoff (`WATFLOW.FOR:1054-1055`).
   - **DP-5 (`iDualPor=2`, `KsIm = 0.0` floor check):** Based on `model7_no_exchange` (`lChem=f`, `ParD(11,M) = 0.0`), verifying `1.e-37` `Ks` floor behavior (`MATERIAL.FOR:28`).
   - **DP-6 (`lInitW = .true.` initialization & layered `NMat > 1`):** Verifies `InitW` total-water split (`INPUT.FOR:481-485`) and multi-material `MatNum` indexing.
   - **DP-7 (`WatFlow` retry step under `iDualPor=1` or `2`):** Coarse initial `dt` forcing Picard `MaxIt` retry (`dt -> dt/3`), explicitly measuring the impact of Q-1 (`goto 11` skipping `DualPor`) for Gate DP-1 bounds analysis.
2. **Kernel Unit Tests (`hydraulics/dual_porosity.rs`):**
   - Exact `iDualPor=1` (`Se`, `SeIm`, `DeltaTh`, positive/negative clamps) and `iDualPor=2` (`FH`, `FK`, `Ks` floor, `hCritA` shutoff, positive/negative clamps) checks.
   - Initializer checks for `InitDualPor` (`lInitW=false`, both `iDualPor=1` and `2`) and `InitW` (`lInitW=true`).
   - Distinction and typed rejection tests for Durner `iModel=5` vs `iDualPor=1,2` vs `iModel=8` dual-permeability.
3. **Solver Structural, Rollback, Allocation & Mass-Balance Tests (`water_solver.rs`, `water_transaction`, `allocation_contract`, `dual_porosity_parity.rs`):**
   - **Rollback atomicity:** Force non-convergence (`MaxIt` too small or `dt < dtMin`) and assert `WaterState` (`heads`, `water_contents`, `theta_immobile`, `time`, `accounting`) is bit-identical before and after failed step.
   - **Allocation contract:** Zero heap allocations inside `advance_water_step` / `advance_atmospheric_step` when `iDualPor=1,2` is active; non-dual-porosity and hysteresis runs remain bit-identical and allocation-free.
   - **Mass balance:** Assert mobile + immobile storage change minus net boundary flux (including `vTop` / `vBot` and `CumQ(11)` `WTransf * dt` cross-check) closes to machine/policy tolerance across multi-step runs and step retries.
   - **Cross-physics rejection:** Typed errors for `iDualPor > 0` combined with hysteresis (`iHyst > 0`), heat/vapor, or unsupported `iModel`.

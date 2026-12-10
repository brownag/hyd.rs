# M7 Hysteresis (`iHyst=1,2,3`, `IKappa=±1`) Fortran Source Audit

**Status:** Facts only (planning-only audit).  
**Governing plan:** `planning/EXECUTION_PLAN_35.md` (Task `35.1.3`, Goal G29, Decision D-4).  
**Source directory:** `src_reference/` (`HYSTER.FOR`, `WATFLOW.FOR`, `MATERIAL.FOR`, `HYDRUS.FOR`, `INPUT.FOR`, `OUTPUT.FOR`). Nothing here modifies code or `docs/FORTRAN_SOURCE_DEFECTS.md`.

---

## 1. Scope & Mode Overview

HYDRUS-1D (`HYDRUS.FOR:20`, `INPUT.FOR:551`) implements **two completely separate hysteresis engines** selected by `(iModel, iHyst)` and initial branch `IKappa ∈ {-1, +1}`:

| `iHyst` | Model | Engine & Routines | What is hysteretic | Initial branch `IKappa` |
|---|---|---|---|---|
| `0` | Non-hysteretic | `SetMat` (`WATFLOW.FOR:64`) | Neither $\theta(h)$ nor $K(h)$ | `IKappa = -1` forced (`INPUT.FOR:587`) |
| `1` | Kool & Parker (1987) — retention only | `MatIn` (`INPUT.FOR:583-680`), `SetMat` (`WATFLOW.FOR:433-568`), `Hyster` (`WATFLOW.FOR:778-842`) | $\theta(h)$ and $C(h)$ via `AThS`, `ThRR`, `AhW`, `AThW`; $K(h)$ uses `AKW=1` (`INPUT.FOR:657`), `AKS=1`, `ConR=0` (`WATFLOW.FOR:824-830,835-839`), though evaluated at shifted head $h/(A_h A_{hW})$ when `Kappa=+1` (`WATFLOW.FOR:473-474`) | `-1` (drying) or `+1` (wetting), read in `MatIn` (`INPUT.FOR:585`) |
| `2` | Kool & Parker (1987) — retention + conductivity | Same as `iHyst=1`, with `AKW=KsW/KsD` (`INPUT.FOR:658`) and conductivity scanning updates (`WATFLOW.FOR:826-830,837-839`) | Both $\theta(h), C(h)$ and $K(h)$ | `-1` or `+1` (`INPUT.FOR:585`) |
| `3` | Lenhard (Nov 2004) — water-wet K–S–P with entrapped air | `Hyst`, `HysterIni`, `PATH`, `HAWPATH`, `DRAIN`, `DRY`, `WET`, `UPDATEHYST` (`HYSTER.FOR:6-755`); bypasses `SetMat` and `Hyster` (`WATFLOW.FOR:63-77,164-166`) | Apparent/effective/actual saturation (`ASW`, `ESW`, `SW`), entrapped air (`ESAT`, `SARW`, `RSWAW`), `DWW`, `PERMW`; 7-path scanning stack (`iPath=7`, `HYSTER.FOR:37`) | `-1` (main drainage, `iHyst=1` in `/properties/`, `HYSTER.FOR:44`) or `+1` (main imbibition, `iHyst=2`, `HYSTER.FOR:45`); `iHyst=3` branch in `HysterIni:212-227` is unreachable |

**Selector / material input coupling (`INPUT.FOR:551-668`):**
- `MatIn` reads `iModel, iHyst` (`INPUT.FOR:551`). If `iModel.eq.8` (dual-permeability), program stops (`INPUT.FOR:562-568`).
- If `iHyst > 0`, `MatIn` reads `IKappa` (`INPUT.FOR:583-586`), sets `Kappa(i)=IKappa` and `KappaO(i)=IKappa` for `i=1..NumNP` (`INPUT.FOR:589-592`), and reads **10 parameters per material** (`INPUT.FOR:648-649`):
  - `ParD(1..7, M)`: `Qr`, `Qs` (`ThsD`), `Alfa` (`AlfaD`), `n`, `Ks` (`KsD`), `l`, `Qm`.
  - `ParW(2, M)` (`QsW`), `ParW(3, M)` (`AlfaW`), `ParW(5, M)` (`KsW`).
  - Derived `ParW` fields (`INPUT.FOR:653-666`): `ParW(1,M)=ParD(1,M)`, `ParW(4,M)=ParD(4,M)`, `ParW(6,M)=ParD(6,M)`, `ParW(7,M)=ParW(1,M)+AThW(M)*(ParD(7,M)-ParD(1,M))`, `ParD(8..10,M)=(Qr,Qs,Ks)`, `ParW(8..10,M)=(QrW,QsW,KsW)`.
  - Note: `MatIn` does not guard against `iModel != 0` when `iHyst > 0`, although `write(50,112)` only triggers for `iModel.eq.0.and.iHyst.gt.0` (`INPUT.FOR:598-599`), and `HYSTER.FOR` (`iHyst=3`) hardcodes van Genuchten (`iModel=0`) equations (`HYSTER.FOR:458,550-552,608-610`).
- **Scope note (Plan 35 D-4):** G29 covers water-only hysteresis (`iHyst=1,2,3`, `IKappa=±1`); cross-physics combinations (solute, heat, vapor, dual porosity, dual permeability) are rejected with typed errors in Rust.

---

## 2. Input & State Variables Inventory

### 2.1 Material-level parameters (`NMat` / `NMatD=20`, `HYDRUS.FOR:49`)

| Symbol | Source declaration / assignment | Meaning | Used by `iHyst=1,2` | Used by `iHyst=3` |
|---|---|---|---|---|
| `ParD(1..7,M)` | `INPUT.FOR:648-650` (`ParD(7,M)=amax1(ParD(7,M),ParD(2,M))`) | Drying `Qr, QsD, AlfaD, n, KsD, l, Qm` | Yes (`SetMat`, `Hyster`, `GenMat`) | Uses `ParD(1..5,M)` (`HYSTER.FOR:51,53,61,65,77,79-80`); ignores `l=ParD(6)` (uses `0.5`, `:514,567,625`) and `Qm=ParD(7)` |
| `ParW(2,3,5,M)` | `INPUT.FOR:648-649,653-666` | Wetting `QsW, AlfaW, KsW` (plus copied `Qr, n, l`) | Yes (`MatIn`, `Hyster`, `InitW`) | Uses `ParW(2,3,4,M)` (`HYSTER.FOR:52,57,65`); **ignores `ParW(5,M)` (`KsW`)** (`HYSTER.FOR:79` uses `ParD(5,m)`) |
| `AhW(M)` | `INPUT.FOR:655`: `ParD(3,M)/ParW(3,M)` | Scaling factor $\alpha_D/\alpha_W$ | Yes (`SetMat:473-474,555`) | Unused (`HYSTER.FOR` uses `ALPHAI=ParW(3,m)` directly, `:52`) |
| `AThW(M)` | `INPUT.FOR:656`: `(ParW(2,M)-ParW(1,M))/(ParD(2,M)-ParD(1,M))` | Saturation-span ratio $(Q_{sW}-Q_r)/(Q_{sD}-Q_r)$ | Yes (`SetMat:555-556`) | Unused (`HYSTER.FOR` computes `SARWI`, `:65`) |
| `AKW(M)` | `INPUT.FOR:657-658`: `1.0` (`iHyst=1`), `ParW(5,M)/ParD(5,M)` (`iHyst=2`) | Conductivity ratio $K_{sW}/K_{sD}$ | Yes (`SetMat:554`) | Unused |
| `thr(M), ths(M), hSat(M), ConSat(M)` | `INPUT.FOR:792-797` (`GenMat`, from `ParD`) | Drying `Qr`, `QsD`, air-entry `hSat`, `KsD` | Yes (`WatFlow:111-118`, `SetMat:470-526,552,556`) | `WatFlow:111-118` convergence check reads `hSat, ths, thr`; `SubReg` (`OUTPUT.FOR:484-485`) reads `ths` |
| `hTab, ConTab, CapTab, TheTab` | `INPUT.FOR:775-809` (`GenMat`) | Precomputed hydraulic tables (`lTable`) | Yes if `lTable=.true.` (`SetMat:480-547`) | Bypassed in `Hyst`; `GenMat` still builds them (`HYDRUS.FOR:219`) |

### 2.2 Nodal state arrays for `iHyst=1,2` (`NumNP <= NumNPD=1001`, `HYDRUS.FOR:48,87-89`)

| Array | Initial value (`INPUT.FOR:589-592,676-679`) | Updated where | Restored on `WatFlow` retry (`WATFLOW.FOR:136-141`)? |
|---|---|---|---|
| `Kappa(i)` | `IKappa` (or from `Hysteresis.in` via `HysterIn`, flipped — see §7) | `Hyster` (`WATFLOW.FOR:794`) at `Iter=2` | **Yes**: `Kappa(i)=KappaO(i)` (`WATFLOW.FOR:137`) |
| `KappaO(i)` | `IKappa` (`INPUT.FOR:591`) | `Hyster` (`WATFLOW.FOR:792`) at `Iter=2` | Unchanged on retry (holds pre-`Iter=2` branch) |
| `AThS(i)` | `1.0` (`INPUT.FOR:676`) | `Hyster` (`WATFLOW.FOR:820,822,832`) on reversal | **NO** (stays mutated after aborted `Iter=2` reversal; see §3.3 & §7) |
| `ThRR(i)` | `ParD(1,M)` (`INPUT.FOR:678`) | `Hyster` (`WATFLOW.FOR:823,834`) on reversal | **NO** |
| `AKS(i)` | `1.0` (`INPUT.FOR:677`) | `Hyster` (`WATFLOW.FOR:824,828,835,837`) on reversal | **NO** |
| `ConR(i)` | `0.0` (`INPUT.FOR:679`) | `Hyster` (`WATFLOW.FOR:825,829,836`) on reversal | **NO** |
| `ConO(i)` | Uninitialized until `SetMat` (`HYDRUS.FOR:224`) | `SetMat` (`WATFLOW.FOR:558`): `if(Iter.eq.0) ConO(i)=Con(i)` | Overwritten at `Iter=0` of retry (`WATFLOW.FOR:558`) |
| `Ah(i), AK(i), ATh(i)` | Read/interpolated in `NodInf` (`INPUT.FOR:259-261,292-294`) | Static nodal scaling factors | Static (not mutated) |

### 2.3 `HYSTER.FOR` (`iHyst=3`) state in `common /glob/`, `/properties/`, `/local/`

`common /glob/` (`HYSTER.FOR:17-18`, `implicit real*8`, hardcoded length `1001` — **no `NumNP <= 1001` bounds check**):

| Array | Shape & Type | Initial value (`HysterIni`, `HYSTER.FOR:124-233`) | Mutated when |
|---|---|---|---|
| `RHSW(1001,7)` | `real*8` | `RHSW(:,1)=0`; `RHSW(:,2)=0` (`IKappa=-1`, `:193`) or `1.D+3` (`IKappa=+1`, `:205`); `RHSW(:,2)=1.D+5, RHSW(:,3)=0` (`iHyst=3` dead branch, `:218-219`); cols 3..7 uninitialized when `IKappa=±1` | Only in `UpdateHyst` (`iKod=1,3`: `:686,699,711,727,740,745`) |
| `RASW(1001,7)` | `real*8` | `RASW(:,1)=1`; cols 3..7 alternating `0` (odd) / `1` (even) (`:146-167`); `RASW(:,2)=1` (`IKappa=-1`, `:194`) or `0` (`IKappa=+1`, `:206`) | Only in `UpdateHyst` (`iKod=1,3`: `:681,684,687,694,697,700,706,709,712,722,725,728,741,746`) |
| `SARW(1001)` | `real*8` | `0.D0` (`:174`) | `PATH:275`: `if(RSW.eq.0.) SARW(N)=SARWI` (runs on `iKod=2` too, idempotent from `RSWAW`); `UpdateHyst:671`: `if(ASW<RSWAW(N)) SARW(N)=(1-ESW)/(1+RAW*(1-ESW))` |
| `RSWAW(1001)` | `real*8` | `1.D0` (`:175,197`) for `IKappa=-1`; `0.D0` (`:209,224`) for `IKappa=+1` | Only in `UpdateHyst` (`:670`): `if(ASW<RSWAW(N)) RSWAW(N)=ASW` |
| `PHSW(1001)` | `real*8` | `0` (`:196,222`) or `1.D+3` (`:207`); updated in `UpdateHyst` (`:688,701,713,729,742,747,750`) | **Overwritten on every `Hyst` call (`:70`)**: `PHSW(n) = -hOld(n)` |
| `MPSW(1001)` | `integer*4` | `3` (`:173`) | Only in `UpdateHyst` (`:735`): `MPSW(N)=MPSW1` |
| `JJH(1001)` | `integer*4` | `0` (`IKappa=-1`, `:195`) or `1` (`IKappa=+1`, `:208`) | Only in `UpdateHyst` (`:733`): `JJH(N)=JJJH` |
| `IPSW(1001)` | `integer*4` | `1` (`IKappa=-1`, `:198`) or `2` (`IKappa=+1`, `:210`) | Only in `UpdateHyst` (`:734`): `IPSW(N)=IPSW1` |

`common /properties/` (`HYSTER.FOR:15-16`): `ALPHAD, ALPHAI, XN, XM, XXM, SM, SARWI, IPATH (=7), IHYST (=1 overwritten each call, :42), XNW, XMW, XXMW`.  
`common /local/` (`HYSTER.FOR:19-20`): per-node scratch `SW, SRAW, SAT, RSW, RAW, PERMW, MPSW1, JJJH, IPSW1, ILSW, ESW, ESAT, ASW, DWW`.

---

## 3. Call Order, Picard Loop, and Step Retry/Rollback

### 3.1 Initialization sequence (`HYDRUS.FOR:196-235`)

1. `NodInf` (`HYDRUS.FOR:196`, `INPUT.FOR:208-353`): reads `x, hOld, MatNum, Ah, AK, ATh`, sets `hNew=hOld`, `hTemp=hOld` (`INPUT.FOR:346-347`).
2. `MatIn` (`HYDRUS.FOR:201`, `INPUT.FOR:536-681`): reads `iModel, iHyst`, `IKappa` (`:585`), sets `Kappa=KappaO=IKappa`, reads `ParD/ParW`, derives `AhW, AThW, AKW`, clamps `hNew(i)` (`:675`), initializes `AThS=1, AKS=1, ThRR=Qr, ConR=0`.
3. `HysterIn` (`HYDRUS.FOR:206-209`, `INPUT.FOR:732-758`): called ONLY if `iHyst.gt.0.and.iHyst.ne.3`. Silently returns if `Hysteresis.in` fails to open (`:744,755`). Otherwise reads `ThOld(i), KappaO(i)` and calls `Hyster(..., TolTh=-1.)` (`:752-754`; see Defect SD-cand-1 in §7).
4. `InitW` (`HYDRUS.FOR:214-218`, `INPUT.FOR:472-504`): if `lInitW` and `iModel < nTabMod`, converts `hNew` (interpreted as initial $\theta$) via `FH(iModel, Qe, ParD)` (`Kappa==-1`, `:489`) or `FH(iModel, Qe, ParW)` (`Kappa!=-1`, `:493`), and sets `hOld=hNew`, `hTemp=hNew` (`:495-496`).
5. `GenMat` (`HYDRUS.FOR:219-221`, `INPUT.FOR:762-848`): computes `hSat, ConSat, thr, ths` and lookup tables from `ParD`.
6. Initial material evaluation (`HYDRUS.FOR:223-233`):
   - `iHyst != 3`: calls `SetMat` (`:224-229`) with `ThOld` as `theta` and `IterW=0` (sets `ConO(i)=Con(i)` at `WATFLOW.FOR:558`).
   - `iHyst == 3`: calls `Hyst(..., ThOld, Con, Cap, IKappa, 1)` (`:231-232`), which runs `HysterIni`, evaluates `Path`, calls `UpdateHyst` (`iKod=1`, `HYSTER.FOR:76`), writes `ThOld, Con, Cap, Kappa`, and returns.

### 3.2 Time-step and Picard iteration order (`HYDRUS.FOR:419-700`, `WATFLOW.FOR:48-169`)

Inside each time step (`WATFLOW.FOR:48-169`), `Iter=0` (`:50`):

```
label 11: Iter = 0; ConvgF = .true.
  [optional WLayer ponding end reset, WATFLOW.FOR:53-58]
label 12: (Picard iteration Iter = 0, 1, 2, ...)
  1. if (iHyst .ne. 3) then
       call SetMat(...)            ! WATFLOW.FOR:64-69 (sets Con, Cap, ThEq; if Iter==0 sets ConO=Con)
       if (Iter .eq. 2 .and. iHyst .gt. 0)
         call Hyster(...)          ! WATFLOW.FOR:70-73 (reversal check & scanning update; AFTER SetMat!)
     else
       call Hyst(..., ThEq, Con, Cap, 0, 2)  ! WATFLOW.FOR:75-76 (iKod=2, NO UpdateHyst)
     end if
  2. call Reset(...)               ! WATFLOW.FOR:78-84 (ThNew = ThOld + (ThEq - ThOld)*Rate; assembles P,R,S)
  3. call Shift(...)               ! WATFLOW.FOR:86-89 (seepage/atm BC switching)
  4. hTemp(i) = hNew(i)            ! WATFLOW.FOR:90-92
  5. call Gauss(...)               ! WATFLOW.FOR:93-94 (updates hNew)
  6. clamp hNew(i) to ±rMax, hCritA! WATFLOW.FOR:95-101
  7. Iter = Iter + 1; ItCum = ItCum + 1      ! WATFLOW.FOR:102-103
  8. Convergence test (ItCrit)     ! WATFLOW.FOR:106-127 (uses hSat, ths, thr, ATh from ParD!)
  9. Exit gate                     ! WATFLOW.FOR:128:
       if (.not.ItCrit .or. (Iter.le.1 .or. (Iter.le.2 .and. iHyst.gt.0))) then
         if (Iter .lt. MaxIt) goto 12
         else if (dt .le. dtMin) -> ConvgF = .false.; return   ! WATFLOW.FOR:131-134
         else -> ROLLBACK & RETRY (goto 11)                   ! WATFLOW.FOR:135-150
       end if
 10. ThNew(i) = ThNew(i) + Cap(i)*(hNew(i)-hTemp(i))*Rate     ! WATFLOW.FOR:153-155
 11. [WLayer ponding start, WATFLOW.FOR:157-162]
 12. if (iHyst .eq. 3)
       call Hyst(..., ThNew, Con, Cap, 0, 3)                  ! WATFLOW.FOR:164-166 (iKod=3 -> UpdateHyst!)
```

**Critical call-order consequences:**
1. **Minimum 3 Picard iterations (`Iter >= 3`):** `WATFLOW.FOR:128` forces continuation whenever `Iter <= 2 .and. iHyst > 0`, for **all** `iHyst = 1, 2, 3` (even though `iHyst=3` does not use the `Iter.eq.2` `Hyster` hook).
2. **`iHyst = 1, 2` lag at `Iter = 2`:** At `Iter = 2`, `SetMat` (`:64`) runs **before** `Hyster` (`:70`), and `Reset`/`Gauss` (`:78-94`) run immediately after `Hyster` using the **pre-reversal** `Con, Cap, ThEq`. If `ItCrit` passes at `Iter = 3` (`hNew_iter2` vs `hTemp_iter2`), `WatFlow` exits at `:128` without ever re-evaluating `SetMat` on the post-reversal scanning curve (`ThNew` at `:154` uses pre-reversal `ThNew` and `Cap`)! Only if `ItCrit` fails at `Iter = 3` does `Iter = 3` evaluate `SetMat` on the new scanning curve.
3. **`iHyst = 1, 2` `ThNew` seen by `Hyster`:** At `Iter = 2`, `Hyster` compares `ThNew(i)` (computed by `Reset` at `Iter = 1`, `:194`) against `ThOld(i)` (`:793`).
4. **`iHyst = 3` post-convergence overwrite (`WATFLOW.FOR:164-166`):** On `ItCrit = .true.`, `:154` computes the linearized `ThNew` update, and then `Hyst(..., ThNew, ..., 0, 3)` (`:165`) **overwrites** `ThNew(n) = SW(hNew(n))*ParD(2,m)` (`HYSTER.FOR:77`) and commits `/glob/` in `UpdateHyst` (`HYSTER.FOR:76`). (Note: when `ConvgF = .false.` at `:134`, `WatFlow` returns early without calling `iKod=3`.)
5. **End-of-step `Update` (`HYDRUS.FOR:695`, `WATFLOW.FOR:1079-1126`):** Copies `hOld=hNew`, `hTemp` (extrapolated if `lExtrap .and. hNew<0 .and. hOld<0`, `:1097-1103`), `ThOld=ThNew` (`:1108`). On `lSat` surface reset (`:1117-1123`), resets `hNew(NumNP)=hTemp(NumNP)=hOld(NumNP)=-0.005*xConv`.

### 3.3 Step retry / rollback (`WATFLOW.FOR:135-150`)

When `Iter >= MaxIt` and `dt > dtMin`:
- `WATFLOW.FOR:136-141`: for `i=1..NumNP`, sets `if(iHyst.gt.0) Kappa(i)=KappaO(i)`, `hNew(i)=hOld(i)`, `hTemp(i)=hOld(i)`, `TempN(i)=TempO(i)`.
- `WATFLOW.FOR:142-149`: restores `KodTop=KTOld`, `KodBot=KBOld`, `dt=amax1(dt/3, dtMin)`, `dtOpt=dt`, `t=tOld+dt`, recomputes `Rate`, sets `iTemp=0`, jumps to `11`.
- **Behavior by mode:**
  - **`iHyst = 1, 2` (partial rollback defect):** `Kappa` is restored to `KappaO`, **but `AThS`, `ThRR`, `AKS`, and `ConR` are NOT saved or restored**. If `Hyster` ran at `Iter=2` and reversed node `i` on the failed attempt, those four arrays keep the aborted branch's parameters on retry (`Iter=0` `SetMat` evaluates the old `KappaO` branch with the aborted branch's `AThS/ThRR/AKS/ConR` and overwrites `ConO(i)=Con(i)` at `:558`!). Even if `Hyster` did not reverse, `ConO` is recomputed at `Iter=0` of the retry (`:558`).
  - **`iHyst = 3` (rollback-safe `/glob/`, minor `Kappa`/`SARW` details):** Because `iKod=2` never calls `UpdateHyst` (`HYSTER.FOR:76`), `RHSW, RASW, RSWAW, MPSW, JJH, IPSW` remain untouched at their `tOld` converged values across all Picard iterations and retries. `PATH:275` (`if(RSW.eq.0.) SARW(N)=SARWI`) depends only on `RSWAW(N)`, so it is idempotent. On retry `:137` resets `Kappa(i)=KappaO(i)` (note `KappaO` is never updated after `MatIn` for `iHyst=3`), and `Iter=0` `Hyst(..., iKod=2)` immediately resets `Kappa(n)` from `JJH(n)` (`HYSTER.FOR:81-82`).

---

## 4. `iHyst = 1, 2` Kool–Parker Equations & Reversal Rules

### 4.1 Hydraulic evaluation (`SetMat`, `WATFLOW.FOR:469-558`)

Let $h_1 = \min(h_{\text{sat},M}, h_{\text{Temp},i}/(A_{h,i} A_T))$ for `Kappa=-1` (`:470`) or $h_{\text{Temp},i}/(A_{h,i} A_{hW,M} A_T)$ for `Kappa=+1` (`:473`), and analogously $h_2$ using $h_{\text{New},i}$ (`:471,474`), with $h_M = 0.1 h_1 + 0.9 h_2$ (`:476`). Here $A_T = 1$ when `!lWTDep` (`:456,460`). `SetMat` evaluates base drying properties `(Coni, Capi, Thei)` at $h_M$ (or $h_2$ for `iModel=nTabMod` capacity/theta, `:524-547`) using `ParD` or `ConTab/CapTab/TheTab` (`:477-548`), then scales:

- **Drying (`Kappa(i) == -1`, `WATFLOW.FOR:549-552`):**
  $$K_i = \text{Coni} \cdot A_{K,i} \cdot B_T \cdot A_{KS,i}, \quad C_i = \text{Capi} \cdot \frac{A_{\theta,i} A_{\theta S,i}}{A_{h,i} A_T}, \quad \theta_i = \theta_{r,M} + (\text{Thei} - \theta_{r,M}) A_{\theta,i} A_{\theta S,i}$$
- **Wetting (`Kappa(i) == +1`, `WATFLOW.FOR:553-556`):**
  $$K_i = K_{R,i} + \text{Coni} \cdot A_{K,i} \cdot B_T \cdot A_{KS,i} \cdot A_{KW,M}, \quad C_i = \text{Capi} \cdot \frac{A_{\theta,i} A_{\theta S,i} A_{\theta W,M}}{A_{h,i} A_{hW,M} A_T}, \quad \theta_i = \theta_{RR,i} + A_{\theta W,M} A_{\theta,i} A_{\theta S,i} (\text{Thei} - \theta_{r,M})$$

### 4.2 Reversal trigger & scanning-curve updates (`Hyster`, `WATFLOW.FOR:778-842`)

Executed at `Iter == 2` (`WATFLOW.FOR:70-73`) for each node `i = 1..NumNP`:
1. `KappaO(i) = Kappa(i)` (`:792`).
2. **Reversal test (`:793`):**
   $$\text{if } (\theta_{\text{New},i} - \theta_{\text{Old},i}) \cdot \kappa_i \ge -\text{TolTh} \implies \text{skip (no reversal)}$$
   - Drying ($\kappa_i = -1$) reverses to wetting ($\kappa_i = +1$) iff $\theta_{\text{New},i} - \theta_{\text{Old},i} > \text{TolTh}$.
   - Wetting ($\kappa_i = +1$) reverses to drying ($\kappa_i = -1$) iff $\theta_{\text{New},i} - \theta_{\text{Old},i} < -\text{TolTh}$.
3. On reversal (`Kappa(i) = -Kappa(i)`, `:794`), parameters are anchored at $(h_{\text{Old},i}, \theta_{\text{Old},i}, K_{O,i})$:
   - **Reversal to Wetting (`Kappa(i) == +1`, `:803-830`):**
     - Air entrapment saturation `Ths` (`:804-809`, Kool & Parker Eq. 8):
       - If $\theta_{sW} \ge 0.999\,\theta_{sD}$: $\theta_s = \theta_{sD}$.
       - Else: $R_R = \frac{1}{\theta_{sD} - \theta_{sW}} - \frac{1}{\theta_{sD} - \theta_r}$, $\;\theta_s = \theta_{sD} - \frac{\theta_{sD} - \theta_{\text{Old},i}}{1 + R_R (\theta_{sD} - \theta_{\text{Old},i})}$.
     - Air entrapment conductivity `Ks` (`:810-816`, Eq. 13; computed even if `iHyst=1`, used only for `iHyst=2`):
       - If $K_{sW} \ge 0.999\,K_{sD}$: $K_s = K_{sD}$.
       - Else: $R_R = \frac{1}{K_{sD} - K_{sW}} - \frac{1}{K_{sD}}$, $\;K_s = K_{sD} - \frac{K_{sD} - K_{O,i}}{1 + R_R (K_{sD} - K_{O,i})}$.
     - Retention scanning parameters (`:820-823`, Eqs. 7, 7a):
       - $S_{eW} = \text{FS}(iModel, h_{\text{Old},i}/A_{h,i}, \text{ParW}(1,M))$ (`:821`).
       - `AThS(i) = 1.`; if $S_{eW} < 0.999$: $A_{\theta S,i} = \frac{\theta_{\text{Old},i} - \theta_s}{(1 - S_{eW})(\theta_r - \theta_{sW})}$ (`:822`).
       - $\theta_{RR,i} = \theta_s - A_{\theta S,i}(\theta_{sW} - \theta_r)$ (`:823`).
     - Conductivity scanning parameters (`:824-830`, Eqs. 12, 12a):
       - Default (`iHyst=1`): `AKS(i) = 1.`, `ConR(i) = 0.` (`:824-825`).
       - If `iHyst == 2` (`:826-830`): $K_W = A_{K,i}\,\text{FK}(iModel, h_{\text{Old},i}/A_{h,i}, \text{ParW}(1,M))$; if $K_W < 0.999\,K_{sW}$: $A_{KS,i} = \frac{K_{O,i} - K_s}{K_W - K_{sW}}$; $K_{R,i} = K_s - A_{KS,i} K_{sW}$.
   - **Reversal to Drying (`Kappa(i) == -1`, `:831-839`):**
     - Retention (`:832-834`, Eq. 5): $A_{\theta S,i} = \frac{\theta_{\text{Old},i} - \theta_r}{\text{FS}(iModel, h_{\text{Old},i}/A_{h,i}, \text{ParD}(1,M))(\theta_{sD} - \theta_r)}$, $\;\theta_{RR,i} = \theta_r$.
     - Conductivity (`:835-839`, Eq. 10): `AKS(i) = 1.`, `ConR(i) = 0.`; if `iHyst == 2`: $A_{KS,i} = \frac{K_{O,i}}{\text{FK}(iModel, h_{\text{Old},i}/A_{h,i}, \text{ParD}(1,M)) A_{K,i}}$.

---

## 5. `iHyst = 3` Lenhard Equations, Entrapped Air, & Path Stack Rules

### 5.1 Normalization & entrapped air (`HYSTER.FOR:50-65, 256-276`)

- $S_m = \theta_r / \theta_{sD}$ (`:61`), $\;S_{ar,Wi} = \frac{\theta_{sD} - \theta_{sW}}{\theta_{sD} - \theta_r}$ (`:65`), $\;X_M = 1 - 1/n$, $XX_M = 1/X_M$ (`:53-55`), $X_{MW} = 1 - 1/n_W$ (`:57-59`).
- In `PATH` (`:256-262`): if $S_{ar,Wi} = 0$, $R_{AW} = 0, S_{RAW} = 0$; else $R_{AW} = 1/S_{ar,Wi} - 1$ (Land 1968 trapping parameter). Capillary head $h_{aw} = \max(0, -h_w)$ (`:68-69,262`).
- Local copy from `/glob/`: $J = \text{JJH}(N)$, $I_p = \text{IPSW}(N)$, $M_p = \text{MPSW}(N)$, $R_{SW} = \text{RSWAW}(N)$ (`:271-274`). If $R_{SW} = 0$, $\text{SARW}(N) = S_{ar,Wi}$ (`:275`); $S_{RAW} = \text{SARW}(N)$ (`:276`).

### 5.2 Path selection, reversal, and closure (`HAWPATH`, `HYSTER.FOR:292-436`)

Note: `Hyst` sets `PHSW(n) = -hOld(n)` (`:70`) prior to `Path`.
1. **Main drainage check (`:317-324`):** If $h_{aw} \ge \text{RHSW}(N,2)$, call `DRAIN(N, h_{aw})`, set `ILSW=0`, `JJJH=0`, `IPSW1=1`, `MPSW1=3`, return.
2. **Wetting entry condition (`:329-331`):**
   $$\Big[\big((h_{aw} < \text{PHSW}(N) \land J=0) \lor (h_{aw} \le \text{PHSW}(N) \land J=1)\big) \land M_p = 3\Big] \lor (M_p = 1) \lor (J = 1 \land h_{aw} = 0)$$
   - If $I_p = I_{\text{PATH}} (=7)$ and $h_{aw} > \text{RHSW}(N,7)$ (`:334-338`): exceeded max-saturation path reversal point -> set `MPSW1=0, IPSW1=6`, jump to `100` (drying).
   - If $h_{aw} = 0$ (`:341-347`): close directly to `IPSW1=2`, `JJJH=1` (and `MPSW1=3` if `IPSW1<7`), call `WET(N, 0)`, return (note `ILSW` is **not** set here; retains previous value — Wait: `UpdateHyst` checks `HAW == 0` separately at `:677`).
   - Reversal drying $\to$ wetting (`J=0 \land M_p=3`, `:350-358`): `IPSW1 = IPSW1 + 1`; if `IPSW1 >= 7`, `MPSW1=1, IPSW1=7`.
   - Path-closure scan `L = 0, 2, ..., IPSW2-1` (`:362-373`): first `L` with $\text{RHSW}(N, I_p - 1 - L) < h_{aw} < \text{RHSW}(N, I_p - L)$ sets `IPSW1 = IPSW1 - L`, `MPSW1=3` (if `<7`), `ILSW=L`, `JJJH=1`, calls `WET`, returns.
3. **Drying entry condition (`:380-382`):**
   $$\Big[\big((h_{aw} > \text{PHSW}(N) \land J=1) \lor (h_{aw} \ge \text{PHSW}(N) \land J=0)\big) \land M_p = 3\Big] \lor (M_p = 0)$$
   - If `IPSW1 == 1` (`:386-393`): calls `DRAIN`, sets `ILSW=0, JJJH=0, IPSW1=1, MPSW1=3`, returns.
   - If `IPSW1 == 7` and $h_{aw} < \text{RHSW}(N,7)$ (`:397-401`): exceeded max-path reversal -> `MPSW1=1, IPSW1=6`, jump to `110` (wetting).
   - Reversal wetting $\to$ drying (`J=1 \land M_p=3`, `:404-410`): `IPSW1 = IPSW1 + 1`; if `IPSW1 >= 7`, `MPSW1=0, IPSW1=7`.
   - Path-closure scan `L = 0, 2, ..., IPSW2-2` (`:414-425`): first `L` with $\text{RHSW}(N, I_p - L) < h_{aw} < \text{RHSW}(N, I_p - 1 - L)$ sets `IPSW1 = IPSW1 - L`, `MPSW1=3` (if `<7`), `ILSW=L`, `JJJH=0`, calls `DRY`, returns.
4. **Unmatched strict inequality fallthrough (`:374-376, 426-432`):** If `HAW` equals an inner reversal point `RHSW(N, k)` ($k \ge 3$) exactly, loops `120`/`140` fall through with an `ERROR:` stdout print and leave `/local/` stale.

### 5.3 K–S–P branch equations (`DRAIN`, `DRY`, `WET`, `HYSTER.FOR:444-645`)

For `IPATH = 7`:
- **`DRAIN` (`:458-528`):**
  - $A_{SW} = \min\big((1 + (\alpha_D h_{aw})^{n})^{-X_M},\; 1\big)$ (`:458`). If $A_{SW} < R_{SW}$, updates local $R_{SW} = A_{SW}$ and $S_{RAW} = (1 - A_{SW})/(1 + R_{AW}(1 - A_{SW}))$ (if $S_{ar,Wi} \ne 0$, else `0`) (`:459-466`).
  - $E_{\text{sat}} = 0$ (`:470`), $E_{SW} = A_{SW}$ (`:475`), $S_W = E_{SW}(1 - S_m) + S_m$ (`:476`), $S_{AT} = 0$ (`:477`).
  - $X_1 = A_{SW}^{XX_M}$, $D_{WW} = (1 - S_m)\alpha_D (n - 1) X_1 (1 - X_1)^{X_M}$ (`:508-509`).
  - $P_0 = 1 - (1 - E_{SW}^{XX_M})^{X_M}$, $k_{rw} = E_{SW}^{0.5} P_0^2$ (`:513-514`).
- **`DRY` (`:550-587`) and `WET` (`:608-645`):**
  - Interpolated apparent saturation between endpoints `(RHSW(N,IPSW1-1), RASW(N,IPSW1-1))` and `(RHSW(N,IPSW1), RASW(N,IPSW1))`:
    - `DRY` (`:550-555`): uses $\alpha_D, n, X_M$ on `RHSW(N,IPSW1)`, `RHSW(N,IPSW1-1)`, $h_{aw}$:
      $$A_{SW} = \min\left(R_{ASW, I_p-1} + \frac{S_{WD}(h_{aw}) - R_{\text{DISWD}}}{R_{\text{IDSWD}} - R_{\text{DISWD}}}\big(R_{ASW, I_p} - R_{ASW, I_p-1}\big),\; 1\right)$$
    - `WET` (`:608-613`): uses $\alpha_I, n_W, X_{MW}$:
      $$A_{SW} = \min\left(R_{ASW, I_p-1} + \frac{S_{WI}(h_{aw}) - R_{\text{IDSWI}}}{R_{\text{DISWI}} - R_{\text{IDSWI}}}\big(R_{ASW, I_p} - R_{ASW, I_p-1}\big),\; 1\right)$$
  - Entrapped air & saturations (`:556-559, 614-617`):
    $$E_{\text{sat}} = S_{RAW}\frac{A_{SW} - R_{SW}}{1 - R_{SW}}, \quad E_{SW} = A_{SW} - E_{\text{sat}}, \quad S_W = E_{SW}(1 - S_m) + S_m, \quad S_{AT} = E_{\text{sat}}(1 - S_m)$$
  - Relative permeability (`:563-567, 621-625`):
    $$C_{\text{sat},W} = \frac{S_{RAW}}{1 - R_{SW}}, \quad P_0 = 1 - (1 - A_{SW}^{XX_M})^{X_M}, \quad P_3 = C_{\text{sat},W}\Big[(1 - R_{SW}^{XX_M})^{X_M} - (1 - A_{SW}^{XX_M})^{X_M}\Big], \quad k_{rw} = E_{SW}^{0.5}(P_0 - P_3)^2$$
  - Derivative (`:571-574, 629-632`): $X_7 = \max(0, 1 - C_{\text{sat},W})$; `DRY` uses $X_1 = S_{WD}^{XX_M}$, $X_8 = \frac{R_{ASW,I_p} - R_{ASW,I_p-1}}{R_{\text{IDSWD}} - R_{\text{DISWD}}}$, $\alpha_D, n, X_M$; `WET` uses $X_1 = S_{WI}^{XX_{MW}}$, $X_8 = \frac{R_{ASW,I_p} - R_{ASW,I_p-1}}{R_{\text{DISWI}} - R_{\text{IDSWI}}}$, $\alpha_I, n_W, X_{MW}$.
  - Both `DRAIN`, `DRY`, `WET` `STOP` if `PERMW < 0` or `PERMW > 1` (`:519-523, 578-582, 636-640`).
- **Output conversion in `Hyst` (`:77-82`):** `Theta(n) = SW*ParD(2,m)`, `Con(n) = ParD(5,m)*sngl(PermW)`, `Cap(n) = sngl(DWW)*ParD(2,m)`, `Kappa(n) = -1` if `JJH(n)==0` else `+1`.

### 5.4 Post-convergence state commit (`UPDATEHYST`, `HYSTER.FOR:652-755`)

Called only for `iKod == 1` (`HYDRUS.FOR:231`) and `iKod == 3` (`WATFLOW.FOR:165`):
1. If $A_{SW} < \text{RSWAW}(N)$ (`:669-673`): $\text{RSWAW}(N) = A_{SW}$ and if $S_{ar,Wi} \ne 0$, $\text{SARW}(N) = \frac{1 - E_{SW}}{1 + R_{AW}(1 - E_{SW})}$ (uses $E_{SW}$ rather than $A_{SW}$, though $E_{SW}=A_{SW}$ on `DRAIN`).
2. If $h_{aw} = 0$ and `IPSW1 != 1` (`:677-689`): sets `IPSW1=2, JJJH=1`, resets higher `RASW` (`5,7 -> 0`; `4,6 -> 1`), records `(RHSW(N,3), RASW(N,3)) = (0, ASW)`.
3. If `ILSW > 0` (`:692-714`): resets higher `RASW` columns past `IPSW1+1` (`1/0` alternating per `JJJH`), records `(RHSW(N,IPSW1+1), RASW(N,IPSW1+1)) = (haw, ASW)`.
4. If $h_{aw} \ge \text{RHSW}(N,2) \land \text{RASW}(N,3) > 0$ (`:717-730`): closes onto main drainage (`IPSW1=1, JJJH=0`), resets `RASW` cols `3..7`, records `(RHSW(N,2), RASW(N,2)) = (haw, ASW)`.
5. Commits `JJH(N)=JJJH`, `IPSW(N)=IPSW1`, `MPSW(N)=MPSW1` (`:733-735`). If `IPSW1 < 7` and monotonic extension occurs (`JJJH==1 .and. ASW > RASW(N,IPSW1+1)` or `JJJH==0 .and. ASW < RASW(N,IPSW1+1)`), updates `(RHSW(N,IPSW1+1), RASW(N,IPSW1+1)) = (haw, ASW)` (`:739-748`).

---

## 6. Precision (`f32` vs `f64`) & Operation Order

| Boundary | `iHyst = 1, 2` | `iHyst = 3` |
|---|---|---|
| Hydraulic state arrays (`hNew, hOld, hTemp, ThNew, ThOld, Con, Cap, ParD, ParW`) | Single-precision `real` (`f32`) (`WATFLOW.FOR:22-33`, `INPUT.FOR:541-544`) | Interface args `real` (`f32`, `HYSTER.FOR:12-13`), narrowed via `sngl(PermW)` / `sngl(DWW)` (`:79-80`) and implicit `SW*ParD(2,m)` (`:77`) |
| Retention/conductivity math & state | `FK, FC, FQ, FH, FS` evaluate internally in `double precision` (`MATERIAL.FOR:18,203,281,352,423`) and return `sngl(...)` (`f32`). `SetMat` and `Hyster` combine outputs in `f32`. | All `/properties/`, `/glob/`, `/local/`, and `HysterIni/PATH/HAWPATH/DRAIN/DRY/WET/UPDATEHYST` run in `implicit real*8` (`f64`, `HYSTER.FOR:9,...`). `/glob/` persists across steps in `f64`! |
| Head evaluation point in Picard loop | `SetMat` uses `hiM = 0.1*hi1 + 0.9*hi2` (`WATFLOW.FOR:476`, blending `hTemp` and `hNew`; `iModel=nTabMod` uses `hi2` for `Cap/Theta` `:524-547`). `Hyster` uses `hOld(i)` (`WATFLOW.FOR:821,827,832,837`). | `Hyst` uses `hNew(n)` directly (`HYSTER.FOR:68`) — **no `0.1*hTemp + 0.9*hNew` blend** — and `PHSW(n) = -hOld(n)` (`:70`). |
| Table lookup (`lTable`) | Uses `GenMat` `f32` tables if `lTable=.true.` (`WATFLOW.FOR:480-487,513-522`), including `NTab+1` read (SD-004); `Hyster` always calls `FS/FK` analytically. | Ignores `lTable`; always evaluates analytical van Genuchten (`iModel=0`) in `f64`. |
| Matrix assembly (`Reset`/`Gauss`) | `P, R, S, PB, RB, SB, PT, RT, ST` in `f64` (`WATFLOW.FOR:21`), `hNew` narrowed via `sngl(...)` (`WATFLOW.FOR:339-353`). | Same `Reset`/`Gauss` in `f64` with `sngl` back to `hNew`. |

---

## 7. Suspected Source Defects (Flagged for `docs/FORTRAN_SOURCE_DEFECTS.md`)

Per task rules, **do not fix** in compatibility/parity code without explicit non-compat separation; do not edit `docs/FORTRAN_SOURCE_DEFECTS.md` in this task.

1. **SD-cand-1 (`INPUT.FOR:752-754`): `HysterIn` passes `TolTh = -1.` to `Hyster`.**
   - *Checked all `Hyster` call sites (`WATFLOW.FOR:71`, `INPUT.FOR:752`).* At `INPUT.FOR:749-754`, `ThNew(i)=ThOld(i)` and `TolTh=-1.`. In `Hyster` (`WATFLOW.FOR:793`), `(ThNew(i)-ThOld(i))*Kappa(i) >= -(-1.)` evaluates `0 >= 1.` (false), unconditionally executing `Kappa(i) = -Kappa(i)` (`:794`) — inverting the `Kappa` read from `Hysteresis.in` — and for `iHyst=2` reading `ConO(i)` (`:814,828,837`) before `SetMat` initializes `ConO` at `HYDRUS.FOR:224`.
2. **SD-cand-2 (`WATFLOW.FOR:136-141, 558`): Partial rollback of `iHyst=1,2` scanning state on step retry.**
   - On convergence failure (`dt > dtMin`), `WatFlow` restores `Kappa(i)=KappaO(i)` (`:137`), leaving `AThS`, `ThRR`, `AKS`, `ConR` mutated if `Hyster` reversed node `i` at `Iter=2` (`:70-73,794-839`). On the retry (`goto 11`), `Iter=0` `SetMat` evaluates the restored `KappaO` branch using those un-restored arrays and overwrites `ConO(i)=Con(i)` (`:558`). *(Note: Rust's `WaterState` transaction rollback in `35.6.1` will need an ADR/contract decision on whether to reproduce or make atomic; see `M7_HYSTERESIS_CONTRACT.md`.)*
3. **SD-cand-3 (`WATFLOW.FOR:822, 828, 832`): Nodal scaling `ATh(i)` / `AK(i)` inconsistency in `Hyster`.**
   - `SetMat` (`:552,556`) multiplies `(Thei - thr)` by `ATh(i)*AThS(i)`, while `Hyster` (`:822,832`) computes `AThS(i)` from `(ThOld(i) - ...)` without dividing out `ATh(i)` (squaring `ATh(i)` after reversal when `ATh(i) != 1`). Similarly, `:828` computes `AKS(i)=(ConO(i)-Ks)/(KW-KsW)` where `ConO` and `KW` include `AK(i)` (`:550,827`) while `Ks` (`:814`) does not (unless `AK(i)=1`).
4. **SD-cand-4 (`HYSTER.FOR:42-46`): `Hyst` hardcodes `iHyst=1` and leaves `HysterIni`'s `iHyst=3` branch unreachable.**
   - `HYSTER.FOR:42` sets `iHyst=1`; `IKappa=-1 -> 1`, `IKappa=+1 -> 2` (`:44-45`), making `HysterIni:212-227` dead code. (Also in dead `IPATH.EQ.1` branch `:183`, `RSWAW(I)` indexes `I = N+1` past `NumNP`.)
5. **SD-cand-5 (`HYSTER.FOR:70`): `Hyst` overwrites `PHSW(n) = -hOld(n)` on every call.**
   - Every `PHSW` assignment in `HysterIni` (`:196,207,222`) and `UpdateHyst` (`:688,701,713,729,742,747,750`) is overwritten by `PHSW(n)=-hOld(n)` at `:70` before `Path` reads `PHSW`. If `hOld(n) > 0`, `PHSW(n) < 0` while `HAW >= 0`.
6. **SD-cand-6 (`HYSTER.FOR:364-365, 416-417`): `HAWPATH` strict inequalities fail on exact inner reversal head `RHSW(N, k)` ($k \ge 3$).**
   - Both loops `120` (`:364-365`) and `140` (`:416-417`) use strict `<` and `>`, printing an `ERROR` and skipping `WET`/`DRY` if `HAW` lands exactly on an inner reversal point.
7. **Other notable behaviors (not standalone SDs without further check, document in contract):**
   - `HYSTER.FOR:671` vs `:462` (`SARW` formula uses `ESW` vs `ASW`, identical on `DRAIN` since `ESAT=0`).
   - `HYSTER.FOR:556,564,614,622`: division by `(1 - RSW)` in `DRY`/`WET` (undefined if `RSW == 1.0`).
   - `WATFLOW.FOR:164-166`: post-convergence `Hyst(..., 3)` overwrites `TauW` non-equilibrium `ThNew` with equilibrium `SW*ParD(2,m)`.
   - `HYSTER.FOR:17-18`: static `1001` array bound without `NumNP` check.

---

## 8. Test-Case & Fixture Requirements (`35.2.2` / `35.3.2` / `35.7.1`)

Pinned Fortran cases (`tools/run_hysteresis_reference.py`) and Rust parity/unit tests should cover at minimum:

1. **Main-branch initialization (`IKappa = -1` and `IKappa = +1`):**
   - Single-step or monotonic drainage from saturation (`IKappa=-1`) and monotonic imbibition from dry (`IKappa=+1`) for each of `iHyst = 1, 2, 3` (`iModel=0`, `lTable=false` and `lTable=true` for `iHyst=1,2`). Verify `Theta, Con, Cap, Kappa` match `ParD` (`IKappa=-1`) vs `ParW` (`IKappa=+1`, including `KsW` difference between `iHyst=1` and `iHyst=2`, and entrapped-air `SARWI` difference in `iHyst=3`).
2. **Multi-reversal infiltration–redistribution–evaporation cycle (`iHyst = 1, 2, 3`):**
   - Surface flux alternating infiltration (`rTop < 0`, wetting) $\to$ evaporation/drainage (`rTop > 0`, drying) $\to$ second wetting $\to$ second drainage so nodes exercise:
     - `iHyst = 1, 2`: `-1 -> +1 -> -1 -> +1` reversals across `TolTh` deadband, `AThS`, `ThRR`, `AKS`, `ConR`, and `Ths`/`Ks` air-entrapment scaling (`ThsW < 0.999*ThsD`, `KsW < 0.999*KsD`).
     - `iHyst = 3`: `IPSW` progression `1 -> 2 -> 3 -> 4 -> 5`, inner-loop closure (`ILSW > 0`), closure onto `HAW = 0` (`:677`), and closure back onto main drainage (`:717`), with `SARWI > 0` (`QsW < QsD`) and `SARWI == 0` (`QsW == QsD`).
3. **Picard lag & step-retry / rollback tests (`35.6.1`, `35.7.1`):**
   - Force `WatFlow` non-convergence (`MaxIt` hit, `dt` cut by `dt/3`) on a step where `Iter = 2` triggers a reversal (`iHyst=1,2`) or where `iKod=2` evaluates a reversed branch (`iHyst=3`):
     - Verify `iHyst = 3` `/glob/` state (`RHSW, RASW, RSWAW, SARW, JJH, IPSW, MPSW`) is bit-identical before and after failed step attempts.
     - Verify `WatFlow` `Iter >= 3` exit gate (`WATFLOW.FOR:128`) and `iHyst=1,2` rollback contract per ADR 0025.
4. **Typed rejections (`35.2.2` / `35.6.1`):**
   - Reject `iHyst` outside `0..=3`, `IKappa` outside `{-1, +1}`, `iHyst > 0` combined with `lChem`, `lTemp`, `lVapor`, `lMeteo`, `iDualPor > 0`, `iModel = 8` (dual-permeability, `INPUT.FOR:560`), or `iHyst = 3` with `NumNP > 1001` / non-VG `iModel != 0`.
5. **Source-defect pinning / probe cases (per `docs/FORTRAN_SOURCE_DEFECTS.md` rules, if registered in `35.2.2`):**
   - `HysterIn` (`TolTh = -1.`) inversion, `WATFLOW.FOR:137` partial rollback, `HYSTER.FOR:70` `PHSW` overwrite, `HAWPATH` exact-reversal-head fallthrough.

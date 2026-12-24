# Inductor

An inductor is a two-terminal passive linear component that stores energy in a
magnetic field and opposes changes in current through it. Following Cirtam's
configurable component modeling principle, an inductor works with only its
required inductance (behaving as an ideal inductor) and supports optional
physical parameters without redrawing the circuit or adding hidden schematic
nodes.

Implemented in Cirtam 0.0.22 across `cirtam-core`, the desktop editor and
simulation UI, `.crtm` v3 persistence, and DC-only `cirtam-inspect` (CLI and
MCP). Bundled examples include [RL charging](../examples/rl-charge.crtm) and
[Series RLC](../examples/rlc-series.crtm).

## Terminal orientation and passive sign convention

The inductor has two terminals in standard two-terminal grid layout (terminal 1
at two grid steps left of center and terminal 2 at two grid steps right at
rotation `0`, rotated clockwise in quarter turns).

- **Terminal voltage:** $v = V(\text{terminal } 1) - V(\text{terminal } 2)$ in
  volts (V).
- **Branch current:** $i$ is positive when flowing from terminal 1 to terminal 2
  in amperes (A).
- **Signed terminal power:** $P_{\text{terminal}} = v \cdot i$ in watts (W).
  Positive terminal power means the inductor is absorbing power from the circuit
  (building magnetic energy and/or dissipating heat in its winding). Negative
  terminal power means the inductor is delivering stored magnetic energy back to
  the circuit faster than its winding dissipates heat.

Reversing the inductor's terminal orientation negates both $v$ and $i$ while
leaving $P_{\text{terminal}}$, winding dissipation, and stored magnetic energy
unchanged.

## Parameters and configurable modeling

| Parameter | Canonical field | Default | Unit | Required | Valid range |
| --- | --- | --- | --- | --- | --- |
| Inductance ($L$) | `henries` | `10 mH` (`0.01`) | henry (H) | Yes | Finite, $L > 0$ |
| Winding resistance ($R_w$) | `winding_ohms` | Blank (`None`) | ohm (Ω) | No | Finite, $R_w \ge 0$ |
| Rated current ($I_{\text{rated}}$) | `rated_amperes` | Blank (`None`) | ampere (A) | No | Finite, $I_{\text{rated}} > 0$ |

### SI units and validation

All values are validated after unit conversion and stored in canonical SI units
(`H`, `Ω`, `A`). Entry accepts Cirtam's case-sensitive SI prefixes (`p`, `n`,
`u`/`µ`/`μ`, `m`, `k`, `M`, `G`) and optional trailing unit suffixes (`H` for
inductance, `Ω` for winding resistance, `A` for rated current).

- Reject non-numeric text, `NaN`, infinities, overflow during SI conversion,
  and nonzero inputs that silently underflow to `0.0` during SI conversion.
- Inductance must be strictly positive (`> 0`) and finite.
- Winding resistance, when supplied, must be nonnegative (`>= 0`) and finite.
- Rated current, when supplied, must be strictly positive (`> 0`) and finite.
- File validation enforces the same rules at save and solve boundaries;
  structurally valid `.crtm` v3 files containing representable invalid
  electrical values may open for repair in the editor and cannot be saved or
  solved until corrected.

### Blank vs. explicit optional properties

- **Blank winding resistance (`None`):** models an ideal lossless winding
  ($R_w = 0\,\Omega$). The `"winding_ohms"` field is omitted in `.crtm` v3 JSON,
  and winding dissipation is not applicable.
- **Explicit zero winding resistance (`Some(0.0)`):** preserved across editing,
  saving, and reopening as `"winding_ohms": 0.0`. Electrically it behaves as a
  zero-ohm winding ($R_w = 0\,\Omega$, zero-voltage DC branch), with winding
  dissipation reported as `0 W`.
- **Positive winding resistance (`Some(r)` with $r > 0$):** modeled as an
  internal series resistance inside the inductor's constitutive equation—never
  by creating hidden schematic components or modifying document connectivity.
- **Blank rated current (`None`):** disables rated-current diagnostics and omits
  `"rated_amperes"` in `.crtm` v3 JSON.
- **Configured rated current (`Some(i_rated)`):** adds operating-limit
  diagnostics only. It never alters electrical equations, never silently clamps
  current, and never automatically destroys the component.

## Governing equations, energy, and power

An inductor obeys the linear differential equation:

$$v = L \frac{di}{dt} + R_w i$$

Derived physical quantities kept distinct throughout `cirtam-core`, the desktop
UI, and `cirtam-inspect`:

- **Stored magnetic energy:**
  $$E = \frac{1}{2} L i^2 \quad [\text{J}]$$
- **Signed terminal power:**
  $$P_{\text{terminal}} = v \cdot i = L i \frac{di}{dt} + i^2 R_w \quad [\text{W}]$$
- **Winding dissipation (when $R_w$ is configured):**
  $$P_{\text{winding}} = i^2 R_w \quad [\text{W}]$$

Note the physical distinction:

- At DC steady state ($di/dt = 0$), $P_{\text{terminal}} = P_{\text{winding}} = i^2 R_w$
  (zero for an ideal inductor), while stored magnetic energy $E = \frac{1}{2} L i^2$
  can still be nonzero whenever $i \neq 0$.
- During transient charging, $P_{\text{terminal}} > P_{\text{winding}}$ because
  extra electrical power is being stored in the magnetic field.
- During transient discharging, $P_{\text{terminal}}$ can become negative
  (delivering energy to the external circuit) while $P_{\text{winding}} = i^2 R_w \ge 0$
  remains nonnegative copper heating.

## Ideal and non-ideal DC equivalent circuit

At DC steady state, $\frac{di}{dt} = 0$, so:

$$v = R_w i \iff V(\text{terminal } 1) - V(\text{terminal } 2) - R_w i = 0$$

- **Ideal winding ($R_w = 0$, blank or explicit `0 Ω`):** behaves as an exact
  zero-voltage MNA branch ($V(\text{terminal } 1) - V(\text{terminal } 2) = 0$)
  with an explicit branch current unknown $i$. Cirtam does not approximate an
  ideal inductor with a small artificial resistor and does not merge nodes in a
  way that discards branch current or explicit connectivity.
- **Non-ideal winding ($R_w > 0$):** uses the same MNA branch-current row
  $V(\text{terminal } 1) - V(\text{terminal } 2) - R_w i = 0$. Electrically it
  is identical to an ideal inductor in series with an external resistor of value
  $R_w$.

### DC diagnostics

- **Shorted ideal inductor (`a == b` with $R_w = 0$):** blocking serious error
  because its DC branch current is undetermined.
- **Ideal DC loops:** an ideal inductor ($R_w = 0$) participates in the
  ideal-branch loop check alongside `Voltage`, `StepVoltage` (in pre-switch DC),
  and `Ammeter`. Closing a loop of ideal branches—such as parallel ideal
  inductors (undetermined current division), an ideal inductor loop, or an ideal
  inductor directly across a DC voltage source (voltage conflict if nonzero,
  undetermined current if zero)—is a blocking serious error.
- **Non-ideal inductors ($R_w > 0$) in DC:** provide a DC path to ground and do
  not form ideal voltage loops; putting a non-ideal inductor across a voltage
  source or in parallel with another non-ideal inductor solves uniquely with
  $i = v / R_w$. A bypassed non-ideal inductor (`a == b`) emits a warning and
  solves to $i = 0\,\text{A}$.
- **Valid DC circuits with zero-voltage branches:** an ideal inductor in series
  with a resistor, or driven by a DC current source to ground, is valid in DC
  and solves cleanly.

## Backward Euler transient equations

Using fixed-step Backward Euler over actual step duration $h > 0$ (including
shortened final steps in Timed runs):

$$\frac{di}{dt}\Big|_{n+1} \approx \frac{i[n+1] - i[n]}{h}$$

Substituting into $v = L \frac{di}{dt} + R_w i$ yields:

$$v[n+1] = \left(\frac{L}{h} + R_w\right) i[n+1] - \frac{L}{h} i[n]$$

In Modified Nodal Analysis (MNA), each inductor keeps its branch-current unknown
$i[n+1]$ (positive from terminal 1 `a` to terminal 2 `b`):

- KCL at node `a`: $+i[n+1]$
- KCL at node `b`: $-i[n+1]$
- Branch equation row:
  $$V_a[n+1] - V_b[n+1] - \left(\frac{L}{h} + R_w\right) i[n+1] = -\frac{L}{h} i[n]$$

Let $R_{\text{ind}} = L / h$, $R_{\text{eq}} = R_{\text{ind}} + R_w$, and
$v_{\text{hist}} = -R_{\text{ind}} \, i[n]$.

- Previous inductor currents $i[n]$ are stored in run-local `TransientState`
  (never in `.crtm` files), keyed by zero-based component index.
- Before stamping, the solver verifies that $R_{\text{ind}} > 0$ and that
  $R_{\text{ind}}$, $R_{\text{eq}}$, and $v_{\text{hist}}$ are finite. Any
  overflow or underflow to zero fails the step with a serious diagnostic on that
  inductor.
- New inductor currents, capacitor voltages, and simulated time are committed
  atomically only after the complete solve succeeds with finite readings. A
  failed step leaves prior state completely intact.
- During a transient step, every inductor has $R_{\text{eq}} > 0$, so parallel
  ideal inductors or an ideal inductor directly across a voltage source are
  mathematically solvable in transient analysis when starting from compatible
  initial conditions.

## Transient initialization

Inductors extend both explicit transient initialization modes:

- **Start at zero (default):** every capacitor starts at `0 V` and every
  inductor starts at `0 A`.
- **Start from DC operating point:** solves the pre-switch circuit at $t = 0^-$
  with ideal capacitors open-circuited (`0 A`), ideal inductors as zero-voltage
  branches, non-ideal inductors with their `winding_ohms`, and `StepVoltage`
  sources evaluated at `initial_volts`. Each capacitor receives its signed
  $V(\text{terminal } 1) - V(\text{terminal } 2)$ voltage and each inductor
  receives its signed branch current $i(0^-)$.

If pre-switch DC initialization fails (for example, due to a floating node,
parallel ideal inductors, shorted ideal inductor, or singular matrix), startup
is rejected with actionable diagnostics before the run starts—never silently
falling back to zero initialization. Consistent with the v0.0.21 diagnostic
lifecycle, non-fatal $t = 0^-$ operating-limit diagnostics (such as pre-switch
overpower or overcurrent) do not block startup and do not carry forward once
time-stepping begins; persistent peak/overload summaries across $t = 0^-$ and
$t > 0$ are deferred to Milestone 7.

## Physically problematic configurations and impulse warnings

Cirtam distinguishes three situations:

1. **Mathematically unsolvable topology (blocking `Serious` error):** missing
   ground, floating nodes/wires, pure current-source cutsets / conflicting
   series current sources with no alternate ground path, shorted ideal voltage
   sources/ammeters, ideal DC loops (including ideal inductors in DC), or
   singular equations.
2. **Valid topology with compatible initial conditions (no diagnostic):** for
   example, a current source feeding an inductor in DC or `Start from DC
   operating point` ($i_L(0^-) = I$), a current source feeding an inductor in
   parallel with a resistor or capacitor, parallel ideal inductors under
   `Start at zero`, or a ramped voltage source ($T > 0$) across a capacitor
   matching $v_C(0)$.
3. **Solvable topology with incompatible $t = 0$ initial conditions (run-retained
   `Warning`):**
   - **Current-source/inductor (`I-L`) cutset mismatch at $t = 0$:** a cutset
     crossed exclusively by `Current` sources and `Inductor`s whose initial
     inductor currents cannot satisfy KCL with the current sources at $t = 0^+$
     (for example, a nonzero DC current source in series with an inductor to
     ground under `Start at zero`). Because series winding resistance does not
     bypass the cutset, Backward Euler forces the inductor current to jump on
     step 1, producing a timestep-dependent voltage spike proportional to
     $L \cdot \Delta I / h$.
   - **Voltage-source/capacitor (`V-C`) loop mismatch at $t = 0$:** a loop
     formed exclusively by ideal voltage sources (`Voltage`, `StepVoltage` at
     $t = 0^+$), `Ammeter`s, and `Capacitor`s whose initial capacitor voltages
     disagree with KVL at $t = 0^+$ (for example, a `0 s` step voltage source or
     DC voltage source directly across a capacitor under `Start at zero`).
     Backward Euler forces the capacitor voltage to jump on step 1, producing a
     timestep-dependent current spike proportional to $C \cdot \Delta V / h$.

Because an impulse warning is a property of the run's $t = 0$ transition, it is
retained for the duration of that transient run so multi-step Timed runs do not
overwrite it on step 2. Each warning explains that the step-1 peak depends on
the integration timestep and is not a reliable physical peak measurement.

## Operating-limit diagnostics (rated current)

When `rated_amperes` is supplied, both DC solving and every transient step
evaluate:

$$|i| > I_{\text{rated}}$$

- Both positive and negative currents are checked via $|i|$.
- Exact equality ($|i| = I_{\text{rated}}$) is permitted and emits no
  diagnostic.
- Exceeding the rating emits a non-blocking `Serious` diagnostic located at the
  inductor, preserves valid electrical readings without clamping current, and
  does not destroy the component or abort a transient run.
- In transient runs, the diagnostic clears on subsequent steps once $|i|$ drops
  back within `rated_amperes`.
- If derived terminal power, stored magnetic energy, or winding dissipation
  overflows `f64` while $v$ and $i$ remain finite, finite $v$ and $i$ are
  preserved, a component-located `Serious` diagnostic is emitted, and
  non-finite derived values are never serialized to JSON.

## Analysis selection and `cirtam-inspect`

- **Auto analysis:** selects **Transient** whenever a circuit contains a
  `Capacitor`, `Inductor`, or `StepVoltage`, and **DC Operating Point**
  otherwise. Manual `DC Operating Point` and `Transient` overrides remain
  available in both Timed and Live modes. Live source editing remains restricted
  to Live DC runs.
- **DC-only `cirtam-inspect` (CLI & MCP):** solves ideal and non-ideal DC
  inductors, reports rated-current diagnostics and undetermined-current errors,
  preserves existing JSON fields (`component_index`, `voltage_volts`,
  `current_amps`, `power_watts`), and adds two additive inductor-only fields:
  - `stored_energy_joules`: $\frac{1}{2} L i^2$ (`null` on numeric overflow).
  - `winding_power_watts`: $i^2 R_w$ when `winding_ohms` is configured (omitted
    for ideal inductors; `null` on numeric overflow).

## Numerical limitations and out-of-scope effects

- **Backward Euler numerical damping:** first-order Backward Euler damps
  oscillatory responses artificially. While mixed RLC circuits (such as
  [examples/rlc-series.crtm](../examples/rlc-series.crtm)) solve and converge
  toward the analytical peak as the timestep decreases, do not rely on v0.0.22
  for accurate underdamped, critically damped, or overdamped RLC damping
  characterization; Trapezoidal and Gear 2 integration are planned successors.
- **Extreme effective resistance on pure current-source-only nodes:** voltage-driven
  RL circuits solve cleanly across wide effective resistances
  ($R_{\text{eq}} = L/h + R_w$ up to $10^{16}\,\Omega$), whereas an ideal current
  source feeding an inductor with no parallel resistor or capacitor hits the
  linear solver's `1e-13` pivot threshold when $R_{\text{eq}} > 10^{13}\,\Omega$
  and cleanly rejects the step without corrupting prior transient state.
- **Timestep-dependent impulses:** step-1 peaks from incompatible `I-L` cutsets
  or `V-C` loops scale as $1/h$ and represent discrete impulse approximations,
  not physical peaks.
- **Not modeled in v0.0.22:** SPST switches, mutual inductance, transformers,
  magnetic saturation, core losses, parasitic winding capacitance,
  temperature-dependent resistance, user-defined initial inductor currents,
  thermal modeling, component destruction, AC analysis, and reusable model
  libraries.

## Reference circuits and expected results

### Reference circuit A — Ideal RL charging

Circuit: `10 V` DC source $\to$ `100 Ω` resistor $\to$ `10 mH` ideal inductor
(blank winding resistance, blank rated current) $\to$ Ground.

- **Expected DC steady state:**
  - $i = 100\,\text{mA}$
  - $v_L = 0\,\text{V}$
  - $P_{\text{terminal}, L} = 0\,\text{W}$
  - $P_R = 1\,\text{W}$
  - $E_L = \frac{1}{2}(0.01)(0.1)^2 = 50\,\mu\text{J}$
- **Expected zero-start transient ($\tau = L / R = 100\,\mu\text{s}$):**
  - Continuous analytical solution: $i(t) = 0.1\left(1 - e^{-t/\tau}\right)$

  | Time | Analytical current |
  | --- | ---: |
  | `0 µs` | `0 mA` |
  | `100 µs` | `63.212 mA` |
  | `200 µs` | `86.466 mA` |
  | `500 µs` | `99.326 mA` |

  - Discrete Backward Euler recurrence for fixed step $h$ with
    $q = \frac{L/h}{L/h + R} = \frac{\tau}{\tau + h}$:
    $$i[k] = 0.1\left(1 - q^k\right)$$
  - At $h = 10\,\mu\text{s}$ ($q = 10/11$), step 1 gives:
    $$i[1] = \frac{0.1}{11} \approx 9.090909\,\text{mA}, \qquad v_L[1] = \frac{100}{11} \approx 9.090909\,\text{V}$$

### Reference circuit B — Non-ideal RL

Circuit: `10 V` DC source $\to$ `100 Ω` external resistor $\to$ `10 mH` inductor
with `winding_ohms = 25 Ω` $\to$ Ground.

- **Expected DC steady state:**
  - Total series resistance: $R_{\text{total}} = 100 + 25 = 125\,\Omega$
  - Current: $i = 10 / 125 = 80\,\text{mA}$
  - Inductor terminal voltage: $v_L = 25 \times 0.08 = 2\,\text{V}$
  - External resistor power: $P_{R,\text{ext}} = 8 \times 0.08 = 640\,\text{mW}$
  - Inductor terminal power and winding dissipation:
    $P_{\text{terminal}, L} = P_{\text{winding}} = 2 \times 0.08 = 160\,\text{mW}$
  - Source power: $P_{\text{src}} = -800\,\text{mW}$ (power conserved:
    $-800 + 640 + 160 = 0\,\text{mW}$)
  - Stored magnetic energy: $E_L = \frac{1}{2}(0.01)(0.08)^2 = 32\,\mu\text{J}$
  - Equivalent to an ideal `10 mH` inductor in series with an external `25 Ω`
    resistor.
- **Expected transient time constant:**
  - $\tau = L / (R_{\text{ext}} + R_w) = 0.01 / 125 = 80\,\mu\text{s}$.

### Reference circuit C — Inductor discharge

Circuit: `StepVoltage (10 V → 0 V, T = 0 s)` $\to$ `100 Ω` resistor $\to$
`10 mH` ideal inductor $\to$ Ground, with **Start from DC operating point**.

- **Pre-switch initialization ($t = 0^-$):** $i_L(0^-) = 100\,\text{mA}$.
- **Transient discharge ($t > 0$):**
  - Current decays toward `0 A` following the Backward Euler recurrence
    $i[k] = 0.1 \cdot q^k$ where $q = \tau / (\tau + h)$.
  - Inductor terminal voltage reverses polarity ($v_L = -R i < 0$), so signed
    terminal power $v_L i < 0$ (delivering stored energy) while the resistor
    dissipates $+R i^2 > 0$.
  - Stored magnetic energy $E_L = \frac{1}{2} L i^2$ decreases toward `0 J`.
  - At $h = 10\,\mu\text{s}$ ($q = 10/11$), step 1 gives:
    $$i[1] = \frac{1}{11} \approx 90.909091\,\text{mA}, \qquad v_L[1] = -\frac{100}{11} \approx -9.090909\,\text{V}$$

### Reference circuit D — Rated current

Circuit: Reference circuit A (`10 V`, `100 Ω`, `10 mH` ideal inductor) with
`rated_amperes = 50 mA` (`0.05 A`).

- **Expected DC steady state:**
  - Solved current remains `100 mA` (no artificial current limiting).
  - All electrical readings remain available (`v_L = 0 V`, `E_L = 50 µJ`).
  - A non-blocking `Serious` overcurrent diagnostic is emitted at the inductor.

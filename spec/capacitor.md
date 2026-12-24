# Ideal capacitor

The desktop editor places non-polarized capacitors with two terminals. New
capacitors default to 10 µF. Cirtam 0.0.5 saves and reopens capacitors with
their capacitance, position, rotation, terminals, and wiring. Current files use v3; the
[save format](save-formats.md) documents the representation. Cirtam 0.0.13
uses repeated fixed Backward Euler steps for desktop Timed runs that contain a
capacitor. Cirtam 0.0.15 plots retained Timed transient samples, and Cirtam 0.0.16
adds the saved RC example circuit (`examples/rc-charge.crtm`), smart default
trace selection with Ground current handling, transient current verification,
and hover sample readout. Cirtam 0.0.18 also supports capacitors in desktop Live
transient runs, Cirtam 0.0.20 adds open-circuit capacitor DC solving, Cirtam
0.0.21 adds explicit transient initialization (**Start at zero** by default, or
**Start from DC operating point**), and Cirtam 0.0.22 adds run-retained `t = 0`
voltage-source/capacitor (`V-C`) loop impulse warnings alongside inductors and
mixed RLC transient support ([examples/rlc-series.crtm](../examples/rlc-series.crtm)).

## Capacitance entry

Accept positive, finite capacitance in farads (F). Use the same case-sensitive
SI prefixes as resistor entry (`p`, `n`, `u`/`µ`/`μ`, `m`, `k`, `M`, and
`G`). Validate the converted value and store it in farads. For example,
`10 µF` is stored as `0.00001 F`. The final `F` is optional when typing
in Details. Invalid input leaves the previous value in place.

## Voltage and current

Define capacitor voltage as `V = V(terminal 1) − V(terminal 2)`. Positive
current flows from terminal 1 to terminal 2. The ideal capacitor follows
`i = C × dV/dt`, where `C` is its capacitance.

## DC operating point

Treat the ideal capacitor as an open circuit with 0 A through it. When both
terminal voltages are known, report their difference using the convention above.
If opening the capacitor branch leaves a node voltage undetermined,
report a floating-node diagnostic for the affected node.

Desktop **DC Operating Point**, `solver::solve` and `cirtam-inspect` share
this rule. Capacitance must still be positive and finite. A solved capacitor
reports 0 W. For example, two series capacitors with no other connection
at their midpoint leave that voltage undetermined in DC.

**Auto** selects Transient when a capacitor, inductor, or step voltage source is
present. To inspect the DC solution of the reference circuit, replace the step
source with a constant 10 V source and select DC Operating Point.

## First transient case

Connect a voltage source, resistor, and capacitor in series. Connect the source
positive terminal to capacitor terminal 1 through the resistor, and return
capacitor terminal 2 to the grounded source negative terminal. The
[step-voltage source](step-voltage-source.md) holds at 0 V before stepping to
10 V at time zero with a zero transition time. Start the capacitor with 0 V
across its terminals and advance using fixed-step Backward Euler.

Trapezoidal and Gear 2 integration are planned successors before RLC damping
validation, because Backward Euler introduces artificial numerical damping on
oscillatory circuits (see the [Milestone 4 roadmap](../docs/roadmap.md#4-inductors-rl-spst-switching-trapezoidalgear-2-and-rlc-damping)).
Validate each separately against reference circuits before switching from
Backward Euler. Note that supporting Trapezoidal and Gear 2 requires extending
run-local transient state beyond a single prior voltage (prior
current/derivative or multi-step history and previous step durations).

Since Cirtam 0.0.21, transient runs support two explicit initialization modes:

- **Start at zero (default):** every capacitor begins at `t = 0` with `0 V`
  across its terminals.
- **Start from DC operating point:** before starting the run, the core solves
  the pre-switch DC operating point at `t = 0⁻` with ideal capacitors treated as
  open circuits (`0 A`) and `StepVoltage` sources held at `initial_volts`. Each
  capacitor starts at its solved signed terminal voltage difference
  `V = V(terminal 1) − V(terminal 2)`. A successful pre-switch solve initializes
  capacitor voltages only: non-fatal `t = 0⁻` diagnostics (such as resistor
  power-rating violations or non-resistor power overflows) do not block startup
  and are not retained once stepping begins, matching Cirtam's latest-step
  diagnostic model. If the operating point cannot be solved
  (for example, a floating DC node between two series capacitors or a singular
  circuit), initialization fails with actionable diagnostics before the run
  starts and leaves simulation state unchanged.

User-defined per-capacitor starting voltages and additional physical capacitor
properties (such as ESR or voltage rating) remain future work. Since Cirtam
0.0.22, connecting ideal voltage sources directly across capacitors with an
incompatible `t = 0` voltage (such as a `0 s` step across a `0 V` capacitor)
remains solvable with a Backward Euler spike (`C × ΔV / dt`) and emits a
run-retained warning explaining that the step-1 peak depends on the timestep and
is not a reliable physical peak measurement.

## Backward Euler companion

For a fixed timestep `dt`, the next current is
`i_next = (C / dt) × (v_next − v_previous)`. The core returns conductance
`G = C / dt` and the signed history current `i_history = −G × v_previous`.
Adding the terms gives `i_next = G × v_next + i_history` in the terminal 1
to terminal 2 direction. A positive previous voltage gives a negative
history current.

Companion evaluation uses the last stored voltage without changing it. The
step solver commits the new time and capacitor voltages after a successful
solve with finite readings.

A step whose companion terms are zero or non-finite reports a serious
diagnostic on the capacitor. A step whose linear equations are singular or
numerically out of range reports a serious equation diagnostic. In both cases
the step fails: it returns an error with no readings and leaves the simulated
time and capacitor history unchanged.

A resistor power-rating violation is distinct from a failed solve. When a step
solves with finite readings that exceed a resistor's power rating, the core
still returns the solved readings alongside a serious diagnostic at that
resistor and commits the new time and capacitor voltages. Subsequent steps use
that committed state and clear the overload diagnostic once dissipation drops
within the rating.

## Timed runs

A desktop Timed run containing a capacitor creates one transient state at `t = 0`
initialized either to `0 V` (default) or to the solved `t = 0⁻` DC operating
point before spawning the worker, and reuses that state for the whole run. Failed
initialization rejects startup before any worker starts. The
first reading is published after the first integration step, not at zero. Each
step uses the configured timestep, shortened when necessary so the final step
ends exactly at the requested end time; the shortened duration is passed to the
capacitor companion equation. `Save results from` controls only retained
history, so steps before that time still update the capacitor state. A zero end
time completes without a solved sample. A resistor rating violation publishes
the solved reading and serious diagnostic and continues the run to completion,
whereas a failed step stops the run as failed and reports its diagnostics and
attempted time without replacing the last successful reading.

Since 0.0.15, the app plots one selected transient trace using direct
sample-to-sample segments over retained samples only (no synthesized zero-time
point). Timed history retains up to 4,096 samples; when more are produced, the
worker keeps every other sample, doubles the stride, and always keeps the final
step, and the plot reports retained and total counts. Since 0.0.16, trace
selection defaults to a relevant component (such as a capacitor in transient runs),
disables Current on Ground, and provides a hover `(t, value)` readout snapped
to the nearest retained sample. The reference run plots only its retained
samples for both open and late save windows.

## Live runs

Live runs use the same selected transient initialization (`0 V` by default, or
the pre-switch `t = 0⁻` DC operating point) and fixed-step Backward Euler
integration. Failed initialization rejects startup before any worker starts.
They advance at a target speed or as fast as possible until
stopped or until a step fails. Wall-clock pacing and plot refresh are independent
of the integration timestep. The plot keeps the latest 1,024 samples. Source
edits during a run are available only in Live DC analysis.

## Reference circuit

Use a 1 kΩ resistor, a 10 µF capacitor, and a source that steps from 0 V to
10 V. With a 1 ms timestep, the first Backward Euler sample is at 1 ms.
It gives approximately 0.909091 V across the capacitor and +9.090909 mA
into terminal 1. The solved voltage becomes the stored capacitor history.

The time constant is `RC = 10 ms`. One time constant after the step,
the analytical capacitor voltage is `10 V × (1 − exp(−1)) ≈ 6.321 V`.
The numerical result at 10 ms should approach that value as the fixed
timestep decreases.

For the desktop Timed path, the reference run uses a 1 ms timestep and a
2.5 ms end time. It samples at 1, 2, and 2.5 ms with step durations of 1, 1,
and 0.5 ms. The corresponding Backward Euler capacitor voltages are 0.909091 V,
1.735537 V, and 2.129083 V. Setting `Save results from` to 1.5 ms retains only
the 2 ms and 2.5 ms samples, while the final readings stay the same because
the earlier steps are still integrated.

With the source held at 10 V, a DC operating-point solve reports 10 V across the
capacitor and 0 A through it. Running that constant 10 V RC circuit in Transient
with **Start from DC operating point** starts at 10 V and holds 10 V / 0 A on
every step, while **Start at zero** charges from 0 V. With `dt = 1 ms` and
`q = 10/11`, DC initialization also produces:

- `0 → 10 V` step: starts at `0 V`; step 1 reads `10/11 ≈ 0.909091 V` (`+9.090909 mA`).
- `5 → 10 V` step: starts at `5 V`; step 1 reads `60/11 ≈ 5.454545 V` (`+4.545455 mA`) and step `k` follows `10 − 5 × q^k`.
- `10 → 0 V` step: starts at `10 V`; step 1 reads `100/11 ≈ 9.090909 V` (`−9.090909 mA`) and step `k` follows `10 × q^k`.

## Audit of decimal step boundaries

Ten direct 0.1 s steps on the series RC circuit with a 0-to-10 V, 1 s ramp
must reach the endpoint at 1 s. In v0.0.13, accumulated rounding left the
source at 9.999999999999998 V. The core now carries clock roundoff between
successful steps. The regression checks the source and capacitor on each
step and the exact final time and source voltage. Timed worker coverage also
checks 0.3 s steps with a shortened last step and a ramp ending on an interior
0.5 s boundary of the 0.1 s schedule.

## Proposed public API cleanup

In a separate compatibility review, consider making companion evaluation
crate-visible and the capacitor voltage commit private. Keep signed companion
terms, overflow and underflow, invalid indices, nonfinite writes, and isolated
history mutation as module unit tests. Integration tests should charge or
discharge through `step_backward_euler` and check readings, committed history,
overload recovery, and numerical rollback. Check external consumers before
narrowing either public method.

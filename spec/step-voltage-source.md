# Step voltage source

A step voltage source is an independent ideal voltage source whose terminal
voltage changes from one specified level to another at the start of a transient
run. The desktop editor supports placement, value validation, and `.crtm`
persistence. The core transient step samples the waveform at the end of its
timestep.

## Parameters

| Parameter | Unit | Meaning |
| --- | --- | --- |
| Initial voltage | volt (V) | Source voltage before the transition |
| Final voltage | volt (V) | Source voltage after the transition |
| Transition time | second (s) | Duration of the linear change from initial to final |

Define the source voltage as `V_source = V(terminal 1) − V(terminal 2)`, using
the same terminal order and positive-current convention as the existing DC
voltage source. Negative voltage levels are valid and reverse the source
polarity. An equal initial and final voltage makes the source constant at that
level.

Store voltage levels in volts and transition time in seconds. In `.crtm` v3
files, `params` uses `"kind": "StepVoltage"` with `initial_volts`,
`final_volts`, and `transition_seconds`, as described in the
[save format](save-formats.md#circuit-documents). The editor entry uses the
existing case-sensitive SI prefixes for voltage and time, including `p`, `n`,
`u`/`µ`/`μ`, `m`, `k`, `M`, and `G`. Validate the converted values, not only
the typed number.

The editor places a new step voltage source with an initial voltage of `0 V`, a
final voltage of `10 V`, and a transition time of `0 s`. Details edits the
initial voltage, final voltage, and transition time. These controls, like the
file boundary, require finite values and a nonnegative transition time.

## Validation

- Initial and final voltage must be finite after unit conversion. Any finite
  signed value is valid.
- Transition time must be finite and greater than or equal to zero seconds.
  Zero is valid and describes an ideal instantaneous step. Negative, infinite,
  and non-numeric values are invalid.
- Reject values that overflow to infinity during conversion.
- The same rules apply at both editor input and `.crtm` file boundaries.

## Waveform

The transition starts at `t = 0`, the start of the transient analysis. Let `T`
be the transition time. The source voltage is:

| Time | Source voltage |
| --- | --- |
| `t < 0` | Initial voltage |
| `t = 0` when `T > 0` | Initial voltage |
| `0 < t < T` | `V_initial + (V_final − V_initial) × t / T` |
| `t = T` when `T > 0` | Final voltage |
| `t > T` | Final voltage |
| `t ≥ 0` when `T = 0` | Final voltage |

Thus the source holds the initial voltage before the transition, changes
linearly during it, and holds the final voltage at and after its end. A zero
transition time is a right-continuous ideal step: the value at exactly `t = 0`
is the final voltage. All step sources share the same analysis origin; there is no separate delay
parameter in the current model.

## Analysis availability

Cirtam 0.0.13 runs step voltage sources in desktop Timed transient runs using
the core Backward Euler solver. The run publishes its first reading after the
first integration step and evaluates the waveform at the end of each step,
including a shortened final step at the requested end time. `Save results from`
controls retained history only; every step from zero is integrated. A zero end
time completes without a solved sample.

Since 0.0.18, desktop Live runs also integrate step voltage sources with
Backward Euler. They support a target speed or unpaced operation, and source
values are fixed for the duration of the transient run. Both modes plot
retained samples with direct sample-to-sample segments. Timed history thins to
at most 4,096 samples and keeps the final step. Live history keeps the latest
1,024 samples.

**Auto** selects Transient for any step source. Manual **DC Operating Point**
and `cirtam-inspect` reject every step source, even when both voltage levels
are equal. Neither endpoint is substituted. Choose Auto or Transient in the
desktop app, or replace the step with a constant DC source for a DC solve.

## Capacitor reference case

The [capacitor reference circuit](capacitor.md#reference-circuit) uses a step
voltage source with:

- Initial voltage: `0 V`
- Final voltage: `10 V`
- Transition time: `0 s`

For that source:

- Before `t = 0`, the source voltage is `0 V`.
- At `t = 0` and after, the source voltage is `10 V`.

The capacitor independently starts with `0 V` across its terminals. That
starting voltage is a capacitor initial condition, not the source's initial
voltage and not a value copied from the source's step. When the source steps to
`10 V` at `t = 0`, the capacitor voltage does not jump; the series resistor sees
the full `10 V` and the initial current is `10 V / 1 kΩ = 10 mA`. The capacitor
then charges toward `10 V`. With `RC = 10 ms`, the analytical capacitor voltage
one time constant after the step is approximately `6.321 V`.

A nonzero source transition time changes how quickly the source reaches its
final level. It does not change or replace a capacitor's or inductor's own
starting state. Since Cirtam 0.0.21, transient runs offer **Start at zero**
(default) and **Start from DC operating point**. Under DC operating-point
initialization at `t = 0⁻`, every `StepVoltage` source evaluates to
`initial_volts` (even when `transition_seconds = 0`), while ideal capacitors act
as open circuits and inductors act as zero-voltage branches (or `winding_ohms`
when configured, since 0.0.22). Thus a `0 → 10 V` step initializes an RC
capacitor at `0 V` and an RL inductor at `0 A`, a `5 → 10 V` step starts an RC
capacitor at `5 V`, and a `10 → 0 V` step discharges a capacitor from `10 V` or
an inductor from its pre-switch DC current. Standalone DC analysis and
`cirtam-inspect` continue rejecting `StepVoltage` sources unchanged. Bundled
step-driven examples include [RC charging](../examples/rc-charge.crtm),
[RL charging](../examples/rl-charge.crtm), and
[Series RLC](../examples/rlc-series.crtm). User-defined capacitor or inductor
starting states remain deferred.

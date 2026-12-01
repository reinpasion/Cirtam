# Step voltage source

A step voltage source is an independent ideal voltage source whose terminal
voltage changes from one specified level to another at the start of a transient
run. Cirtam 0.0.7 adds editor controls, input validation, and `.crtm`
persistence. Transient solving follows in later roadmap milestones, so a circuit
containing a step voltage source reports an unsupported-analysis diagnostic
instead of a DC result. Cirtam 0.0.6 defined the model and its reference case.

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

Store voltage levels in volts and transition time in seconds. In `.crtm` files,
`value` holds the initial voltage and the `step` object holds `final_volts` and
`transition_seconds`, as described in the [save format](save-formats.md#circuit-documents).
The editor entry uses the existing case-sensitive SI prefixes for voltage and
time, including `p`, `n`, `u`/`µ`/`μ`, `m`, `k`, `M`, and `G`. Validate the
converted values, not only the typed number.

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
- Apply the same rules at input and file boundaries when editing and
  persistence arrive in 0.0.7.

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
is the final voltage. All step sources share the same analysis origin; there is
no separate delay parameter in 0.0.7.

## Analysis availability

Cirtam 0.0.7 supports placement, wiring, editing, and persistence but not
transient solving. Running a circuit that contains a step voltage source reports
a serious unsupported-analysis diagnostic at that source and asks the user to
remove it. The other independent DC voltage and current sources keep their
existing DC behavior.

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
final level. It does not change or replace the capacitor's own starting voltage.
General transient initialization and user-defined capacitor starting voltages
remain deferred as described in the [capacitor specification](capacitor.md).

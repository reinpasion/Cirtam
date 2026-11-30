# Step voltage source

A step voltage source is an independent ideal voltage source whose terminal
voltage changes from one specified level to another at the start of a transient
run. Cirtam 0.0.6 defines the model and its reference case only. Editor controls,
input validation, and `.crtm` persistence are planned for 0.0.7. Transient
solving follows in later roadmap milestones. A step voltage source is not
available in the editor or in saved circuits in 0.0.6.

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

Store voltage levels in volts and transition time in seconds. The editor entry
defined in 0.0.7 uses the existing case-sensitive SI prefixes for voltage and
time, including `p`, `n`, `u`/`µ`/`μ`, `m`, `k`, `M`, and `G`. Validate the
converted values, not only the typed number.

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
no separate delay parameter in 0.0.6.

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

# Ideal capacitor

The desktop editor places non-polarized capacitors with two terminals. New
capacitors default to 10 µF. Cirtam 0.0.5 saves and reopens capacitors with
their capacitance, position, rotation, terminals, and wiring; the
[save format](save-formats.md) documents the representation. The core advances
a run through repeated fixed Backward Euler steps. Desktop transient runs are
scheduled in the [roadmap](../docs/roadmap.md).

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

## First transient case

Connect a voltage source, resistor, and capacitor in series. Connect the source
positive terminal to capacitor terminal 1 through the resistor, and return
capacitor terminal 2 to the grounded source negative terminal. The
[step-voltage source](step-voltage-source.md) holds at 0 V before stepping to
10 V at time zero with a zero transition time. Start the capacitor with 0 V
across its terminals and advance using fixed-step Backward Euler.

Gear 2 and trapezoidal integration are planned successors. Validate each
separately against reference circuits before switching from Backward Euler.
General transient initialization and user-defined starting voltages are deferred.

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

## Reference circuit

Use a 1 kΩ resistor, a 10 µF capacitor, and a source that steps from 0 V to
10 V. With a 1 ms timestep, the first Backward Euler sample is at 1 ms.
It gives approximately 0.909091 V across the capacitor and +9.090909 mA
into terminal 1. The solved voltage becomes the stored capacitor history.

The time constant is `RC = 10 ms`. One time constant after the step,
the analytical capacitor voltage is `10 V × (1 − exp(−1)) ≈ 6.321 V`.
The numerical result at 10 ms should approach that value as the fixed
timestep decreases.

With the source held at 10 V, a DC operating-point solve should report
10 V across the capacitor and 0 A through it.

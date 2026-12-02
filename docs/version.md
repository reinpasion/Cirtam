# Cirtam Version History

Completed updates are listed newest first.

## 0.0.12 — RC timestep accuracy and numerical-failure checks

- Added a reference-circuit accuracy check at the same 10 ms simulated time for 10 ms, 1 ms, and 0.1 ms timesteps. The coarse 10 ms step reads 5 V across the capacitor and +5 mA into terminal 1; smaller timesteps reduce the capacitor voltage error toward the continuous 6.321 V result. All source, capacitor, resistor, and ground readings are checked at the shared instant.
- Extended the transient step failure checks. Out-of-range capacitor companion terms report a serious diagnostic on the capacitor, and a subsequent equation failure reports singular or numerically out-of-range equations. Both leave the simulated time and every capacitor history unchanged, and equation failures return no readings.
- The core API is unchanged. Desktop Timed and Live runs continue to sample DC operating points, and the `.crtm` format stays the same.

## 0.0.11 — Repeated Backward Euler transient steps

- Added regression coverage that advances one run state through repeated fixed Backward Euler steps. Each step reuses the capacitor voltages committed by the previous step and advances simulated time by one timestep.
- Verified the 1 kΩ, 10 µF reference circuit for charging and discharging against the discrete recurrence `q = 1 / (1 + dt / RC)`. Ten 1 ms steps reach 10 ms, and a 0.1 ms step is closer to the continuous references of approximately 6.321 V charging and 3.679 V discharging.
- The core API is unchanged. Desktop Timed and Live runs continue to sample DC operating points, and the `.crtm` format stays the same.

## 0.0.10 — First Backward Euler transient step

- Added a core entry point that solves one fixed step, evaluates step voltage sources at the end of the timestep, and commits the new time and capacitor voltages only after a successful solve with finite readings.
- Verified that the first 1 ms sample of the 1 kΩ, 10 µF reference circuit reads approximately 0.909091 V and +9.090909 mA at the capacitor, and that a 2 ms source ramp supplies 5 V at the first sample.
- Desktop Timed and Live runs continue to sample DC operating points, and the `.crtm` format stays the same. Repeated-step validation is scheduled for 0.0.11.

## 0.0.9 — Backward Euler capacitor companion

- Added run-local capacitor voltage history, initialized to 0 V at simulated time zero and keyed by component index.
- Added fixed-step Backward Euler conductance and signed history current. Evaluation leaves the previous voltage intact and reports non-finite terms with a capacitor diagnostic.
- The desktop Run controls continue to sample DC operating points, and `.crtm` files keep their existing format. Solving a full transient step is planned for 0.0.10.

## 0.0.8 — Transient-analysis foundation

- Added a core transient-analysis model with a validated fixed timestep and per-run state that starts at simulated time `t = 0`.
- Kept transient state separate from the saved `Circuit` and `.crtm` files. The desktop Run behavior is unchanged and still samples DC operating points.
- Capacitor state, Backward Euler equations, and the first solved transient step remain in later roadmap milestones.

## 0.0.7 — Step-voltage source editing and persistence

- Added a step voltage source to the component palette. Place, rotate, move, wire, and edit its initial voltage, final voltage, and transition time with the existing SI prefixes and finite-value validation.
- Added `.crtm` saving and reopening for the source's settings, geometry, terminals, and connections. The `StepVoltage` kind stores the initial voltage in `value` and the final voltage and transition time in a `step` object; the format version stays unchanged because no existing field or connection rule changed.
- Existing version 1 and version 2 documents keep their original component values and connections. Readers older than 0.0.7 cannot open files that contain a step voltage source.
- Running a circuit that contains a step voltage source reports a serious unsupported-analysis diagnostic. Transient solving and DC behavior for the new source remain in later roadmap milestones; existing DC sources are unchanged.

## 0.0.6 — Step-voltage source specification

- Added the [step-voltage source specification](spec/step-voltage-source.md) defining initial voltage, final voltage, and transition time in volts and seconds, with finite-value validation and a nonnegative transition time.
- Defined the source voltage before, during, and after the transition, including a right-continuous instantaneous step when the transition time is zero.
- Recorded the 0 V to 10 V step at time zero from the capacitor reference case and kept the capacitor's independent 0 V starting voltage distinct from the source's step.
- Step-voltage source editing, validation, and persistence are planned for 0.0.7; transient solving remains in later roadmap milestones.

## 0.0.5 — Capacitor persistence

- Added capacitor saving and reopening in `.crtm` files with capacitance in farads, position, rotation, terminal identities, and wiring.
- Existing version 1 and version 2 documents keep their original component values and electrical connections. Capacitors use the existing component fields, so the format version and migration rules stay unchanged.
- Invalid capacitance is rejected on save, while structurally valid files with repairable values still open for editing. A failed save preserves the prior file and leaves edits marked as unsaved.
- Capacitor circuits remain blocked from simulation until the solver milestone.

## 0.0.4 — Capacitor placement and editing

- Added an ideal non-polarized capacitor with a default of 10 µF. Place, rotate, move, and wire it in the desktop editor, and edit its capacitance with SI prefixes.
- Saving and running circuits that contain capacitors show a message explaining when support is planned.

## 0.0.3 — Legacy wire junction regression

- Added a regression check that version 1 coordinate-based files connect component terminals lying inside a wire segment and preserve the expected current-load readings.

See the [roadmap](roadmap.md) for the full sequence.

## 0.0.2 — Ideal capacitor specification

- Added the [ideal capacitor specification](spec/capacitor.md), covering capacitance in farads with SI prefixes, voltage and current conventions, and open-circuit behavior at a DC operating point.
- Defined the first RC charging reference circuit, its initial conditions, and fixed-step Backward Euler as the initial transient integration method. Recorded Gear 2 and trapezoidal integration as planned successors.

## 0.0.1 — Initial foundation

- Added a desktop circuit editor supporting resistors, independent DC voltage and current sources, ground, and ideal voltmeters and ammeters.
- Added linear DC operating-point solving and circuit diagnostics.
- Added saving and opening `.crtm` circuit files.
- Added Timed and Live runs that sample DC operating points, with pause and resume and run-local source edits in Live mode.

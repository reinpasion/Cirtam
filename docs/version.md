# Cirtam Version History

Completed updates are listed newest first.

## 0.0.22 — Inductors, RL simulation, and schematic editing

- **Inductor component and configurable modeling:** Added two-terminal `Inductor`
  (`10 mH` default) with optional internal series `winding_ohms` (preserving
  explicit `0 Ω` distinctly from a blank ideal winding) and optional
  `rated_amperes` diagnostics (non-blocking, never clamping current or
  destroying the component), documented in [spec/inductor.md](../spec/inductor.md).
- **DC operating point & Backward Euler RL transient:** Implemented branch-variable
  MNA solving for ideal zero-voltage and non-ideal resistive DC inductors (joining
  ideal-branch loop checks when $R_w = 0$) and Backward Euler transient integration
  (`v[n+1] = (L/h + R_w) i[n+1] − (L/h) i[n]`) with atomic commit/rollback,
  shortened final timesteps, and mixed RLC support across Timed and Live runs.
- **Transient initialization & impulse diagnostics:** Extended both **Start at
  zero** (`0 V` / `0 A`) and **Start from DC operating point** ($t = 0^-$ solved
  capacitor voltages and inductor currents) to inductors. Added run-retained
  `t = 0` warnings for solvable `I-L` cutsets and `V-C` loops with incompatible
  initial conditions while continuing to block unsolvable topologies, including
  overflow-safe magnitude checks on extreme sources.
- **Analysis selection, results UI & `cirtam-inspect`:** Updated **Auto** to
  select Transient when a circuit contains a capacitor, inductor, or step
  voltage source. Added inductor Details measurements (terminal voltage, branch
  current, signed terminal power, stored magnetic energy, configured winding
  loss, and rated-current status), defaulted Transient plot traces to **Current**
  for inductors and **Voltage** for capacitors on component switches, and
  extended DC-only `cirtam-inspect` (CLI and MCP) with additive
  `stored_energy_joules` and optional `winding_power_watts` JSON fields (`null`
  with diagnostics on derived overflow).
- **Standardized editing, auto labeling & schematic text appearance:**
  Standardized component Details panels across all component families with
  descriptive labels, tooltips, uniform SI formatting, and **Additional
  properties** grouping. Added automatic `R1`, `C1`, `L1`, `V1`, `I1`, `VM1`,
  `A1` numbering with unique labels on Copy/Paste, synthesized bold labels with
  regular-weight SI values, rotation-aware horizontal/vertical placement,
  independent manual label/value dragging (stored as component-relative grid
  offsets that rotate with the symbol), and per-component **Appearance**
  visibility and reset controls that never alter electrical behavior.
- **Reference circuits:** Added [examples/rl-charge.crtm](../examples/rl-charge.crtm)
  (`0 → 10 V`, `100 Ω`, `1 H`, `A1`, `VM1`, $\tau = 10\,\text{ms}$) and
  [examples/rlc-series.crtm](../examples/rlc-series.crtm) (`0 → 10 V`, `100 Ω`,
  `1 H`, `100 µF`, `A1`, `VM1`, $\zeta = 0.5$), verified against independent
  analytical and Backward Euler references (`1 ms` and `0.1 ms` timesteps).
- **Compatibility & known limitations:** Retained `.crtm` v3 with direct
  serialization of `Inductor` parameters and omitted-at-default `appearance`
  metadata; older Cirtam releases cannot open files containing inductors or
  `appearance`. Backward Euler introduces artificial numerical damping on
  oscillatory circuits (Trapezoidal/Gear 2 and full RLC damping characterization
  remain future milestones); step-1 impulse peaks depend on timestep; pure
  current-source-only inductive nodes hit the linear pivot limit above
  $R_{\text{eff}} = 10^{13}\,\Omega$; `cirtam-inspect` stays DC-only; and
  persistent $t = 0^-$ overload summaries stay deferred to Milestone 7.

## 0.0.21 — Transient initialization

- Added explicit transient initialization with **Start at zero** (default) and
  **Start from DC operating point** in `cirtam-core`, the Simulation menu, and
  Simulation settings.
- DC initialization solves the pre-switch operating point at `t = 0⁻` with
  capacitors treated as open circuits and `StepVoltage` sources held at
  `initial_volts`, preserving signed capacitor polarity across single and
  multi-capacitor circuits while keeping standalone DC `StepVoltage` rejection
  unchanged.
- Rejected unsolvable or floating-node DC operating points before starting a
  Timed or Live run, leaving simulation state unchanged and surfacing actionable
  component and wire diagnostics directly in Design mode.
- Shown the session-only Initialization selector whenever Transient is selected
  or resolved through Auto, preserved it across analysis switches, locked it
  during active or paused runs, reset it to Start at zero on successful New and
  Open, and kept `.crtm` v3 unchanged.
- Verified constant 10 V steady state vs. zero-start charging, `0 → 10 V`,
  `5 → 10 V`, `10 → 0 V`, and ramped RC responses against hand-calculated
  Backward Euler references, reversed polarity, multi-capacitor circuits,
  floating-node diagnostics, and Timed/Live pause/resume behavior.

## 0.0.20 — Analysis selection and capacitor DC support

- Choose Auto (default), DC Operating Point or Transient in the toolbar,
  Simulation menu or settings. Both Timed and Live support either analysis.
  Changing analysis clears completed or failed results.
- DC treats capacitors as open circuits and diagnoses floating nodes.
  Step sources still require Transient. Purely resistive circuits can now
  run in Transient, and capacitors still start at 0 V.
- Added `analysis` and signed `power_watts` to DC-only CLI and MCP reports.
  Normalized negative zero in readings and flagged derived power overflow
  on the affected component.
- Kept `.crtm` v3 unchanged. Analysis preferences stay in the session.
  New and Open reset the preference to Auto on success.

## 0.0.19 — Typed components and v3 circuit files

- Replaced flat component values with typed parameters and made explicit
  connections mandatory. Removed coordinate-based legacy inference.
- Adopted strict, direct `.crtm` v3 serialization. Older formats are rejected.
  Converted bundled examples and fixtures while preserving electrical behavior.
- Improved terminal bounds, validation order, resistor tolerance overflow
  checks and UTF-8 BOM handling.
- Verified reference DC and transient results, editor data protection and
  CLI/MCP behavior with workspace regression tests.


## 0.0.18 — Public Live transient runs

- Desktop Live runs now use Backward Euler for circuits containing capacitors or step voltage sources. They support paced and unpaced operation, pause and resume, and a rolling 1,024-sample transient trace. Run-local source edits remain available only in Live DC runs.
- The default timestep is 1 ms. The Settings controls for timestep and target speed display small values and scale drag sensitivity to the current value.
- Verified bit-identical capacitor voltage and current at the same step in paced and unpaced Live runs on the saved RC example. Slow runs publish samples independently of the wall-clock wait before the next step.

## 0.0.17 — Live transient worker prep

- Timed transient runs now take fixed Backward Euler steps and solve the final step at the exact requested end time. The transient solver clock supplies sample times and controls retention.
- Transient runs explicitly reject queued source edits. Public Live runs continue to support DC circuits and direct transient circuits to Timed mode.
- Verified the Live transient worker behind the public mode gate, including pause and resume, a fresh capacitor state on restart, and clock and charge continuity through the 1,024-sample rolling window.

## 0.0.16 — Saved RC example and trace inspection

- Added [examples/rc-charge.crtm](../examples/rc-charge.crtm), a `.crtm` v2 saved reference RC circuit (`1 kΩ`, `10 µF`, `0 → 10 V` instantaneous step), verified to round-trip cleanly and solve to approximately `0.909091 V` and `+9.090909 mA` at `1 ms`.
- Updated trace selection in the plot window to pick a relevant default component for the active analysis (preferring capacitors in transient runs and resistors or meters in DC runs) instead of always starting on component index `0`.
- Disabled the **Current** toggle (with an explanatory hover message) and fell back cleanly to Voltage whenever Ground is selected, since current is undefined at the ground reference.
- Added hover `(t, value)` sample inspection on both DC and transient plots, snapping to the nearest retained sample with a vertical hairline, highlighted dot, and SI-formatted readout (with higher-precision fallback on narrow offset time windows).
- Verified transient current traces on the saved RC circuit for both open and late save windows, hover snapping on non-uniform steps, and an end-to-end desktop test inspecting the `1 ms` capacitor voltage (`909.090909 mV`) and current (`9.090909 mA`). The `.crtm` format is unchanged.

## 0.0.15 — Transient trace plotting and bounded Timed history

- Timed transient runs now show a **Transient samples** window plotting one selected voltage or current trace. DC runs keep the **DC operating-point samples** window and its stair-step rendering. Transient samples use direct point-to-point segments and only retained solved readings; no zero-time sample is synthesized. A single sample renders as a dot, and an empty selection explains that no retained samples exist.
- Time-axis labels use adaptive SI prefixes such as `1 ms`, `2.5 ms`, and `100 ns`, with a higher-precision fallback when a narrow offset window would otherwise show identical start and end labels.
- Timed history now retains up to 4,096 samples from the save window. When more are produced, the worker keeps every other sample, doubles the stride, and always keeps the final step. The plot reports retained step range plus plotted and total counts when thinning occurs. Live history still keeps the latest 1,024 samples.
- The worker publishes latest snapshot metadata with incremental history appends, replacing the full history only when thinning compacts it. Refreshes no longer clone the full history, multiple publishes before a poll keep every sample, and completed, failed, and paused runs flush pending samples.
- Verified a 10,000-step Timed run against the thinning and retention limits, burst mailbox delivery with and without compaction, Live rolling history, save-window edges, and a failure after retained samples. The reference 1 kΩ, 10 µF Timed run plots only its retained samples for both open and late save windows. The `.crtm` format is unchanged.

## 0.0.14 — Timed transient save-window verification

- Verified that a fresh Timed run starts at zero with 0 V across the capacitor. The 1 kΩ, 10 µF reference circuit first publishes a reading at 1 ms and reaches 2.129083 V at 2.5 ms.
- Setting **Save results from** to 1.5 ms retains readings at 2 and 2.5 ms. Setting it to the 2.5 ms end time retains only the final reading. Both runs produce the same final voltages, currents, and resistor power as the run that retains every sample.
- A numerical failure at 1 ms still reports its attempted time and diagnostic when the save window opens at 2 ms. The zero-duration case completes without a sample.

## 0.0.13 — Timed transient runs

- Connected Timed runs to the core Backward Euler solver when the circuit contains a capacitor or step voltage source. Each run creates one transient state at `t = 0` in the worker, publishes its first reading after the first integration step, and reuses the committed capacitor voltages for every later step. DC-only Timed runs keep the existing DC path.
- Timed transient runs use the configured timestep, shorten the final step to land exactly on the end time, and pass that actual final duration to the core for both capacitor integration and step-source evaluation. A zero end time completes without stepping or publishing a solved sample.
- `Save results from` now controls only retained history. Every transient step from zero is still integrated, so a later save window does not change the final reading. Resistor power-rating violations are distinct from failed solves: a solved step that exceeds a resistor's rating returns its readings with a serious diagnostic at that resistor, commits the new time and capacitor state, and lets Timed runs continue to completion; a failed step returns an error, leaves the state unchanged, and publishes its diagnostics and attempted time without becoming a successful sample.
- Status and component reading views identify transient results instead of calling them DC. Live runs remain DC-only and direct circuits containing capacitors or step voltage sources to Timed mode, and DC-only requests (including `cirtam-inspect`) explain that those components require transient analysis in Timed mode. The DC operating-point plot stays hidden during transient runs while transient sample history continues to be recorded. The `.crtm` format is unchanged.
- Verified the 1 kΩ, 10 µF reference circuit with a 1 ms timestep and 2.5 ms end time. Samples at 1, 2, and 2.5 ms use 1, 1, and 0.5 ms steps; the final capacitor voltage is 2.129083 V. Repeating with `Save results from` at 1.5 ms retains samples at 2 and 2.5 ms and produces the same final readings. With a 75 mW resistor rating, step 1 (1 ms) dissipates 82.644628 mW, returns valid readings with a serious diagnostic at the resistor, and commits state; step 2 (2 ms) dissipates 68.301346 mW, advances using step 1's capacitor history, clears the diagnostic, and completes in Timed mode.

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

- Added the [step-voltage source specification](../spec/step-voltage-source.md) defining initial voltage, final voltage, and transition time in volts and seconds, with finite-value validation and a nonnegative transition time.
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

- Added the [ideal capacitor specification](../spec/capacitor.md), covering capacitance in farads with SI prefixes, voltage and current conventions, and open-circuit behavior at a DC operating point.
- Defined the first RC charging reference circuit, its initial conditions, and fixed-step Backward Euler as the initial transient integration method. Recorded Gear 2 and trapezoidal integration as planned successors.

## 0.0.1 — Initial foundation

- Added a desktop circuit editor supporting resistors, independent DC voltage and current sources, ground, and ideal voltmeters and ammeters.
- Added linear DC operating-point solving and circuit diagnostics.
- Added saving and opening `.crtm` circuit files.
- Added Timed and Live runs that sample DC operating points, with pause and resume and run-local source edits in Live mode.

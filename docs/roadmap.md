# Cirtam Roadmap

Cirtam is a Rust desktop circuit simulator for students and hobbyists. It should grow from basic circuits toward broad introductory coverage of electrical engineering and related fields, while remaining usable on modest hardware. Cirtam is a simulator, not a course or tutorial.

This roadmap is a direction for incremental work, not a promise that every item will ship. Each release should be small enough to implement, review, and validate on its own. Split a milestone further whenever it would otherwise combine several risky changes.

## Project-wide architectural principle — configurable component models

Every component family should start with an ideal or generic model that works with just its essential inputs. Users should be able to add physical detail to a placed component without redrawing the circuit. Apply this principle across the existing library and future electronics, digital logic and power components.

- **Define what blank means.** Document the units, valid range and default behavior of each optional property. Leaving a field blank retains the base model's behavior. Preserve an explicit zero wherever it has a distinct physical meaning. A generic BJT, for example, needs documented baseline parameters even when users enter no overrides.
- **Separate electrical behavior from ratings.** An inductor's winding resistance changes the circuit equations. Its current rating alone can trigger a diagnostic. Introduce each physical effect only when the solver supports it and reference tests cover both the default and configured behavior.
- **Make models reusable and shareable.** Let users name, save, edit, import and export individual models and collections. Keep the underlying model type distinct from the part name. A parameterized NPN model could represent a 2N2222, while a TIP120 may require a composite model with internally connected devices.
- **Keep saved circuits reproducible.** Store the model definition and effective parameters needed to simulate each placed device with the circuit. Opening a shared circuit should work without the author's library. Applying a newer library model to an existing circuit should be an explicit user choice.

Introduce these capabilities incrementally. Each component milestone should identify its supported properties and limitations. Shared libraries, composite models and exchange formats are future work with their own design and compatibility reviews.

## Versioning

- **Shipped sequence (`0.0.1`–`0.0.22`):** Small incremental releases incrementing the patch number by one.
- **Candidate `0.1.0` (Linear Circuits Desktop):** Complete introductory linear DC, transient, and AC desktop simulator.
- **Post-`0.1.0` tracks (`0.2.0`+ toward `1.0.0`):** Independent capability tracks (Nonlinear Electronics, Digital Logic, Power & Magnetics), keeping small `0.x.y` incremental releases along each track.
- **Future version numbers live here only:** Outside this file, reference upcoming milestones by name rather than by speculative version numbers. Assign the next `0.x.y` number only when a milestone becomes the **Next release**.
- **File formats vs. app versions:** Keep `.crtm` format versions (`v1`, `v2`, `v3`) decoupled from app version numbers (`0.0.x`, `0.1.0`, `1.0.0`).
- **Release readiness:** Keep Cargo package versions, the user-facing version, and [version history](version.md) aligned. Keep unfinished features out of releases until behavior is defined, reviewed, checked, and saved-file compatibility is verified.

## Shipped (`0.0.1`–`0.0.22`)

Cirtam currently provides a native desktop editor with standardized component edit panels, automatic component labeling (`R1`, `C1`, `L1`, `V1`, `I1`, `VM1`, `A1`), bold/regular rotation-aware schematic captions, manual label/value dragging, and per-component appearance visibility/reset controls; `.crtm` v3 persistence with mandatory explicit connections, typed component parameters, and optional `appearance` metadata; a linear DC operating-point solver (resistors with ratings and tolerance, capacitors, ideal and non-ideal inductors with optional winding resistance and rated current, independent DC voltage/current sources, ground, ideal voltmeters/ammeters); step-voltage sources; explicit analysis selection (`Auto`, `DC Operating Point`, `Transient`); explicit transient initialization (`Start at zero` default and `Start from DC operating point` at `t = 0⁻` for both capacitors and inductors); fixed-step Backward Euler transient solving in Timed and Live modes (including RC, RL, and mixed RLC circuits); and run-retained `t = 0` impulse warnings for incompatible `I-L` cutsets and `V-C` loops. Timed runs end at the requested time and thin full-span history to 4,096 samples. Live runs retain the latest 1,024 samples and support source edits only for DC analysis. Transient plots default inductors to Current and capacitors to Voltage, handle Ground current, and offer hover `(t, value)` inspection. Bundled examples cover DC divider, current load, RC charging, RL charging (`examples/rl-charge.crtm`), and series RLC (`examples/rlc-series.crtm`). The `cirtam-inspect` interface remains DC-only and reports inductor `stored_energy_joules` and configured `winding_power_watts`. Solving is capped at 512 components and 2,048 wire segments. See [version history](version.md) for release details.

## Completed — extensible schema

Version 0.0.19 replaces legacy connectivity inference and flat component fields with explicit node IDs and typed parameters. Only `.crtm` v3 is supported. See the [format specification](../spec/save-formats.md).

## Completed — analysis selection and transient initialization

Version 0.0.20 adds explicit DC Operating Point and Transient selection alongside the default Auto policy, with open-circuit capacitor DC support across desktop DC and `cirtam-inspect`. Version 0.0.21 completes explicit transient initialization (`Start at zero` default and `Start from DC operating point` solving `t = 0⁻` with open-circuit capacitors and `StepVoltage.initial_volts`), applied consistently across Timed and Live runs while rejecting unsolvable operating points before starting a run.

## Completed — inductors, RL simulation, and schematic editing

Version 0.0.22 introduces configurable two-terminal inductors (required inductance, optional series `winding_ohms` preserving explicit `0 Ω`, and optional `rated_amperes` diagnostics), ideal and non-ideal DC solving, Backward Euler RL and mixed RLC transient integration, inductor initial-current support across both initialization modes, run-retained `t = 0` `I-L` cutset and `V-C` loop impulse warnings, stored magnetic energy and winding-loss measurements across desktop and DC-only `cirtam-inspect`, standardized component edit panels, automatic component labeling, rotation-aware and manually draggable schematic text with appearance persistence, and the bundled `examples/rl-charge.crtm` and `examples/rlc-series.crtm` reference circuits. Capacitor additional physical properties (such as ESR or voltage rating) remain future configurable-model work.

## Upcoming milestones toward `0.1.0` (Linear Circuits Desktop)

Each milestone below should ship as small, reviewable releases. Assign version numbers as each becomes next.

### 4. Inductors, RL, SPST switching, Trapezoidal/Gear 2, and RLC damping
- **Completed (`0.0.22`) — Inductors & Backward Euler RL:** Configurable inductor specification and model (ideal + optional winding resistance and rated current), `.crtm` v3 persistence, ideal zero-voltage and non-ideal resistive DC behavior, Backward Euler RL transient integration with run-local current state and `t = 0⁻` DC initial currents, `I-L` cutset and `V-C` loop `t = 0` impulse warnings, `cirtam-inspect` DC inductor readings, component editor standardization, automatic labeling, schematic text positioning/appearance, and RL/RLC examples.
- **Next release — SPST switch and Live switching.** Add a two-terminal single-pole, single-throw (SPST) switch. Save its initial open or closed position in the schematic. Model an open switch as an open circuit and a closed switch as an ideal short. Allow manual toggling during Live DC and transient runs without changing the saved position. Verify load switching, RC charging and discharging, and RL current decay with a return path.
- **Trapezoidal & Gear 2 integration:** Extend run-local transient state beyond a single prior voltage/current (prior current/derivative, multi-step history, and previous `dt` including shortened final steps); handle startup/discontinuities; validate against RC and RL references and choose the default integrator before RLC damping.
- **RLC damping:** Validate underdamped, critically damped, and overdamped RLC responses using the updated integrator (not Backward Euler alone), and draw a zero baseline when traces cross zero.
- **Capacitor configurable properties (future modeling work):** Add optional capacitor physical parameters (such as ESR or rated voltage) following the configurable component modeling principle once scoped.

### 5. Symbolic/numeric solver separation
- Separate validation, topology, and symbolic matrix structure from numeric stamping in `cirtam-core` so multi-point AC sweeps (and later Newton-Raphson iterations) do not rebuild topology on every solve.

### 6. Sinusoidal sources, linear AC steady-state, and Bode plots
- **Sinusoidal source:** Amplitude, frequency, phase angle, and DC offset, with validation, editor controls, and persistence.
- **Complex linear AC steady-state:** Complex-number linear solver and distinct frequency-domain analysis mode for supported linear components.
- **Frequency sweep & Bode plots:** Log/linear sweep and magnitude/phase plots with shared axis gridlines and tick formatting reusable for transient plots.

### 7. Thinning-invariant measurements and `0.1.0` readiness
- **Filter & step-response measurements:** Cutoff/gain from AC sweeps; rise time, overshoot, settling time, and latched peak/rating-overload checks accumulated **online across every solved step** (including pre-switch `t = 0⁻` initialization and `t > 0`) in runner/core (must produce identical results even when display history above 4,096 samples is thinned).
- **`0.1.0` stabilization:** Usability and performance improvements from measured bottlenecks, broad regression and `.crtm` compatibility review, `cirtam-inspect` parity across supported `0.1.0` analyses, and packaging/diagnostics polish.

## Candidate `0.1.0` scope and post-`0.1.0` tracks

- **Candidate `0.1.0` (Linear Circuits Desktop):** Everything in the roadmap above—1–2 terminal components (`Resistor`, `Capacitor`, `Inductor`, SPST switch, `Voltage`, `StepVoltage`, `Sinusoid`, `Current`, `Ground`, `Voltmeter`, `Ammeter`), DC operating point, Timed & Live transient (Trapezoidal/Gear 2), linear AC steady-state & Bode plots, online measurements, `.crtm` extensible schema, and verified examples/diagnostics.
- **Post-`0.1.0` tracks (`0.2.0`+ toward `1.0.0`, independently prioritizable):**
  - **Nonlinear Electronics (`0.2.0`+ candidate):** N-terminal refactor (`circuit.rs`, `canvas.rs`, `solver.rs`, `Reading`), Newton-Raphson core (voltage limiting, convergence tolerances, failure diagnostics), multi-trace plot overlay, Diode & Rectifier, Ideal Op-Amp (deciding linear + rail-violation diagnostics vs. output saturation), BJT, MOSFET, and small-signal AC linearization around the DC operating point.
  - **Digital Logic (`0.3.0`+ candidate):** N-terminal refactor, logic levels + strict analog/digital net-boundary rejection (until bridges are scoped), combinational gates + feedback-cycle detection, and clocked flip-flops (discrete-event engine separate from analog solving).
  - **Power & Magnetics:** Single-phase AC power measurements, balanced three-phase circuits (reusing phase-shifted sinusoids), and a 4-terminal transformer model (polarity dots, ratio validation, isolated secondary handling).
  - **Eventual `1.0.0`:** Review once the chosen introductory tracks are coherent and `.crtm` / `cirtam-core` contracts are ready to stabilize.

## Scope boundaries

The goal is broad introductory coverage, not deep specialization or a claim of professional-grade accuracy. Keep detailed RF and antenna design, semiconductor device physics, grid protection and stability, industrial automation, full microcontroller firmware simulation, block-diagram/Laplace control tooling, and coupled analog/digital co-simulation outside the `1.0.0` promise unless separately scoped and validated.

AC analysis is a distinct frequency-domain analysis outside Timed/Live time-stepping. Generated simulation samples remain session state unless a clear user need justifies saving them.

`apps/cirtam-i` (web edition placeholder) is outside the `0.1.0` desktop roadmap; if developed later, prefer sharing the `.crtm` format rather than maintaining a divergent `.crtmi` format unless web-only requirements justify it. `cirtam-inspect` (CLI and MCP) tracks supported analyses explicitly rather than silently falling behind the desktop solver.

## Known design gates

Split or revisit a milestone if it hits any of these architectural boundaries:

- **SPST switching.** Apply Live toggles at simulation step boundaries and recheck connectivity. Preserve capacitor voltages and inductor currents across valid transitions. Diagnose invalid transitions such as shorting a charged capacitor or interrupting an inductor current with no return path. Keep the switch position fixed during an AC sweep.
- **Live transient edit safety:** Keep source edits blocked for transient runs until transient source editing is separately specified. Use `TransientState::time_seconds` as the single transient clock.
- **File schema before new device families:** The v3 tagged parameter schema is in place. Review versioning when adding new component types.
- **Explicit analysis mode and transient init:** In place as of `0.0.20`–`0.0.22`: analysis selection is explicit (`Auto`, `DC Operating Point`, `Transient`) and transient DC initialization evaluates `StepVoltage` at `initial_volts` during `t = 0⁻` with open-circuit capacitors and zero-voltage or `winding_ohms` inductors.
- **Multi-step integrator state:** Trapezoidal requires prior current/derivative plus discontinuity handling; Gear 2 requires two prior steps and previous `dt` (including shortened final steps).
- **Symbolic/numeric split before sweeps and NR:** Separate topology and validation from numeric stamping before multi-point AC sweeps and multi-iteration Newton-Raphson solves.
- **Thinning-invariant measurements:** Accumulate overshoot, rise time, settling time, and peaks online across every solved step—never from thinned `Snapshot::history`.
- **Multi-terminal refactor before 3+ pin parts (post-`0.1.0`):** Replace hardcoded 1–2 terminal assumptions in `circuit.rs`, `canvas.rs`, `solver.rs`, and `Reading` before adding op-amps, BJTs, MOSFETs, gates, or transformers.
- **Topology and mixed-signal edges:** `I-L` cutset and `V-C` loop `t = 0` impulse warnings shipped in `0.0.22`; add SPST transition diagnostics and (post-`0.1.0`) combinational feedback-cycle detection, isolated transformer secondary handling, and explicit rejection of mixed analog/digital nets until bridges are designed.

## Working principles

- Preserve electrical meaning. Breaking file changes are permitted during 0.0.x; propose migration support from 0.1.0 and a stable documented commitment at 1.0.0.
- Keep circuit equations separate from numerical integration choices, and keep solver behavior in `cirtam-core` rather than duplicating it in the desktop UI.
- Give each component family or analysis a defined model, validation rules, persistence representation, diagnostics, and focused reference checks.
- Verify claimed behavior against simple known circuits before expanding scope.
- Treat roadmap entries as proposals; implement only the next agreed, reviewable step.

# Cirtam Roadmap

Cirtam is a Rust desktop circuit simulator for students and hobbyists. It should grow from basic circuits toward broad introductory coverage of electrical engineering and related fields, while remaining usable on modest hardware. Cirtam is a simulator, not a course or tutorial.

This roadmap is a direction for incremental work, not a promise that every item will ship. Each release should be small enough to implement, review, and validate on its own. Split a milestone further whenever it would otherwise combine several risky changes.

## Versioning

- **Shipped sequence (`0.0.1`–`0.0.15`):** Small incremental releases incrementing the patch number by one.
- **Candidate `0.1.0` (Linear Circuits Desktop):** Complete introductory linear DC, transient, and AC desktop simulator.
- **Post-`0.1.0` tracks (`0.2.0`+ toward `1.0.0`):** Independent capability tracks (Nonlinear Electronics, Digital Logic, Power & Magnetics), keeping small `0.x.y` incremental releases along each track.
- **Future version numbers live here only:** Outside this file, reference upcoming milestones by name rather than by speculative version numbers. Assign the next `0.x.y` number only when a milestone becomes the **Next release**.
- **File formats vs. app versions:** Keep `.crtm` format versions (`v1`, `v2`, `v3`) decoupled from app version numbers (`0.0.x`, `0.1.0`, `1.0.0`).
- **Release readiness:** Keep Cargo package versions, the user-facing version, and [version history](version.md) aligned. Keep unfinished features out of releases until behavior is defined, reviewed, checked, and saved-file compatibility is verified.

## Shipped (`0.0.1`–`0.0.15`)

Cirtam currently provides a native desktop editor, `.crtm` v1/v2 persistence, a linear DC operating-point solver (resistors with ratings and tolerance, independent DC voltage/current sources, ground, ideal voltmeters/ammeters), capacitors, step-voltage sources, fixed-step Backward Euler transient solving in Timed mode, bounded full-span Timed history (4,096-sample thinning via an incremental mailbox), and single-trace transient plotting. Current limits: Live mode and `cirtam-inspect` remain DC-only, and solving is capped at 512 components and 2,048 wire segments. See [version history](version.md) for details on `0.0.1`–`0.0.15`.

## Next release (`0.0.16` — Saved RC example and trace inspection)

Open a saved RC circuit and inspect its charging curve end-to-end:

- **User workflow & acceptance check:** Open `examples/rc-charge.crtm` (`1 kΩ`, `10 µF`, `0 → 10 V` instantaneous step), run in Timed mode with a `1 ms` timestep, select the capacitor, and read approximately **`0.909091 V` and `+9.090909 mA` at `1 ms`** (matching [spec/capacitor.md](../spec/capacitor.md#reference-circuit)).
- **Changes needed:**
  1. Add the saved RC example circuit and a focused end-to-end desktop regression test.
  2. Default trace selection to a relevant circuit component (preferring reactive/resistive parts over Ground) and handle unavailable readings cleanly (e.g., Ground current).
  3. Verify transient current traces against the reference circuit.
  4. Add a hover `(t, value)` cursor readout on the plot so intermediate timestamps (such as `1 ms` on a longer run) can be inspected without shortening `End time`.

## Upcoming milestones toward `0.1.0` (Linear Circuits Desktop)

Each milestone below should ship as small, reviewable releases; assign version numbers as each becomes next.

### 1. Live transient RC runs (2 small releases)
- **Worker prep (hidden behind existing Live gate):** Unify the worker clock on `TransientState::time_seconds` (passing fixed `dt` directly on non-final steps instead of subtracting a second schedule clock), **explicitly block all Live edits during transient runs** (`Run::can_edit_sources()` returns `false` and `Run::queue_source()` rejects rather than `Runner::Transient` silently dropping edits), and verify pause/resume, Stop/fresh restart, and bounded 1,024-sample Live rolling history on transient state.
- **Public Live RC:** Lift the `Mode::Live` transient restriction, review Live pacing and default timestep ergonomics on `examples/rc-charge.crtm`, and verify numerical timestep, pacing, and UI refresh remain independent.

### 2. `.crtm` compatibility audit and extensible schema
- Audit `.crtm` v1 compatibility (legacy coordinate-based files, without tying naming to app versions).
- Replace unbounded flat optional fields on `Component` (`ratings`, `actual_ohms`, `step`, …) with an extensible tagged parameter schema (or `.crtm` v3) so older readers report an actionable upgrade error instead of raw JSON errors, before adding inductors and sinusoidal sources.

### 3. Explicit analysis mode and transient initialization
- **Explicit DC vs. Transient mode + capacitor DC parity:** Replace component-driven auto-routing with explicit analysis selection (`DC operating point` vs. `Transient`), and implement capacitor DC open-circuit solving per [spec/capacitor.md](../spec/capacitor.md) including `cirtam-inspect` parity.
- **Explicit transient initialization:** Support `"Start at zero"` vs. `"Start from DC operating point"`. Specify that during `t = 0⁻` DC-op initialization, an instantaneous `StepVoltage` evaluates to `V_initial` (not `V_final`), so a `0 → 10 V` step starts with `0 V` across the capacitor and charges rather than starting pre-charged.

### 4. Inductors, RL, Trapezoidal/Gear 2, and RLC damping
- **Inductor model & DC behavior:** Ideal inductor spec, persistence, DC short-circuit behavior (joining ideal-branch loop checks), current-source/inductor cutset diagnostics, and capacitor/voltage-source `0 s` step-impulse warnings.
- **Backward Euler RL:** Inductor run-local state and simple RL step-response validation.
- **Trapezoidal & Gear 2 integration:** Extend run-local transient state beyond a single prior voltage (prior current/derivative, multi-step history, and previous `dt` including shortened final steps); handle startup/discontinuities; validate against RC and RL references and choose the default integrator before RLC damping.
- **RLC damping:** Validate underdamped, critically damped, and overdamped RLC responses using the updated integrator (not Backward Euler alone), and draw a zero baseline when traces cross zero.

### 5. Symbolic/numeric solver separation
- Separate validation, topology, and symbolic matrix structure from numeric stamping in `cirtam-core` so multi-point AC sweeps (and later Newton-Raphson iterations) do not rebuild topology on every solve.

### 6. Sinusoidal sources, linear AC steady-state, and Bode plots
- **Sinusoidal source:** Amplitude, frequency, phase angle, and DC offset, with validation, editor controls, and persistence.
- **Complex linear AC steady-state:** Complex-number linear solver and distinct frequency-domain analysis mode for supported linear components.
- **Frequency sweep & Bode plots:** Log/linear sweep and magnitude/phase plots with shared axis gridlines and tick formatting reusable for transient plots.

### 7. Thinning-invariant measurements and `0.1.0` readiness
- **Filter & step-response measurements:** Cutoff/gain from AC sweeps; rise time, overshoot, and settling time accumulated **online across every solved step** in runner/core (must produce identical results even when display history above 4,096 samples is thinned).
- **`0.1.0` stabilization:** Usability and performance improvements from measured bottlenecks, broad regression and `.crtm` compatibility review, `cirtam-inspect` parity across supported `0.1.0` analyses, and packaging/diagnostics polish.

## Candidate `0.1.0` scope and post-`0.1.0` tracks

- **Candidate `0.1.0` (Linear Circuits Desktop):** Everything in the roadmap above—1–2 terminal linear components (`Resistor`, `Capacitor`, `Inductor`, `Voltage`, `StepVoltage`, `Sinusoid`, `Current`, `Ground`, `Voltmeter`, `Ammeter`), DC operating point, Timed & Live transient (Trapezoidal/Gear 2), linear AC steady-state & Bode plots, online measurements, `.crtm` extensible schema, and verified examples/diagnostics.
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

- **Live transient edit safety:** Do not lift the Live transient gate while `Run::can_edit_sources()` accepts edits that `Runner::Transient` silently clears; block Live transient edits explicitly first, and keep `TransientState::time_seconds` as the single transient clock.
- **File schema before new device families:** Avoid adding dozens of mutually-exclusive optional fields to a flat `Component` under `.crtm` v2; establish an extensible parameter schema before inductors and sinusoidal sources.
- **Explicit analysis mode and transient init:** Do not infer DC vs. Transient purely from component presence once capacitor DC solving and DC-biased circuits are needed, and evaluate `StepVoltage` at `V_initial` during `t = 0⁻` DC-op initialization.
- **Multi-step integrator state:** Trapezoidal requires prior current/derivative plus discontinuity handling; Gear 2 requires two prior steps and previous `dt` (including shortened final steps).
- **Symbolic/numeric split before sweeps and NR:** Separate topology and validation from numeric stamping before multi-point AC sweeps and multi-iteration Newton-Raphson solves.
- **Thinning-invariant measurements:** Accumulate overshoot, rise time, settling time, and peaks online across every solved step—never from thinned `Snapshot::history`.
- **Multi-terminal refactor before 3+ pin parts (post-`0.1.0`):** Replace hardcoded 1–2 terminal assumptions in `circuit.rs`, `canvas.rs`, `solver.rs`, and `Reading` before adding op-amps, BJTs, MOSFETs, gates, or transformers.
- **Topology and mixed-signal edges:** Add current-source/inductor cutset checks, voltage-source/capacitor step-impulse diagnostics, and (post-`0.1.0`) combinational feedback-cycle detection, isolated transformer secondary handling, and explicit rejection of mixed analog/digital nets until bridges are designed.

## Working principles

- Preserve existing `.crtm` compatibility and the electrical meaning of existing circuits.
- Keep circuit equations separate from numerical integration choices, and keep solver behavior in `cirtam-core` rather than duplicating it in the desktop UI.
- Give each component family or analysis a defined model, validation rules, persistence representation, diagnostics, and focused reference checks.
- Verify claimed behavior against simple known circuits before expanding scope.
- Treat roadmap entries as proposals; implement only the next agreed, reviewable step.

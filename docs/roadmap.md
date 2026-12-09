# Cirtam Roadmap

Cirtam is a Rust desktop circuit simulator for students and hobbyists. It should grow from basic circuits toward broad introductory coverage of electrical engineering and related fields, while remaining usable on modest hardware. Cirtam is a simulator, not a course or tutorial.

This roadmap is a direction for incremental work, not a promise that every item will ship. Each numbered step should be small enough to implement, review, and validate on its own. Split a step further whenever it would otherwise combine several risky changes.

## Versioning

- Start the new sequence at **0.0.1**.
- Each release increments the last number by one: `0.0.1`, `0.0.2`, `0.0.3`, and so on.
- A version should represent one small, finished, reviewed specification, feature, or compatibility fix. Do not wait to bundle a large subsystem into one release.
- Keep Cargo package versions, the user-facing version, and the [version history](version.md) aligned with this sequence.
- Keep an unfinished feature out of a release. A feature is ready when its behavior is defined, its implementation is reviewed, relevant checks pass, and saved-file compatibility has been considered.

## Incremental roadmap

The versions below are planning slots. Reorder, split, or defer them as implementation experience warrants; do not skip validation to preserve a number.

| Version | One small deliverable |
|---|---|
| **0.0.1** | Establish the current editor, linear DC operating-point solver, basic components, diagnostics, `.crtm` files, and continuous Timed/Live sampling of DC operating points as the starting foundation. |
| **0.0.2** | Specify the [ideal capacitor model](../spec/capacitor.md), its DC behavior, and the first RC transient reference case. |
| **0.0.3** | Add a focused regression case for an existing DC behavior or `.crtm` compatibility guarantee. |
| **0.0.4** | Add capacitor geometry, value validation, and editor presentation. |
| **0.0.5** | Persist capacitors while continuing to open existing 0.1 circuit files; document any format-version change. |
| **0.0.6** | Define a step-voltage source with explicit levels and transition time. |
| **0.0.7** | Add step-voltage source editing, validation, and persistence. |
| **0.0.8** | Add a core transient-analysis data model and run state, independent of any integration method. |
| **0.0.9** | Add the Backward Euler capacitor companion equation and per-run capacitor state in the core. |
| **0.0.10** | Solve one fixed Backward Euler step and validate it against simple RC charging behavior. |
| **0.0.11** | Advance repeated transient steps and validate charging, discharging, and the `RC` time constant. |
| **0.0.12** | Check timestep effects and numeric failure diagnostics for the RC solver. |
| **0.0.13** | Connect the existing Timed run settings to the transient runner, including end time, fixed timestep, and save-results-from time. |
| **0.0.14** | Verify transient Timed runs initialize at zero and integrate before the save window. |
| **0.0.15** | Plot one selected transient trace (defaulting to voltage, keeping the existing Voltage/Current toggle enabled) alongside existing DC readings using linear segments (not DC stair-step holds), adaptive SI time-axis formatting, and bounded full-span Timed retention (4,096-sample 2× thinning) via an incremental mailbox (no per-refresh full-history clones). |
| **0.0.16** | Improve transient trace selection for relevant RC readings (sensible default component, handling unavailable readings such as Ground current), verify transient current traces, and add a hover `(t, value)` cursor readout on the plot. |
| **0.0.17** | Connect the existing Live target speed and “As fast as possible” pacing choices to transient runs; unify the worker clock on `TransientState::time_seconds` (passing fixed `dt` directly on non-final steps) and review Live transient defaults/feedback. |
| **0.0.18** | Verify Pause and Resume preserve transient solver and capacitor state. |
| **0.0.19** | Verify Stop starts a fresh transient run and Timed completion retains its results. |
| **0.0.20** | Bound Live transient plot history (rolling window or decimation) without dropping solver state, distinct from Timed full-window retention. |
| **0.0.21** | Verify numerical timestep, execution pacing, and plot refresh remain independent in transient runs. |
| **0.0.22** | Set and verify the policy for editing circuit properties during Live runs; capacitance remains fixed unless explicitly agreed otherwise. |
| **0.0.23** | Add an RC example circuit and a focused end-to-end regression check. |
| **0.0.24** | Audit `.crtm` compatibility using saved files from the original 0.1 baseline, and introduce an extensible component-parameter schema (e.g., `.crtm` v3 or explicit schema/feature gating so older readers report an actionable upgrade error instead of raw JSON errors) before adding new device families. |
| **0.0.25** | Add explicit analysis-mode selection (DC operating point vs. Transient) and implement capacitor DC operating-point solving per [spec/capacitor.md](../spec/capacitor.md), including `cirtam-inspect` DC parity. |
| **0.0.26** | Define and implement an explicit transient initialization policy (“Start at zero” vs. “Start from DC operating point”) so existing zero-start RC circuits keep their meaning while DC-biased circuits can start in steady state. |
| **0.0.27** | Add a basic inductor model, its DC short-circuit behavior (joining ideal-branch loop checks), current-source/inductor cutset diagnostics, and capacitor/voltage-source step-impulse warnings. |
| **0.0.28** | Add Backward Euler inductor state and validate a simple RL response. |
| **0.0.29** | Extend core transient state for multi-step/derivative history and add Trapezoidal integration (with Backward Euler startup and discontinuity handling), validated against RC and RL reference circuits. |
| **0.0.30** | Add Gear 2 (BDF2) integration (handling variable/shortened final timesteps) and validate RC, RL, and switching behavior; choose and document the default method based on reference results. |
| **0.0.31** | Validate basic RLC underdamped, critically damped, and overdamped responses using the updated integrator rather than Backward Euler alone, and draw a zero baseline when traces cross zero. |
| **0.0.32** | Separate circuit validation, topology, and symbolic matrix structure from numeric stamping in `cirtam-core` so repeated transient, sweep, and nonlinear solves avoid rebuilding topology every iteration. |
| **0.0.33** | Add sinusoidal source definition (amplitude, frequency, phase angle, DC offset), validation, editor controls, and persistence. |
| **0.0.34** | Add a complex-number linear solver and linear AC steady-state analysis mode (distinct from Timed/Live time-stepping) for supported linear components. |
| **0.0.35** | Add AC frequency sweep (log/linear spacing) and magnitude/phase (Bode) plots with shared axis gridlines and tick formatting reusable for transient plots. |
| **0.0.36** | Add a core nonlinear Newton-Raphson solver foundation (voltage limiting/damping, convergence tolerances, iteration limits, and failure diagnostics) on top of separated symbolic/numeric assembly. |
| **0.0.37** | Add a diode model (spec, persistence, UI, DC and transient nonlinear checks) with documented assumptions. |
| **0.0.38** | Add multi-trace plot overlay (comparing 2+ selected traces on one time axis) ahead of input-vs-output, clocked digital, and three-phase circuits. |
| **0.0.39** | Validate a basic rectifier circuit and expose its transient output. |
| **0.0.40** | Refactor component geometry, canvas rendering/hit-testing, solver terminal indexing, and readings from hardcoded 1–2 terminals to general N-terminal components and per-terminal/pairwise readings. |
| **0.0.41** | Add an introductory BJT model (spec, persistence, UI, DC operating point, and transient) with a small validated example. |
| **0.0.42** | Add an introductory MOSFET model (spec, persistence, UI, DC operating point, and transient) with a small validated example. |
| **0.0.43** | Add small-signal AC linearization around the solved DC operating point for nonlinear devices (diodes, BJTs, MOSFETs) so amplifier stages work in AC sweeps. |
| **0.0.44** | Specify and add an ideal op-amp model, explicitly choosing between linear high-gain/nullor with rail-violation diagnostics vs. nonlinear output saturation. |
| **0.0.45** | Validate basic inverting and non-inverting op-amp feedback circuits. |
| **0.0.46** | Define digital logic levels, explicit analog/digital net-boundary rules (reject mixed analog/digital nets cleanly until bridges are scoped), and basic combinational gates. |
| **0.0.47** | Add combinational logic composition, combinational feedback-cycle detection (preventing infinite evaluation loops), and truth-table checks. |
| **0.0.48** | Add flip-flops and clock signals with discrete-event behavior defined separately from analog solving. |
| **0.0.49** | Add basic filter and step-response measurements (cutoff/gain from AC sweeps; rise time, overshoot, and settling time from transient traces), keeping scope within circuit analysis rather than block-diagram/Laplace tooling. |
| **0.0.50** | Add AC power measurements (real, reactive, apparent power, power factor) for single-phase circuits. |
| **0.0.51** | Add balanced three-phase circuit fundamentals (reusing phase-shifted sinusoidal sources and line-to-line measurements). |
| **0.0.52** | Add a basic 4-terminal transformer model (polarity dots, ratio validation, and explicit handling/diagnostics for electrically isolated secondary windings). |
| **0.0.53** | Add one cross-area example combining compatible circuit families within the supported analysis boundaries, and align `cirtam-inspect` CLI/MCP support with the documented analysis scope. |
| **0.0.54** | Improve usability (including interactive plot zoom/pan if needed) and solver performance (e.g., sparse factorization if needed) based on measured bottlenecks. |
| **0.0.55** | Run a broad regression and saved-file compatibility review across supported fundamentals. |
| **0.0.56** | Stabilize diagnostics, documentation, and packaging for the supported introductory scope. |
| **0.0.57** | Review whether the supported fundamentals are coherent and reliable enough to define a 1.0 scope. |

## Scope boundaries

The goal is broad introductory coverage, not deep specialization or a claim of professional-grade accuracy. Keep detailed RF and antenna design, semiconductor device physics, grid protection and stability, industrial automation, full microcontroller firmware simulation, block-diagram/Laplace control tooling, and coupled analog/digital co-simulation outside the 1.0 promise unless separately scoped and validated.

The initial RC transient work uses fixed-step Backward Euler. Trapezoidal (`0.0.29`) and Gear 2 (`0.0.30`) are scheduled before RLC damping validation (`0.0.31`) because Backward Euler introduces artificial numerical damping on oscillatory circuits. Validate each method separately against reference circuits before changing the default.

AC analysis (`0.0.34`–`0.0.35`) is a distinct frequency-domain analysis outside Timed/Live time-stepping. Generated simulation samples remain session state unless a clear user need justifies saving them.

`apps/cirtam-i` (web edition placeholder) is outside the 1.0 desktop roadmap; if developed later, prefer sharing the `.crtm` format rather than maintaining a divergent `.crtmi` format unless web-only requirements justify it. `cirtam-inspect` (CLI and MCP) tracks supported analyses explicitly rather than silently falling behind the desktop solver.

## Known design gates

Split or revisit a milestone if it hits any of these architectural boundaries:

- **Retention and clock integrity (`0.0.15`–`0.0.21`):** Do not let the 1,024-sample rolling cap truncate Timed plots or trigger full-history clones per UI refresh; keep `TransientState::time_seconds` as the single transient clock rather than subtracting a separate schedule clock.
- **File schema before new device families (`0.0.24`):** Avoid adding dozens of mutually-exclusive optional fields to a flat `Component` under `.crtm` v2; establish an extensible parameter schema and clear unsupported-feature errors before inductors, sinusoids, and semiconductors.
- **Explicit analysis mode and transient init (`0.0.25`–`0.0.26`):** Do not infer DC vs. Transient purely from component presence once reactive DC bias and DC-biased nonlinear circuits are needed, and do not silently change zero-start circuits to DC-op initialization.
- **Multi-step integrator state (`0.0.29`–`0.0.30`):** Trapezoidal requires prior current/derivative plus discontinuity handling; Gear 2 requires two prior steps and previous `dt` (including shortened final steps).
- **Symbolic/numeric split before sweeps and NR (`0.0.32`):** Separate topology and validation from numeric stamping before 100+ point AC sweeps (`0.0.35`) and multi-iteration Newton-Raphson solves (`0.0.36`).
- **Multi-terminal refactor before 3+ pin parts (`0.0.40`):** Replace hardcoded 1–2 terminal assumptions in `circuit.rs`, `canvas.rs`, `solver.rs`, and `Reading` before adding BJTs, MOSFETs, op-amps, gates, or transformers.
- **Topology and mixed-signal edges (`0.0.27`, `0.0.46`–`0.0.47`, `0.0.52`):** Add current-source/inductor cutset checks, voltage-source/capacitor step-impulse diagnostics, combinational feedback-cycle detection, isolated transformer secondary handling, and explicit rejection of mixed analog/digital nets until bridges are designed.

## Working principles

- Preserve existing `.crtm` compatibility and the electrical meaning of existing circuits.
- Keep circuit equations separate from numerical integration choices, and keep solver behavior in `cirtam-core` rather than duplicating it in the desktop UI.
- Give each component family or analysis a defined model, validation rules, persistence representation, diagnostics, and focused reference checks.
- Verify claimed behavior against simple known circuits before expanding scope.
- Treat roadmap entries as proposals; implement only the next agreed, reviewable step.

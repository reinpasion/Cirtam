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
| **0.0.15** | Plot one selected transient voltage trace alongside existing DC readings. |
| **0.0.16** | Add transient current traces and selection for relevant RC readings. |
| **0.0.17** | Connect the existing Live target speed and “As fast as possible” pacing choices to transient runs. |
| **0.0.18** | Verify Pause and Resume preserve transient solver and capacitor state. |
| **0.0.19** | Verify Stop starts a fresh transient run and Timed completion retains its results. |
| **0.0.20** | Bound Live transient plot history without dropping solver state. |
| **0.0.21** | Verify numerical timestep, execution pacing, and plot refresh remain independent in transient runs. |
| **0.0.22** | Set and verify the policy for editing circuit properties during Live runs; capacitance remains fixed unless explicitly agreed otherwise. |
| **0.0.23** | Add an RC example circuit and a focused end-to-end regression check. |
| **0.0.24** | Audit `.crtm` compatibility using saved files from the original 0.1 baseline. |
| **0.0.25** | Add a basic inductor model and its DC behavior. |
| **0.0.26** | Add Backward Euler inductor state and validate a simple RL response. |
| **0.0.27** | Validate a basic RLC response and damping behavior. |
| **0.0.28** | Add sinusoidal source definition and validation. |
| **0.0.29** | Add linear AC steady-state analysis for supported linear components. |
| **0.0.30** | Add a frequency sweep and magnitude/phase plots. |
| **0.0.31** | Add a diode model with documented assumptions and focused nonlinear solver checks. |
| **0.0.32** | Validate a basic rectifier circuit and expose its transient output. |
| **0.0.33** | Add an introductory BJT model and a small validated example. |
| **0.0.34** | Add an introductory MOSFET model and a small validated example. |
| **0.0.35** | Add an ideal op-amp model with documented operating limits. |
| **0.0.36** | Validate one basic op-amp feedback circuit. |
| **0.0.37** | Add digital logic levels and basic gates. |
| **0.0.38** | Add combinational logic composition and truth-table checks. |
| **0.0.39** | Add flip-flops and clock signals with discrete-event behavior defined separately from analog solving. |
| **0.0.40** | Add basic signal sources and filter response measurements. |
| **0.0.41** | Add introductory feedback and control response measurements. |
| **0.0.42** | Add AC power measurements for single-phase circuits. |
| **0.0.43** | Add balanced three-phase circuit fundamentals. |
| **0.0.44** | Add a basic transformer model and validate its ratio behavior. |
| **0.0.45** | Add one cross-area example combining already supported circuit families. |
| **0.0.46** | Improve usability and performance based on measured bottlenecks. |
| **0.0.47** | Run a broad regression and saved-file compatibility review across supported fundamentals. |
| **0.0.48** | Stabilize diagnostics, documentation, and packaging for the supported introductory scope. |
| **0.0.49** | Review whether the supported fundamentals are coherent and reliable enough to define a 1.0 scope. |

## Scope boundaries

The goal is broad introductory coverage, not deep specialization or a claim of professional-grade accuracy. Keep detailed RF and antenna design, semiconductor device physics, grid protection and stability, industrial automation, and full microcontroller firmware simulation outside the 1.0 promise unless separately scoped and validated.

The initial RC transient work uses fixed-step Backward Euler. The long-term plan is to replace it as the main transient method with Gear 2 and trapezoidal integration. Introduce and validate each method in a separate roadmap step before switching from Backward Euler. Choose the default method based on reference circuit results.

AC analysis is outside the initial RC transient scope. Generated simulation samples remain session state unless a clear user need justifies saving them.

## Working principles

- Preserve existing `.crtm` compatibility and the electrical meaning of existing circuits.
- Keep circuit equations separate from numerical integration choices, and keep solver behavior in `cirtam-core` rather than duplicating it in the desktop UI.
- Give each component family or analysis a defined model, validation rules, persistence representation, diagnostics, and focused reference checks.
- Verify claimed behavior against simple known circuits before expanding scope.
- Treat roadmap entries as proposals; implement only the next agreed, reviewable step.

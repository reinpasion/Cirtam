# Cirtam Architecture

This document records current implementation boundaries, data flow, and constraints for extending Cirtam. It is a map of the code, not a duplicate roadmap. The roadmap defines planned deliverables. Update this document when implementation changes ownership, data flow, persistence, or a lasting design decision.

## Workspace

```mermaid
flowchart LR
    UI[Desktop app] --> Run[Run worker]
    Run --> Core[cirtam-core]
    Core --> Model[Circuit model and validation]
    Core --> Topology[Electrical topology]
    Core --> Solver[DC operating point and fixed-step transient solve]
    Core --> Files[.crtm persistence]
    Run --> Results[Snapshots and trace history]
    Results --> UI
    Web[Future web placeholder]
```

- `apps/cirtam` is the native editor, interaction layer, rendering, file dialogs, simulation controls, and results presentation.
- `crates/cirtam-core` owns circuit data, topology, validation, electrical calculations, diagnostics, and circuit-file persistence.
- The `cirtam-inspect` binary exposes the same saved-circuit report through its CLI and a local MCP stdio server. It loads and solves with the core APIs.
- `apps/cirtam-i` is a placeholder for a possible web edition.

## Current run flow

The app validates run settings and starts a worker in `apps/cirtam/src/simulation.rs`. The worker owns a run-local circuit copy, advances the schedule, calls the appropriate core solver, and publishes snapshots. Timed runs finish at their end time. Live runs continue until stopped. Pause, resume, stop, and queued source edits are worker commands.

The toolbar, Simulation menu and settings share one session-only `AnalysisPreference`. The Simulation menu and settings also expose a session-only `TransientInitialization` selector (`Start at zero` by default, or `Start from DC operating point`) whenever `Transient` is selected or resolved through `Auto`. Switching analysis preserves the initialization choice. Successful New and Open reset `AnalysisPreference` to `Auto` and `TransientInitialization` to `Zero`. Circuit edits update the Auto preview while preserving manual choices. In `Editor::run`, the core resolves the preference once. Auto picks Transient for a capacitor, inductor, or step source and DC Operating Point otherwise. Manual choices pass through directly. The worker receives a concrete `AnalysisKind` and an already-initialized `TransientState` (for transient runs) that stay fixed through pause and resume.

The editor blocks analysis and initialization preference changes while Running or Paused. A change after Completed or Failed (via the toolbar or Simulation menu) clears the run, plots, simulation diagnostics and last solve timing, returning to Design. Reselecting the same preference leaves results intact. None of these choices changes the document, resistor samples or undo history. For transient runs, `Run::start` runs `TransientState::with_initialization` synchronously before spawning the worker thread; if DC initialization fails (for example, due to a floating DC node or singular circuit), `Run::start` rejects startup without launching a worker, leaving `Editor` in Design while surfacing the clickable diagnostics in the Diagnostics window, status notice, and canvas highlights until cleared by editing, Escape, or preference changes.

Timed and Live govern execution for either analysis. The default 1 ms timestep sets the DC sampling interval or the Backward Euler integration step. Transient uses one worker-owned state even for purely resistive circuits. The first transient reading follows the first step. A zero-duration Timed run produces no samples. Live supports target-speed and unpaced execution.

Only running or paused Live DC runs accept source edits. This includes manual DC on capacitor and inductor circuits. Live Transient rejects source edits even for purely resistive circuits.

### DC inspection

The desktop DC path and both `cirtam-inspect` interfaces use `solver::solve`. Capacitors contribute no DC conductance or current; a floating node after opening the branch produces a diagnostic. Ideal inductors (blank or explicit `0 Ω` winding resistance) act as exact zero-voltage MNA branches with measurable branch current and join ideal-branch loop checks, while non-ideal inductors include their internal series `winding_ohms` (`V(1) − V(2) − R_w · i = 0`). Step sources are rejected even when both endpoints match.

CLI and MCP reports identify `"analysis": "dc_operating_point"`. A failed DC solve returns `dc_readings: null` with diagnostics. Each successful reading includes signed `power_watts`. Current is positive from terminal 1 to 2 and voltage is the potential at 1 minus that at 2. Positive power means absorption and negative power means delivery. Ground has null current and power. For inductors, reports also include `stored_energy_joules` (`0.5 * L * i²`) and, when `winding_ohms` is configured (including explicit `0 Ω`), `winding_power_watts` (`i² * R_w`). Exceeding a configured resistor power rating or inductor `rated_amperes` emits a non-blocking serious diagnostic while preserving unclamped readings. If derived power, stored magnetic energy, or winding dissipation overflows `f64`, the report preserves finite voltage and current, returns `null` for the overflowing derived field(s), and identifies the component in a serious diagnostic.

### Run history and transient state

The worker keeps solver cadence independent from history retention and UI refresh. It may reuse a DC solution when the circuit has not changed, but every transient step is solved. The worker passes the configured timestep directly to `step_backward_euler` for non-final transient steps and calls `step_backward_euler_to` to solve the final Timed step at the exact end time. `TransientState::time_seconds` is the single transient clock. The worker uses committed time for samples and retention and the planned next time for pacing and solve failures. `Save results from` controls only which samples enter retained history; all steps from zero are integrated. Timed history keeps up to 4,096 samples from the save window; when full, the worker keeps every other sample, doubles the stride, and always keeps the final step, while Live history keeps the latest 1,024. The worker publishes snapshot metadata with incremental history appends through a mailbox, replacing the full history only when thinning compacts it (or when a stalled UI would otherwise accumulate more than one Live window), so refreshes do not clone full history. Transient runs show the **Transient samples** plot with direct sample-to-sample segments, while DC runs keep the DC operating-point stair-step plot. In `simulation_ui.rs`, `TraceSelection` picks a relevant default component for the active analysis (preferring **Current** for inductors and **Voltage** for capacitors in transient runs while preserving manual toggles on the same component), disables Current when Ground is selected, and shows a hover `(t, value)` readout snapped to the nearest retained sample. Latest readings, analysis labels, diagnostics, and retained history remain available. Samples and run-local edits belong to the run and do not mutate the saved editor document. The UI consumes snapshots and presents results through `simulation_ui.rs` and `app.rs`.

The core transient model in `crates/cirtam-core/src/transient.rs` defines the validated step duration, `TransientInitialization` (`Zero` default and `DcOperatingPoint`), and per-run state. A run starts at simulated time zero with capacitor voltages and inductor currents initialized either to `0 V` / `0 A` (`TransientState::initial` / `TransientInitialization::Zero`) or from a pre-switch DC operating-point solve at `t = 0⁻` (`TransientState::with_initialization`). During that pre-switch solve (`SolveMode::TransientPreSwitchDc` in `solver.rs`), capacitors act as open circuits (`0 A`), ideal inductors act as zero-voltage branches, non-ideal inductors include `winding_ohms`, `StepVoltage` sources evaluate at `initial_volts`, standalone DC (`solver::solve`) continues rejecting step sources, and each capacitor and inductor receives its signed terminal voltage or branch current. A successful pre-switch solve initializes reactive state only and does not carry non-fatal pre-switch diagnostics forward once stepping begins, consistent with Cirtam's latest-step diagnostic semantics. The state keys capacitor and inductor histories by the zero-based index in the run snapshot's `Circuit::components`, whose order stays fixed for the run, and retains any `t = 0` impulse warnings detected on step 1 across the rest of the run without duplication.

`TransientState::step_backward_euler` advances one step using the supplied step duration. It evaluates [step voltage sources](../spec/step-voltage-source.md) at the new time and uses the shared linear solver to stamp [capacitor Norton companion terms](../spec/capacitor.md) and [inductor branch-variable companion rows](../spec/inductor.md) (`V(1) − V(2) − (L/h + R_w) i[n+1] = −(L/h) i[n]`). Positive reactive current flows from terminal 1 to terminal 2. On the first step from `t = 0`, the solver also checks solvable topologies for incompatible initial conditions—current-source/inductor (`I-L`) cutsets and voltage-source/capacitor (`V-C`) loops—and records run-retained warnings noting that step-1 numerical peaks depend on the timestep. The step returns readings in component order (including inductor stored energy and configured winding dissipation) and commits the new time, capacitor voltages, and inductor currents atomically after the full solve produces finite readings. Repeated calls on the same run state use the committed histories from the previous successful step. A resistor power-rating or inductor rated-current violation is not a failed solve: the core returns the solved readings with a serious diagnostic at that component and commits the new state, and the desktop worker publishes the reading and diagnostic while continuing to completion. A failed step returns an error and leaves the run state intact; the desktop worker marks the run failed and reports the attempted time and diagnostics without recording a sample.

Current implementation limits relevant to upcoming milestones:

- `solve_linear` currently re-runs geometry validation, net construction, path checks, and dense `f64` matrix allocation on every step, and assumes 1- or 2-terminal components (`[usize; 2]` node pairs and scalar terminal voltage/current on `Reading`). Pure current-source-only inductive nodes hit `eliminate()`'s `1e-13` pivot threshold when effective resistance $L/h + R_w > 10^{13}\,\Omega$ and fail cleanly without corrupting state. Canvas geometry (`canvas.rs`) also assumes 1- or 2-terminal parts, while `wiring.rs` already iterates `Component::terminals()`.

## Module ownership

| Area | Owner | Responsibility |
|---|---|---|
| Editor state and user interaction | `apps/cirtam/src/app.rs` | Document lifecycle, standardized component Details editing, automatic component labeling, appearance visibility/reset controls, undo/redo, and display coordination |
| Circuit drawing | `apps/cirtam/src/canvas.rs` | Visual symbols, bold/regular rotation-aware captions, manual label/value dragging, hit-testing, and canvas interaction |
| Interactive connectivity edits | `apps/cirtam/src/wiring.rs` | Add, remove, connect, copy, and simplify geometry while preserving node identity |
| Run scheduling and lifecycle | `apps/cirtam/src/simulation.rs` | Timed/Live schedule, DC and transient dispatch, per-run transient state lifetime, worker commands, pacing, samples, snapshots, and run-local changes |
| Results presentation | `apps/cirtam/src/simulation_ui.rs` | Run controls and display of published results |
| Circuit model | `crates/cirtam-core/src/circuit.rs` | Serializable circuit elements, typed parameters, optional schematic `Appearance` metadata, geometry, and identities |
| Topology | `crates/cirtam-core/src/topology.rs` | Electrical connection interpretation and topology invariants |
| Analysis selection | `crates/cirtam-core/src/analysis.rs` | Preference resolution and automatic analysis rules |
| Linear solver | `crates/cirtam-core/src/solver.rs` | Shared DC and transient equations, solution values, impulse/rating diagnostics, and solver errors |
| Transient state | `crates/cirtam-core/src/transient.rs` | Fixed timestep, transient initialization modes, capacitor and inductor histories, companion terms, retained impulse warnings, and atomic step commit |
| Diagnostics | `crates/cirtam-core/src/diagnostics.rs` | Diagnostic data shared between core and UI |
| Persistence | `crates/cirtam-core/src/persistence.rs` | Encoding and decoding `.crtm` v3 circuit documents |

## Extension boundaries

- Keep electrical models and equations in the core. UI code may collect settings and format results, but must not calculate electrical behavior or duplicate solver diagnostics.
- Keep schematic `Appearance` metadata (label/value offsets and visibility flags) strictly separate from electrical topology and solver calculations: editing, hiding, dragging, or resetting text must never change connectivity, component parameters, or simulation results.
- Treat a circuit document, a run, and displayed trace history as different lifetimes. The document is editable and saved. A run owns its initial snapshot, evolving analysis state, and commands. Trace history is a bounded presentation record and must not be the source of solver state.
- Add analysis-specific state and calculations to the core. Keep scheduling, pacing, pause/resume, and plot retention in the app run layer. Connect each analysis through a defined core API instead of branching electrical rules throughout the UI.
- Keep zero-start (`TransientInitialization::Zero`) as the default transient initialization while supporting pre-switch `t = 0⁻` DC operating-point initialization (`StepVoltage` at `initial_volts`, capacitors open-circuited, inductors with zero-voltage or `winding_ohms` DC branches). Standalone DC (`solver::solve` and `cirtam-inspect`) continues to reject step sources.
- Keep circuit documents independent of numerical integration choices, and define initialization, step state, discontinuity handling, failure reporting, and reference checks before exposing a new method. Note that Trapezoidal and Gear 2 require extending per-run transient state beyond a single prior voltage/current (prior derivatives, multi-step history, and previous step durations).
- Accumulate transient measurements (peaks, overshoot, rise time, settling time, and latched overload summaries) online across every solved step in the runner or core—never from thinned `Snapshot::history`.
- Separate validation, topology, and symbolic matrix structure from numeric stamping before adding multi-point AC sweeps or nonlinear Newton-Raphson iterations.
- Generalize component terminal geometry (`circuit.rs`, `canvas.rs`), solver terminal indexing, and `Reading` from 1–2 terminals to N-terminal components before adding 3+ pin devices (op-amps, BJTs, MOSFETs, logic gates, or transformers).
- Components store shared geometry, optional `Appearance`, and a tagged `ComponentParams` enum. Derive `Kind` from the parameters. Direct Serde serialization writes v3 documents with mandatory connections and strict field validation. Update the format specification and version policy when changing the schema.
- Preserve geometry and electrical connectivity as distinct concepts. Crossings connect only when represented by topology. Wiring edits must preserve core identity and geometry invariants. Expand topology diagnostics alongside new device physics, including future SPST switching transitions and isolated transformer secondaries.
- Keep AC and discrete-event behavior as separate analysis concerns with explicitly defined interfaces. Do not imply either is supported until implemented and checked. When discrete-event digital logic arrives, require explicit bridges on mixed analog/digital nets and detect combinational feedback cycles.
- Keep `cirtam-inspect` (CLI and MCP) documented against the analyses it supports. If `apps/cirtam-i` is built later, prefer sharing `.crtm` rather than splitting into a separate `.crtmi` format unless web-only requirements justify it.

## Constraints and decisions

- Circuit-file data is distinct from transient run state and generated samples. Persist simulation output only when a concrete user need requires a documented format and compatibility policy.
- Transient state belongs to a run and is never part of a circuit document. Currently it stores simulated time, per-capacitor voltages, per-inductor currents, and run-retained `t = 0` impulse warnings for fixed-step Backward Euler (initialized at `t = 0` either to zero or from the `t = 0⁻` DC operating point); supporting Trapezoidal or Gear 2 will extend run-local state with prior derivatives or multi-step history and previous step durations.
- Run-local source edits apply only within that run. Editing during Live must not silently modify the saved circuit.
- Numerical timestep, wall-clock pacing, and UI refresh rate are independent controls.
- Validate solver behavior against reference circuits and known results. A successful build alone does not establish electrical correctness.

When a roadmap step changes these boundaries, update the relevant table, flow, or constraint and link to the focused specification. Avoid copying roadmap entries here.

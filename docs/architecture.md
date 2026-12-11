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
- The `cirtam-inspect` binary exposes the same saved-circuit report through its CLI and a local MCP stdio server. It loads, converts, and solves with the core APIs.
- `apps/cirtam-i` is a placeholder for a possible web edition.

## Current run flow

The app validates run settings and starts a worker in `apps/cirtam/src/simulation.rs`. The worker owns a run-local circuit copy, advances the schedule, calls the appropriate core solver, and publishes snapshots. Timed runs finish at their end time. Live runs continue until stopped. Pause, resume, stop, and queued source edits are worker commands.

DC-only Timed runs keep the existing DC operating-point path. A Timed run whose circuit contains a capacitor or step voltage source creates one core transient state in the worker and reuses it for every integration step. The first transient reading is published after the first step, never at `t = 0`. A zero end time completes without a solved sample. Live runs remain DC-only and reject transient circuits with a message directing users to Timed mode, while DC-only solves (including `cirtam-inspect`) report a serious component diagnostic pointing to Timed mode in the desktop app.

The worker keeps solver cadence independent from history retention and UI refresh. It may reuse a DC solution when the circuit has not changed, but every transient step is solved. The configured timestep is shortened for the final step to land exactly on the end time, and that actual duration is passed to the core. `Save results from` controls only which samples enter retained history; all steps from zero are integrated. Timed history keeps up to 4,096 samples from the save window; when full, the worker keeps every other sample, doubles the stride, and always keeps the final step, while Live history keeps the latest 1,024. The worker publishes snapshot metadata with incremental history appends through a mailbox, replacing the full history only when thinning compacts it (or when a stalled UI would otherwise accumulate more than one Live window), so refreshes do not clone full history. Transient runs show the **Transient samples** plot with direct sample-to-sample segments, while DC runs keep the DC operating-point stair-step plot. In `simulation_ui.rs`, `TraceSelection` picks a relevant default component for the active analysis, disables Current when Ground is selected, and shows a hover `(t, value)` readout snapped to the nearest retained sample. Latest readings, analysis labels, diagnostics, and retained history remain available. Samples and run-local edits belong to the run and do not mutate the saved editor document. The UI consumes snapshots and presents results through `simulation_ui.rs` and `app.rs`.

The core transient model in `crates/cirtam-core/src/transient.rs` defines the validated fixed timestep and per-run state. A run starts at simulated time zero with 0 V across each capacitor. The state keys capacitor history by the zero-based index in the run snapshot's `Circuit::components`, whose order stays fixed for the run.

`TransientState::step_backward_euler` advances one step using the supplied step duration. It evaluates [step voltage sources](../spec/step-voltage-source.md) at the new time and uses the shared linear solver to apply the [capacitor companion terms](../spec/capacitor.md) to the previous voltages. Positive capacitor current flows from terminal 1 to terminal 2. The step returns readings in component order and commits the new time and all terminal 1 minus terminal 2 capacitor voltages together after the full solve produces finite readings. Repeated calls on the same run state use the committed voltages from the previous successful step. A resistor power-rating violation is not a failed solve: the core returns the solved readings with a serious diagnostic at that resistor and commits the new state, and the desktop worker publishes the reading and diagnostic while continuing to completion. A failed step returns an error and leaves the run state intact; the desktop worker marks the run failed and reports the attempted time and diagnostics without recording a sample.

Current implementation limits relevant to upcoming milestones:

- The worker currently derives each step duration by subtracting `state.time_seconds` from its own `Schedule::time` (`step * timestep`) and records `Schedule::time` on published samples. Before enabling [Live transient RC runs](roadmap.md#1-live-transient-rc-runs), pass the fixed timestep directly on non-final steps and treat `TransientState::time_seconds` as the single transient clock.
- `Run::can_edit_sources()` and `Run::queue_source()` accept DC source edits for any `Mode::Live` run, while `Runner::Transient` clears `run.edits`. Live transient runs will explicitly block all Live source edits until live transient editing is separately scoped.
- `solve_linear` currently re-runs geometry validation, net construction, path checks, and dense `f64` matrix allocation on every step, and assumes 1- or 2-terminal components (`[usize; 2]` node pairs and scalar `Reading { voltage, current }`). Canvas geometry (`canvas.rs`) also assumes 1- or 2-terminal parts, while `wiring.rs` already iterates `Component::terminals()`.

## Module ownership

| Area | Owner | Responsibility |
|---|---|---|
| Editor state and user interaction | `apps/cirtam/src/app.rs` | Document lifecycle, editing state, controls, and display coordination |
| Circuit drawing | `apps/cirtam/src/canvas.rs` | Visual representation and canvas interaction |
| Interactive connectivity edits | `apps/cirtam/src/wiring.rs` | Add, remove, connect, copy, and simplify geometry while preserving node identity |
| Run scheduling and lifecycle | `apps/cirtam/src/simulation.rs` | Timed/Live schedule, DC and transient dispatch, per-run transient state lifetime, worker commands, pacing, samples, snapshots, and run-local changes |
| Results presentation | `apps/cirtam/src/simulation_ui.rs` | Run controls and display of published results |
| Circuit model | `crates/cirtam-core/src/circuit.rs` | Serializable circuit elements, values, geometry, and identities |
| Topology | `crates/cirtam-core/src/topology.rs` | Electrical connection interpretation and topology invariants |
| Linear solver | `crates/cirtam-core/src/solver.rs` | Shared DC and transient equations, solution values, and solver diagnostics |
| Transient state | `crates/cirtam-core/src/transient.rs` | Fixed timestep, capacitor history and companion terms, and repeated step solve and commit |
| Diagnostics | `crates/cirtam-core/src/diagnostics.rs` | Diagnostic data shared between core and UI |
| Persistence | `crates/cirtam-core/src/persistence.rs` | Encoding and decoding circuit documents |

## Extension boundaries

- Keep electrical models and equations in the core. UI code may collect settings and format results, but must not calculate electrical behavior or duplicate solver diagnostics.
- Treat a circuit document, a run, and displayed trace history as different lifetimes. The document is editable and saved. A run owns its initial snapshot, evolving analysis state, and commands. Trace history is a bounded presentation record and must not be the source of solver state.
- Add analysis-specific state and calculations to the core. Keep scheduling, pacing, pause/resume, and plot retention in the app run layer. Connect each analysis through a defined core API instead of branching electrical rules throughout the UI.
- Replace implicit component-driven analysis routing with explicit analysis selection (`DC operating point`, `Transient`, and later `AC steady-state / sweep`) before enabling reactive DC solves or frequency-domain analysis (see [roadmap](roadmap.md#3-explicit-analysis-mode-and-transient-initialization)). Keep transient initialization (`zero state` vs. `DC operating point`) explicit so existing zero-start circuits keep their electrical meaning, and evaluate `StepVoltage` at `V_initial` during `t = 0⁻` DC-op initialization.
- Keep circuit documents independent of numerical integration choices, and define initialization, step state, discontinuity handling, failure reporting, and reference checks before exposing a new method. Note that Trapezoidal and Gear 2 require extending per-run transient state beyond a single prior voltage (prior current/derivative, multi-step history, and previous step durations).
- Accumulate transient measurements (peaks, overshoot, rise time, settling time) online across every solved step in the runner or core—never from thinned `Snapshot::history`.
- Separate validation, topology, and symbolic matrix structure from numeric stamping before adding multi-point AC sweeps or post-`0.1.0` nonlinear Newton-Raphson iterations.
- Generalize component terminal geometry (`circuit.rs`, `canvas.rs`), solver terminal indexing, and `Reading` from 1–2 terminals to N-terminal components before adding post-`0.1.0` 3+ pin devices (op-amps, BJTs, MOSFETs, logic gates, or transformers).
- Add persistent component fields through a versioned `.crtm` format. Do not accumulate unbounded mutually-exclusive optional fields on a flat `Component` under `.crtm` v2; introduce an extensible parameter schema and clear unsupported-feature errors before adding new device families. Update `spec/save-formats.md`, defaults, migrations, and compatibility checks with the implementation.
- Preserve geometry and electrical connectivity as distinct concepts. Crossings connect only when represented by topology. Wiring edits must preserve core identity and geometry invariants. Expand topology diagnostics alongside new device physics (e.g., current-source/inductor cutsets, and post-`0.1.0` isolated transformer secondaries).
- Keep AC and discrete-event behavior as separate analysis concerns with explicitly defined interfaces. Do not imply either is supported until implemented and checked. When post-`0.1.0` discrete-event digital logic arrives, enforce explicit boundaries on mixed analog/digital nets and detect combinational feedback cycles rather than letting analog and digital parts silently share an unbridged netlist.
- Keep `cirtam-inspect` (CLI and MCP) documented against the analyses it supports. If `apps/cirtam-i` is built later, prefer sharing `.crtm` rather than splitting into a separate `.crtmi` format unless web-only requirements justify it.

## Constraints and decisions

- Circuit-file data is distinct from transient run state and generated samples. Persist simulation output only when a concrete user need requires a documented format and compatibility policy.
- Transient state belongs to a run and is never part of a circuit document. Currently it stores simulated time and per-capacitor voltages for fixed-step Backward Euler (`t = 0`, 0 V initial state); supporting Trapezoidal or Gear 2 will extend run-local state with prior current/derivative or multi-step history and previous step durations.
- Run-local source edits apply only within that run. Editing during Live must not silently modify the saved circuit.
- Numerical timestep, wall-clock pacing, and UI refresh rate are independent controls.
- Validate solver behavior against reference circuits and known results. A successful build alone does not establish electrical correctness.

When a roadmap step changes these boundaries, update the relevant table, flow, or constraint and link to the focused specification. Avoid copying roadmap entries here.

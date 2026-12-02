# Cirtam Architecture

This document records current implementation boundaries, data flow, and constraints for extending Cirtam. It is a map of the code, not a duplicate roadmap. The roadmap defines planned deliverables. Update this document when implementation changes ownership, data flow, persistence, or a lasting design decision.

## Workspace

```mermaid
flowchart LR
    UI[Desktop app] --> Run[Run worker]
    Run --> Core[cirtam-core]
    Core --> Model[Circuit model and validation]
    Core --> Topology[Electrical topology]
    Core --> Solver[DC operating point and single transient step]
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

The app validates run settings and starts a worker in `apps/cirtam/src/simulation.rs`. The worker owns a run-local circuit copy, advances the schedule, calls the core DC solver, and publishes snapshots. Timed runs finish at their end time. Live runs continue until stopped. Pause, resume, stop, and queued source edits are worker commands.

The worker keeps solver cadence independent from plot retention and UI refresh. It may reuse a solution when the circuit has not changed. Samples and run-local edits belong to the run and do not mutate the saved editor document. The UI consumes snapshots and presents results through `simulation_ui.rs` and `app.rs`.

The core transient model in `crates/cirtam-core/src/transient.rs` defines the validated fixed timestep and per-run state. A run starts at simulated time zero with 0 V across each capacitor. The state keys capacitor history by the zero-based index in the run snapshot's `Circuit::components`, whose order stays fixed for the run. Desktop Timed and Live runs sample DC operating points and report unsupported-analysis diagnostics for circuits containing capacitors or step voltage sources.

`TransientState::step_backward_euler` advances one fixed timestep. It evaluates [step voltage sources](../spec/step-voltage-source.md) at the new time and uses the shared linear solver to apply the [capacitor companion terms](../spec/capacitor.md) to the previous voltages. Positive capacitor current flows from terminal 1 to terminal 2. The step returns readings in component order and commits the new time and all terminal 1 minus terminal 2 capacitor voltages together after the full solve produces finite readings. Repeated calls on the same run state use the committed voltages from the previous successful step. A failed step leaves the run state intact.

## Module ownership

| Area | Owner | Responsibility |
|---|---|---|
| Editor state and user interaction | `apps/cirtam/src/app.rs` | Document lifecycle, editing state, controls, and display coordination |
| Circuit drawing | `apps/cirtam/src/canvas.rs` | Visual representation and canvas interaction |
| Interactive connectivity edits | `apps/cirtam/src/wiring.rs` | Add, remove, connect, copy, and simplify geometry while preserving node identity |
| Run scheduling and lifecycle | `apps/cirtam/src/simulation.rs` | Timed/Live schedule, worker commands, pacing, samples, snapshots, and run-local changes |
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
- Keep integration method choices independent from component equations where practical. Define initialization, step state, failure reporting, and expected reference behavior before exposing a new analysis in the UI.
- Add persistent component fields through the versioned `.crtm` format. Update `spec/save-formats.md`, defaults, migrations, and compatibility checks with the implementation.
- Preserve geometry and electrical connectivity as distinct concepts. Crossings connect only when represented by topology. Wiring edits must preserve core identity and geometry invariants.
- Keep AC and discrete-event behavior as separate analysis concerns with explicitly defined interfaces if introduced. Do not imply either is supported until implemented and checked.

## Constraints and decisions

- Circuit-file data is distinct from transient run state and generated samples. Persist simulation output only when a concrete user need requires a documented format and compatibility policy.
- Transient state belongs to a run and is never part of a circuit document. A run starts at simulated time zero with a validated timestep; the integration method is not stored in that state.
- Run-local source edits apply only within that run. Editing during Live must not silently modify the saved circuit.
- Numerical timestep, wall-clock pacing, and UI refresh rate are independent controls.
- Validate solver behavior against reference circuits and known results. A successful build alone does not establish electrical correctness.

When a roadmap step changes these boundaries, update the relevant table, flow, or constraint and link to the focused specification. Avoid copying roadmap entries here.

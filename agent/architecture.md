# Cirtam Architecture

This document describes the current Cirtam 0.1 implementation and records possible future directions. Future directions are proposals, not commitments.

## Current architecture (0.1)

Cirtam is a Rust workspace with a native desktop editor, a reusable circuit and solver library, and a placeholder crate for a future web edition.

```mermaid
flowchart TD
    UI["Desktop app: editor and results"] --> Wiring["Desktop wiring edits"]
    Wiring --> Core["cirtam-core"]
    Core --> Model["Circuit model and validation"]
    Core --> Topology["Electrical topology"]
    Core --> Solver["DC operating-point solver"]
    Core --> Files[".crtm persistence"]
    Placeholder["cirtam-i: web placeholder"]
```

The desktop app in `apps/cirtam` owns the user interface, input handling, drawing, and presentation of results. Its `wiring.rs` module performs interactive connection edits. The core crate in `crates/cirtam-core` owns the circuit data, topology representation and validation, solver, diagnostics, and persistence.

Wiring edits may be initiated in the desktop app, but they must preserve the core’s topology and geometry invariants. The UI must not implement or duplicate electrical solver rules.

The DC solver currently runs synchronously from the desktop app. Background solving and parallel parameter sweeps are possible future options if the product needs them; there is no current single-core or multicore requirement.

## Current capabilities

- `cirtam`: native desktop editor and results UI.
- `cirtam-core`: circuit model, explicit connectivity, validation, DC operating-point solver, diagnostics, and `.crtm` persistence.
- `cirtam-i`: placeholder reserved for a future web edition.

The current analysis is linear DC operating point. Supported parts include resistors, independent DC voltage and current sources, ground, and ideal voltmeters and ammeters.

## Possible future directions

These are options to evaluate against actual requirements:

- Move long-running solves to a background task so the editor stays responsive.
- Add parallel execution for independent parameter sweeps.
- Add analyses and components only after their electrical behavior, saved representation, and validation rules are defined.

Future work should preserve the boundary between UI interactions and core electrical behavior.

# Cirtam

Cirtam is a circuit simulator built to expand gradually from fundamental circuits toward topics in electrical, electronics, and computer engineering. It currently provides a graphical editor and linear DC operating-point solver for basic circuits. Cirtam aims to run well on modest hardware, with broader professional use cases as a long-term goal.

## Limitations

- Supports linear DC operating-point analysis only.
- Supports resistors, independent DC voltage and current sources, ground, and ideal voltmeters and ammeters.
- Solving is limited to 512 components and 2,048 wire segments.
- Capacitors can be placed, wired, edited, saved, and reopened in `.crtm` files. Simulation is planned for a later release.
- Step voltage sources can be placed, wired, edited, saved, and reopened, with initial voltage, final voltage, and transition time. Running one reports that transient analysis is not yet available.
- The core has a transient-analysis foundation with a validated fixed timestep and run state starting at simulated time zero. The desktop app still samples DC operating points only.
- Timed and Live runs sample DC operating points. The readings stay steady until an accepted Live source edit changes the operating point.

## Set-up

Install a stable Rust toolchain, then open a terminal in the project folder and run:

```sh
cargo run --locked -p cirtam
```

To run the automated checks:

```sh
cargo test --locked
```

Use **Open** to load a circuit from `examples/`. Select **Run** or press **Space** to start sampling DC operating points on a background worker.

- **Timed** samples from zero to the end time without pacing. **Save results from** controls plot retention. The final step is shorter when needed to sample exactly at the end time.
- **Live** uses the same timestep with a target number of simulated seconds per real second. **As fast as possible** removes the pacing wait.
- **Pause** waits for the current step to finish. **Run** resumes at the next step. **Stop** returns to the design and discards the run. Timed completion keeps the final reading and up to 1,024 recent retained samples available until Stop.
- During Live, open the details for an independent DC source to queue a run-local value for the next step. A paused edit takes effect on Resume. The saved circuit keeps its original value.

## Project folder explanation

| Folder or file | Purpose |
|---|---|
| `apps/cirtam/` | Native desktop application: interface, drawing, input, and results display |
| `apps/cirtam-i/` | Placeholder crate for a possible future web edition |
| `crates/cirtam-core/` | Circuit model, topology, validation, solver, diagnostics, and `.crtm` persistence |
| `examples/` | Example circuit files |
| `spec/` | Specifications, including the `.crtm` save format |
| `docs/` | Project documentation |
| [`docs/architecture.md`](docs/architecture.md) | Workspace architecture and module responsibilities |
| [`docs/version.md`](docs/version.md) | Version history |
| `Cargo.toml` | Rust workspace configuration |

## Version

*0.0.8 — Transient-analysis foundation* adds core transient configuration and per-run state. A run starts at simulated time zero with a validated fixed timestep, kept separate from the saved circuit and `.crtm` files. Capacitor state, Backward Euler integration, and desktop transient runs are planned for future releases.

See the [version history](docs/version.md) for previous updates.

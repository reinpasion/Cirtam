# Cirtam

Cirtam is a circuit simulator built to expand gradually from fundamental circuits toward topics in electrical, electronics, and computer engineering. It currently provides a graphical editor and linear DC operating-point solver for basic circuits. Cirtam aims to run well on modest hardware, with broader professional use cases as a long-term goal.

## Limitations

- Desktop Timed runs solve linear DC operating points for DC-only circuits and use fixed-step Backward Euler when a circuit contains a capacitor or step voltage source. Live runs remain limited to DC operating points.
- Solving is limited to 512 components and 2,048 wire segments.
- Capacitors and step voltage sources can be placed, wired, edited, saved, reopened, and simulated in Timed runs. Live runs report that transient analysis requires Timed mode, and DC-only requests (including `cirtam-inspect`) direct users to Timed mode in the desktop app.
- A new Timed transient run starts at 0 seconds with 0 V capacitor history, and each successful step reuses the committed capacitor voltages and advances time by the actual step duration. Reference-circuit accuracy improves from 10 ms to 1 ms and 0.1 ms steps, and numerical failures leave the run state unchanged with a serious diagnostic.
- Timed transient runs publish their first reading after the first integration step. `Save results from` controls retained history only; every step from zero is still integrated. The DC plot stays hidden during transient runs; transient voltage plotting (0.0.15), transient current plotting (0.0.16), and Live transient runs (0.0.17) are planned for later releases.
- Live runs sample DC operating points. The readings stay steady until an accepted Live source edit changes the operating point.

## Set-up

Install a stable Rust toolchain, then open a terminal in the project folder and run:

```sh
cargo run --locked -p cirtam
```

To run the automated checks:

```sh
cargo test --locked
```

## Inspect a saved circuit

```sh
cargo run --locked -p cirtam-core --bin cirtam-inspect -- examples/divider.crtm
```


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

*0.0.13 — Timed transient runs* connects the existing Timed controls to the Backward Euler solver for circuits containing a capacitor or step voltage source. A 1 kΩ, 10 µF RC reference circuit with a 1 ms timestep and 2.5 ms end time samples at 1, 2, and 2.5 ms using 1, 1, and 0.5 ms steps; the final capacitor voltage is 2.129083 V. With **Save results from** at 1.5 ms, retained history starts at the 2 ms sample while the final reading matches the run that retained every sample. Zero end time completes without a sample, failed steps publish diagnostics and their attempted time, DC-only Timed runs keep the DC path, Live runs remain DC-only, DC-only diagnostics (including `cirtam-inspect`) point to Timed mode, and the DC plot stays hidden during transient runs until transient plotting arrives in 0.0.15–0.0.16.

See the [version history](docs/version.md) for previous updates.

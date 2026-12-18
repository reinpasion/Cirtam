# Cirtam

Cirtam is a circuit simulator built to expand gradually from fundamental circuits toward topics in electrical, electronics, and computer engineering. It provides a graphical editor, a linear DC operating-point solver, and fixed-step Backward Euler transient analysis in desktop Timed and Live runs. Cirtam aims to run well on modest hardware, with broader professional use cases as a long-term goal.

Circuit files use the explicit topology and typed component parameters of [`.crtm` v3](spec/save-formats.md). Versions 1 and 2 are no longer supported.

## Limitations

- Timed and Live runs select transient analysis when the circuit contains a capacitor or step voltage source. DC-only requests, including `cirtam-inspect`, direct users with those circuits to the desktop app.
- Solving is limited to 512 components and 2,048 wire segments.
- Transient runs start with 0 V across each capacitor and publish their first reading after the first integration step. The default timestep is 1 ms. The **Transient samples** plot supports hover inspection of retained readings. [Saved RC reference circuit](examples/rc-charge.crtm)
- Timed history thins to at most 4,096 samples. **Save results from** controls retention while the solver integrates every step from time zero. Live history keeps the latest 1,024 samples.
- Editing source values during a run is available only in Live DC runs. Live transient runs support a target speed or **As fast as possible**.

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
| [`docs/roadmap.md`](docs/roadmap.md) | Incremental milestones, scope boundaries, and design gates |
| [`docs/transient-benchmark.md`](docs/transient-benchmark.md) | Transient solver latency measurements and optimization notes |
| [`docs/version.md`](docs/version.md) | Version history |
| `Cargo.toml` | Rust workspace configuration |

## Version

**0.0.19**

See the [version history](docs/version.md) for previous updates.

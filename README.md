# Cirtam

Cirtam is a circuit simulator built to expand gradually from fundamental circuits toward topics in electrical, electronics, and computer engineering. It currently provides a graphical editor, a linear DC operating-point solver, and fixed-step Backward Euler transient solving in Timed mode for basic circuits. Cirtam aims to run well on modest hardware, with broader professional use cases as a long-term goal.

## Limitations

- Desktop Timed runs solve linear DC operating points for DC-only circuits and use fixed-step Backward Euler when a circuit contains a capacitor or step voltage source. Live runs remain limited to DC operating points.
- Solving is limited to 512 components and 2,048 wire segments.
- Capacitors and step voltage sources can be placed, wired, edited, saved, reopened, and simulated in Timed runs. Live runs report that transient analysis requires Timed mode, and DC-only requests (including `cirtam-inspect`) direct users to Timed mode in the desktop app.
- A new Timed transient run starts at 0 seconds with 0 V capacitor history, and each successful step reuses the committed capacitor voltages and advances time by the actual step duration. Reference-circuit accuracy improves from 10 ms to 1 ms and 0.1 ms steps, and numerical failures leave the run state unchanged with a serious diagnostic.
- Timed transient runs publish their first reading after the first integration step. `Save results from` controls retained history only; every step from zero is still integrated. Transient runs show the **Transient samples** plot using direct sample-to-sample segments, while DC runs keep the **DC operating-point samples** plot. Timed history keeps up to 4,096 samples by thinning. Default trace selection prefers relevant components, disables Current on ground references, and supports hover `(t, value)` sample inspection; [examples/rc-charge.crtm](examples/rc-charge.crtm) provides a saved reference RC circuit. Live transient runs are planned next (see [docs/roadmap.md](docs/roadmap.md)).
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
| [`docs/roadmap.md`](docs/roadmap.md) | Incremental milestones, scope boundaries, and design gates |
| [`docs/transient-benchmark.md`](docs/transient-benchmark.md) | Transient solver latency measurements and optimization notes |
| [`docs/version.md`](docs/version.md) | Version history |
| `Cargo.toml` | Rust workspace configuration |

## Version

**0.0.17**

See the [version history](docs/version.md) for previous updates.

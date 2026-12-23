# Cirtam

Cirtam is a circuit simulator built to expand gradually from fundamental circuits toward topics in electrical, electronics, and computer engineering. It provides a graphical editor, a linear DC operating-point solver, and fixed-step Backward Euler transient analysis in desktop Timed and Live runs. Cirtam aims to run well on modest hardware, with broader professional use cases as a long-term goal.

Circuit files use the explicit topology and typed component parameters of [`.crtm` v3](spec/save-formats.md). Versions 1 and 2 are no longer supported.

## Choosing an analysis

Use the toolbar, Simulation menu, or Simulation settings. **Auto** selects **Transient** for circuits with a capacitor or step voltage source and **DC Operating Point** otherwise. Choose either analysis manually to override Auto. **Timed** and **Live** control how the run proceeds with either analysis.

Try [RC charging](examples/rc-charge.crtm) in Auto to see the capacitor charge. For a DC comparison, replace the step source with a constant 10 V supply and select **DC Operating Point**. The charged capacitor reads 10 V, 0 A and 0 W. Selecting **Transient** with that same supply starts the capacitor at 0 V by default, or holds steady state at 10 V when **Initialization** is set to **Start from DC operating point** in the Simulation menu or Simulation settings.

## Limitations

- DC treats capacitors as open circuits. A node left without a determined voltage triggers a floating-node diagnostic. Step voltage sources require transient analysis.
- Solving is limited to 512 components and 2,048 wire segments.
- Transient runs default to **Start at zero** (0 V across each capacitor) and also support **Start from DC operating point** (pre-switch `t = 0⁻` DC solve with capacitors open-circuited and step sources at their initial voltage). Runs publish their first reading after the first integration step. The default timestep is 1 ms. The **Transient samples** plot supports hover inspection of retained readings. [Saved RC reference circuit](examples/rc-charge.crtm)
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

The CLI and local MCP server (`cirtam-inspect --mcp`) support DC operating points only. Both return `"analysis": "dc_operating_point"` and signed `power_watts` for each reading. See the [report conventions](docs/architecture.md#dc-inspection).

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

**0.0.21**

See the [version history](docs/version.md) for previous updates.

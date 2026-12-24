# Cirtam

Cirtam is a circuit simulator built to expand gradually from fundamental circuits toward topics in electrical, electronics, and computer engineering. It provides a graphical editor, a linear DC operating-point solver, and fixed-step Backward Euler transient analysis in desktop Timed and Live runs. Cirtam aims to run well on modest hardware, with broader professional use cases as a long-term goal.

Circuit files use the explicit topology, typed component parameters, and optional schematic appearance metadata of [`.crtm` v3](spec/save-formats.md). Versions 1 and 2 are no longer supported, and older builds cannot open v3 files that contain newer component kinds (`Inductor`) or `appearance` fields.

## Choosing an analysis and editing circuits

Use the toolbar, Simulation menu, or Simulation settings. **Auto** selects **Transient** for circuits with a capacitor, inductor, or step voltage source and **DC Operating Point** otherwise. Choose either analysis manually to override Auto. **Timed** and **Live** control how the run proceeds with either analysis.

Inductors follow Cirtam's configurable modeling approach ([spec/inductor.md](spec/inductor.md)): leave optional **Additional properties** blank for an ideal lossless inductor, or set **Winding resistance** (preserving explicit `0 Ω`) to model internal series heating and **Rated current** to enable non-blocking overcurrent diagnostics without clamping current. Details panels across all component families use standardized property names, SI formatting, and tooltips. Newly placed components receive automatic bold labels (`R1`, `C1`, `L1`, `V1`, `I1`, `VM1`, `A1`) with rotation-aware value placement; labels and values can be dragged independently on the canvas, hidden, or reset under **Appearance** without affecting electrical behavior.

## Bundled example circuits

| Example | Description | Recommended desktop settings |
|---|---|---|
| [Voltage divider](examples/divider.crtm) | DC resistive divider with ideal ammeter and voltmeter | `Auto` (DC Operating Point) |
| [Current-driven load](examples/current-load.crtm) | Independent DC current source with resistive load | `Auto` (DC Operating Point) |
| [RC charging](examples/rc-charge.crtm) | `0 → 10 V` step, `1 kΩ`, `10 µF` ($\tau = 10\,\text{ms}$) | `Auto`, `Start at zero`, `Timed`, `1 ms` timestep, `100 ms` end |
| [RL charging](examples/rl-charge.crtm) | `0 → 10 V` step, `100 Ω`, `1 H`, `A1`, `VM1` ($\tau = 10\,\text{ms}$, steady state `100 mA`, `5 mJ`) | `Auto`, `Start at zero`, `Timed`, `1 ms` timestep, `100 ms` end |
| [Series RLC](examples/rlc-series.crtm) | `0 → 10 V` step, `100 Ω`, `1 H`, `100 µF`, `A1`, `VM1` ($\omega_0 = 100\,\text{rad/s}$, $\zeta = 0.5$) | `Auto`, `Start at zero`, `Timed`, `1 ms` timestep, `200 ms` end (try `0.1 ms` to reduce Backward Euler damping) |

For a DC steady-state comparison on RC or RL examples, replace the step source with a constant 10 V DC supply and select **DC Operating Point** (or **Transient** with **Start from DC operating point**).

## Limitations

- DC treats capacitors as open circuits and ideal inductors as zero-voltage branches (joining ideal-branch loop checks). Floating nodes, ideal DC loops, and standalone DC step voltage sources report diagnostics.
- Solving is limited to 512 components and 2,048 wire segments.
- Transient runs use fixed-step Backward Euler, which introduces artificial numerical damping on oscillatory circuits; `examples/rlc-series.crtm` demonstrates mixed RLC simulation, while accurate RLC damping characterization awaits Trapezoidal/Gear 2 integration.
- Transient runs default to **Start at zero** (`0 V` across capacitors, `0 A` through inductors) and also support **Start from DC operating point** (pre-switch `t = 0⁻` DC solve with step sources at `initial_volts`). Incompatible `t = 0` `I-L` cutsets or `V-C` loops emit a run-retained warning because step-1 numerical peaks depend on timestep.
- Runs publish their first reading after the first integration step (default timestep `1 ms`). The **Transient samples** plot defaults inductors to **Current** and capacitors to **Voltage**, and supports hover inspection of retained readings.
- Timed history thins to at most 4,096 samples while integrating every step from time zero. Live history keeps the latest 1,024 samples.
- Live source editing is available only in Live DC runs. Live transient runs support a target speed or **As fast as possible**.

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

The CLI and local MCP server (`cirtam-inspect --mcp`) support DC operating points only. Both return `"analysis": "dc_operating_point"`, signed `power_watts`, and for inductors `stored_energy_joules` plus optional `winding_power_watts`. See the [report conventions](docs/architecture.md#dc-inspection).

## Project folder explanation

| Folder or file | Purpose |
|---|---|
| `apps/cirtam/` | Native desktop application: interface, drawing, input, and results display |
| `apps/cirtam-i/` | Placeholder crate for a possible future web edition |
| `crates/cirtam-core/` | Circuit model, topology, validation, solver, diagnostics, and `.crtm` persistence |
| `examples/` | Bundled `.crtm` v3 example circuit files |
| `spec/` | Electrical, editor, and `.crtm` format specifications |
| `docs/` | Project documentation |
| [`docs/architecture.md`](docs/architecture.md) | Workspace architecture and module responsibilities |
| [`docs/roadmap.md`](docs/roadmap.md) | Incremental milestones, scope boundaries, and design gates |
| [`docs/transient-benchmark.md`](docs/transient-benchmark.md) | Transient solver latency measurements and optimization notes |
| [`docs/version.md`](docs/version.md) | Version history |
| `Cargo.toml` | Rust workspace configuration |

## Version

**0.0.22**

See the [version history](docs/version.md) for previous updates.

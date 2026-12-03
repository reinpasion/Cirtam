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

The JSON report shows the original document format version, wire segment
counts before and after the editor's legacy conversion, electrical nets,
diagnostics, and DC readings. Each net lists its node IDs, component
terminals, and wire indices. Crossings follow the file's connectivity, and
ground symbols share the DC reference. Component and wire indices start at
zero, including in diagnostic locations. Wire indices refer to the converted
topology. Terminal numbers start at one.

Voltages are terminal 1 minus terminal 2, and positive current flows from
terminal 1 to terminal 2. Readings use volts and amperes. A failed DC solve
returns `null` for `dc_readings` alongside the nets and diagnostics. Inspection
reads the supplied file and performs conversion in memory.

### Use the same inspector from Codex or OpenCode

Build the binary first.

```sh
cargo build --locked -p cirtam-core --bin cirtam-inspect
```

Replace the example executable with the absolute path to the built binary.
On macOS and Linux, the binary is `target/debug/cirtam-inspect` without the
`.exe` suffix.

For Codex, add this table to `~/.codex/config.toml` or to `.codex/config.toml`
in a trusted project. See the [Codex MCP configuration guide](https://developers.openai.com/codex/mcp).

```toml
[mcp_servers.cirtam]
command = "C:/path/to/Cirtam/target/debug/cirtam-inspect.exe"
args = ["--mcp"]
```

For OpenCode V2, merge this into your project's `opencode.jsonc`. See the
[OpenCode MCP server guide](https://opencode.ai/docs/mcp-servers/).

```json
{
  "mcp": {
    "servers": {
      "cirtam": {
        "type": "local",
        "command": ["C:/path/to/Cirtam/target/debug/cirtam-inspect.exe", "--mcp"],
        "protocol": "legacy",
        "codemode": false
      }
    }
  }
}
```

For OpenCode V1, put `cirtam` directly under `mcp` with the same `type` and
`command` and set `"enabled": true`. See the [OpenCode migration guide](https://opencode.ai/docs/migrate-v1/#mcp-servers).

Call `inspect_circuit` with the absolute path to the bundled divider.

```json
{"path": "C:/path/to/Cirtam/examples/divider.crtm"}
```

The divider reports 5 V across the voltmeter and 5 mA through the ammeter.

## Use the editor

Use **Open** to load a circuit from `examples/`. Select **Run** or press **Space** to start a run on a background worker. Timed runs use the DC operating-point path for DC-only circuits and fixed-step Backward Euler for circuits containing a capacitor or step voltage source. Live runs remain DC-only.

- **Timed** integrates from zero to the end time without pacing. A DC-only circuit samples its operating point from zero; a transient circuit publishes its first reading after the first integration step. **Save results from** controls retained history only, not which steps are integrated. The final step is shorter when needed to sample exactly at the end time, and the core uses that actual duration.
- **Live** uses the same timestep with a target number of simulated seconds per real second. **As fast as possible** removes the pacing wait. Use Timed mode for circuits containing capacitors or step voltage sources; Live reports that transient analysis requires Timed.
- **Pause** waits for the current step to finish. **Run** resumes at the next step. **Stop** returns to the design and discards the run. Timed completion keeps the final reading and up to 1,024 recent retained samples available until Stop.
- During Live, open the details for an independent DC source to queue a run-local value for the next step. A paused edit takes effect on Resume. The saved circuit keeps its original value.

Type a letter over the circuit canvas to replace the pointer with a search field and filter commands and components. The field follows the pointer. Choose a result with **Up** or **Down** and press **Enter** to run it. Press **Escape** or move off the canvas to dismiss search.

Use **Edit → Cut** or **Ctrl+X** to move selected components and wire paths onto the circuit clipboard. Pasting a cut selection keeps its component settings, sampled resistor values, and internal wiring.

Press **R** to rotate the selection or the component being placed. Use **Edit → Mirror** to flip left to right or up to down. Group transforms use the selection bounds and keep external connections attached at their original positions. Cut and group transforms can each be undone in one step.

Use **Wire** to route from an existing wire segment. While routing, the canvas highlights the snap point and the connection target. In **Select**, drag the middle of a horizontal or vertical segment to move it across the grid while keeping terminals and junctions in place. Release to commit the edit or press **Escape** to cancel.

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

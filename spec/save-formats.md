# Circuit documents

Cirtam reads and writes UTF-8 JSON with `format` set to `cirtam`, integer
`version` set to 3, and a `circuit` object. An optional leading UTF-8 BOM
is accepted. Versions 1 and 2 and the legacy `cirmat` identifier are rejected.
There is no automatic migration. Preserve old files separately if needed.

## Circuit structure

The circuit contains `components`, `wires`, and required `connections`.
A component has `at` (integer grid center), `rotation` (0–3 clockwise
quarter turns), optional `label` (defaults to empty), optional `appearance`, and `params`.
The parameter object has a required `kind` and the fields below.

| Kind | Parameters |
|---|---|
| Resistor | `ohms`, optional `tolerance_percent`, `power_watts`, `actual_ohms` |
| Capacitor | `farads` |
| Inductor | `henries`, optional `winding_ohms`, `rated_amperes` |
| Voltage | `volts` |
| StepVoltage | `initial_volts`, `final_volts`, `transition_seconds` |
| Current | `amperes` |
| Ground, Voltmeter, Ammeter | None |

Values use SI units. Resistance, capacitance, and inductance must be positive
and finite. Power ratings and inductor rated currents must be positive and
finite, winding resistance must be nonnegative and finite when supplied
(preserving explicit `0`), tolerance must be 0–100 percent, and a stored actual
resistance must be positive and within the specified tolerance. The sample is
preserved on reopen. Step transition time must be nonnegative and finite. All
electrical values must be finite for saving or solving.

## Schematic text

Components without `appearance` use visible, automatically positioned text.
Inside `appearance`, optional `label_offset` and `value_offset` are independent
`[x, y]` pairs giving each text center in fractional grid units from the
unrotated component center. Each coordinate must be finite and within ±100000.
Rotate these offsets with the symbol while keeping the text upright. An omitted
offset selects automatic positioning. The optional booleans `hide_label` and
`hide_value` default to false. Hiding text preserves its position and data.

Writers omit default appearance settings. Earlier v3 readers that reject
unknown fields cannot open files containing `appearance`. Restore automatic
positions and enable both text elements to omit this field on save.

## Geometry and connectivity

Coordinates use integer pairs with y increasing down. Centers and wire
endpoints must lie within ±100000 on each axis. Saving also requires component
terminals within the grid. At rotation 0, terminal 1 is two grid steps left
of center and terminal 2 is two steps right. Ground has only terminal 1.

Each wire is a pair of distinct points. `connections.terminals` parallels
the components and lists node IDs in terminal order. `connections.wires`
parallels the wires and lists two node IDs per segment. IDs range from 0
through 2^63−1. One ID must have one coordinate. Different IDs can occupy the
same coordinate without connecting. Crossings connect only through shared
IDs. Connecting to a wire interior splits the segment. Optional `bends`
lists nodes joining exactly two wire ends with no component terminal.

## Example

A resistor between two independent nodes can be represented as follows.

```json
{
  "format": "cirtam",
  "version": 3,
  "circuit": {
    "connections": { "terminals": [[0, 1]], "wires": [] },
    "components": [{
      "at": [0, 0],
      "rotation": 0,
      "label": "R1",
      "params": {
        "kind": "Resistor",
        "ohms": 1000,
        "tolerance_percent": 5,
        "power_watts": 0.25,
        "actual_ohms": 1020
      }
    }],
    "wires": []
  }
}
```

## Validation and evolution

Unknown fields, duplicate object keys, unsupported kinds and missing required
fields are rejected. Format and version are checked before decoding the
circuit model. Invalid geometry or connection records prevent opening.
Representable invalid electrical values can be opened for repair and prevent
saving and solving until corrected. The desktop saves through a temporary
file to protect the previous document on failure.

Empty labels, absent optional resistor and inductor fields, default
`appearance` settings, and empty bends are omitted when writing. Explicit
`winding_ohms: 0.0` is preserved so it remains distinct from an omitted ideal
winding. Floating-point values use JSON numbers with round-trip precision. Older
applications cannot open v3 circuits containing component kinds or fields they
do not support (such as `Inductor` or `appearance` in versions before 0.0.22).
Editor selection, undo history, analysis preferences, and simulation samples are
session state.

During 0.0.x, breaking file changes may occur. Document them in the release
history and update the format version when a schema change would break
interpretation. From 0.1.0, the proposed policy is to support saved-file
migration between public releases. At 1.0.0, define a stable compatibility
commitment. Application versions and file format versions advance independently.

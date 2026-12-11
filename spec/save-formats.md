# Circuit documents

Component center coordinates and wire endpoint coordinates must be in the inclusive range `-100000…100000` on each axis. Node IDs must be nonnegative integers no greater than `2^63−1`.

The desktop extension is `.crtm`. The `.crtmi` extension is provisionally
reserved for a possible future web edition, though sharing `.crtm` is preferred
unless web-only requirements justify a separate format. Cirtam reads and writes
UTF-8 JSON with the top-level fields `format` (the string `cirtam`), `version`,
and `circuit`. The editor saves version 2 with explicit connection records.
Version 1 documents (the legacy coordinate-based format) with either `cirtam` or
the legacy `cirmat` identifier still open. Older readers need an update to read
version 2.

The circuit contains `components` and `wires` arrays. Each component
contains:

| Field | Meaning |
| --- | --- |
| `kind` | `Resistor`, `Capacitor`, `Voltage`, `StepVoltage`, `Current`, `Ground`, `Voltmeter`, or `Ammeter` |
| `at` | Center as integer grid coordinates `[x, y]`, with y increasing down |
| `rotation` | Clockwise quarter-turns from 0 to 3 |
| `label` | User label, possibly empty |
| `value` | Finite SI value in ohms, farads, volts, or amperes. Ground and ideal meters require 0. |
| `ratings` | Optional resistor-only object with `power_watts` (positive watts) and `tolerance_percent` (0–100, as a percentage). Either field can be omitted. |
| `actual_ohms` | Optional stored sample for a resistor with tolerance. It must be finite, positive, and within the nominal tolerance range. When absent, the solver uses `value`. |
| `step` | Optional step-voltage settings with `final_volts` and `transition_seconds`. Required for `StepVoltage` and absent for other kinds. |

`Capacitor` stores its capacitance in `value` as a positive, finite number of
farads. It has no `ratings` or `actual_ohms`; a capacitor carrying either
resistor-only field loads for repair, but saving rejects it. Capacitors use the
same terminal order and rotation rules as other two-terminal components.

`StepVoltage` stores its initial voltage in `value` and requires a `step` object
with `final_volts` and `transition_seconds`. All three values are finite: the
voltage levels are in volts and the transition time is in seconds, with zero or
greater allowed. It has no `ratings` or `actual_ohms`. A step-voltage source
without a `step` object, or a `step` object on another kind, loads for repair but
cannot be saved. See the [step voltage source](step-voltage-source.md) for the
waveform.

Older documents with no `ratings` load with both fields unspecified. Loading
valid geometry with invalid electrical values lets the editor show and repair
the affected parts. DC analysis and saving require valid electrical values.
In Details, Apply resets a malformed fixed value to zero for ground or ideal
meters and removes resistor-only fields from other component kinds. Opening
or dismissing Details leaves the stored fields untouched. A retained invalid
resistor sample must be repaired through a deliberate nominal resistance or
tolerance change before Apply can succeed.

With rotation 0, terminal 1 is two grid steps left of center and terminal 2
is two steps right. Ground has only terminal 1. A wire is a pair of distinct
points such as `[[0, 1], [2, 3]]`. Slanted segments are allowed. (This 1- and
2-terminal layout applies to the current linear components; general N-terminal
geometry is planned in the [roadmap for additional device types](../docs/roadmap.md#candidate-010-scope-and-post-010-tracks)
before 3+ pin devices.)

Version 2 adds a `connections` object with two arrays. Its `terminals`
array parallels `components` and contains one node ID per terminal in
terminal order. Its `wires` array parallels `wires` and contains two node
IDs per segment in endpoint order. Node IDs are nonnegative integers.
Occurrences of the same ID must have the same grid coordinate. Distinct
IDs may occupy one coordinate and remain electrically separate. Each
segment electrically joins its two endpoint IDs. Connecting to a wire
interior splits that segment and gives both halves the new junction ID.
The optional `bends` array in `connections` lists node IDs that join
exactly two wire ends with no component terminal. They preserve the
geometry and connectivity of one wire path without showing a junction dot.

Version 1 documents without a `connections` object infer connectivity from coordinates. Coincident endpoints and terminals connect, as do endpoints and terminals lying on a segment.

For compatibility, Cirtam honors explicit node IDs in a version 1 document
that includes `connections` and writes version 2 on the next successful
save. A coordinate-only version 1 reader may ignore those IDs and join
deliberately separate endpoints at the same coordinate. A v1-only reader
cannot be relied on to preserve that circuit. Open the file in Cirtam and
save it as version 2 before exchanging it with a reader that supports
explicit connectivity.

Version 2 documents require explicit connections. Opening a coordinate-based
version 1 document in the editor materializes its inferred joins. The editor
splits overlapping wires at inferred junctions and terminals, and emits one
segment for each pair of endpoints regardless of their order. Consecutive
collinear segments are merged where exactly two segments share a node with
no component terminal. Branches, bends, and the electrical connectivity of
crossings are preserved.

Capacitor support adds only a new `kind` value. It changes no existing field,
default, connection rule, or document meaning, so it requires no format-version
bump or migration. Version 1 and version 2 documents written before capacitor
persistence open with their original component values and connections. A reader
older than 0.0.5 does not recognize `Capacitor` and cannot open a document that
contains one; update that reader before exchanging such a file.

Step-voltage support adds the `StepVoltage` kind and an optional `step` object.
It changes no existing field, default, connection rule, or document meaning, so
it also requires no format-version bump or migration. Version 1 and version 2
documents written before 0.0.7 open with their original component values and
connections. A reader older than 0.0.7 does not recognize `StepVoltage` and
cannot open a document that contains one; update that reader before exchanging
such a file.

## Schema evolution and forward compatibility

Keeping the file version at 2 while adding new component kinds and optional
kind-specific fields has two known limits:

- Older version 2 readers pass the top-level version check and fail inside JSON
  deserialization with a low-level schema error rather than a clear message
  indicating a newer file feature.
- Adding separate optional fields directly onto `Component` (`ratings`,
  `actual_ohms`, `step`, and future device parameters) grows cross-field
  rejection rules quadratically across component kinds.

Before adding inductors and sinusoidal sources, the
[extensible schema milestone](../docs/roadmap.md#2-crtm-compatibility-audit-and-extensible-schema)
plans an extensible component-parameter representation (such as a tagged
parameter schema or `.crtm` version 3 with explicit feature/version
diagnostics) while preserving load compatibility with version 1 and version 2
documents.

Files store circuit geometry and values. Selection, editor history, zoom,
and simulation results are session state.

## Audit finding — overlapping legacy wires exceed the solver limit

**Status** Closed. The focused editor regression and `cargo test --locked` passed.

The regression `opening_overlapping_legacy_wires_preserves_dc_readings`
opens a version 1 `.crtm` file with 65 nested wires along one diagonal,
alternating endpoint direction. A 2 mA source and a 1 kΩ load connect at
interior points, with a shared grounded return. The coordinate-based circuit
solves before open. Before the fix, legacy conversion emitted 2,145 segments
and exceeded the 2,048-segment DC solver limit.

Deduplication reduced this case to 65 unique segments. Collinear merging
now reduces it to three. The regression verifies a −2 V source drop and a
2 V, 2 mA, 4 mW load reading before conversion, after conversion, and after
a version 2 save and reopen.

## Audit finding — staggered legacy overlaps exceed the solver limit after deduplication

**Status** Closed. The focused editor regression and `cargo test --locked` passed.

The regression `opening_staggered_legacy_overlaps_stays_within_solver_limit`
replaces the top wire in the version 1 current-load example with 2,045
staggered, overlapping segments. The document has 2,048 wires and solves
before conversion. Splitting and deduplication alone produced 4,093
segments. Collinear merging leaves six segments, including two incident
to the load terminal along the top wire. The regression compares all
voltage and current readings before opening, after conversion, and after
saving and reopening as version 2.

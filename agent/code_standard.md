# Cirtam Code Standards

These standards apply to the current Rust workspace. Keep the implementation clear enough for a learner to follow, and preserve the architecture documented in `architecture.md`.

## Rust and workspace conventions

- Use the workspace's Rust edition and pinned dependency versions. Do not upgrade dependencies as part of an unrelated feature.
- Prefer clear, idiomatic Rust and small functions with one responsibility. Use descriptive names that match circuit concepts.
- Keep code formatted with `cargo fmt`; resolve Clippy warnings rather than suppressing them without explanation.
- Use explicit types and enums for circuit concepts and states. Avoid stringly typed control flow when an enum or validated type fits.
- Keep dependencies purposeful. Explain new dependencies and why the standard library or an existing crate is insufficient.

## Module boundaries

- `apps/cirtam/` owns desktop UI, input handling, rendering, native dialogs, and presentation of results and diagnostics.
- `crates/cirtam-core/` owns circuit data, electrical topology, validation, solving, diagnostics data, and `.crtm` persistence.
- Put electrical calculations and diagnostic decisions in `crates/cirtam-core`. The desktop may format and display core results, but should not independently calculate electrical power or repeat solver diagnostic comparisons.
- Keep circuit geometry and electrical connectivity distinct. A visual crossing is not an electrical connection unless topology says it is.
- Add analysis-specific calculations in the core. Do not make the UI implement or duplicate solver rules.

## Data and numerical rules

- Validate values at input and file boundaries. Reject non-finite values and report errors in language circuit users can act on.
- Preserve units by component type. Parse and display SI prefixes consistently; keep canonical numeric values in SI units internally.
- Keep resistor nominal value, tolerance, and stored actual resistance distinct. A saved actual resistance must remain in range and stable across solve, save, and reopen.
- Preserve explicit node identities and geometry invariants when editing, moving, copying, or deleting circuit elements.
- Make solver sign conventions and ideal meter assumptions explicit in code and documentation.
- Avoid silent fallback behavior that changes electrical meaning. Surface invalid topology, unsupported analyses, and unsolvable circuits as diagnostics or errors.

## Errors and diagnostics

- Return derived electrical results, such as signed power and overload status, from the core where practical. The UI should present those results without reimplementing their electrical rules.

- Return `Result` for operations that can fail. Avoid panics for user-created circuits or malformed files.
- Preserve enough context to identify the affected component, wire, node, or file when reporting an error.
- Keep diagnostic severity and location in core data; let the UI decide how to display and navigate to it.
- Do not claim a circuit is solved if the solver returned a failure or incomplete result.

## Persistence and compatibility

- Validate file structure and geometry while opening a document. Permit electrically invalid values to load when the editor can identify and let the user repair them. Require valid electrical values before solving or saving.

- Treat `.crtm` as a versioned public format. Update `spec/save-formats.md` whenever fields, defaults, connection rules, or migration behavior change.
- Keep supported older files readable. Add migrations deliberately and ensure they do not silently change connectivity or component values.
- Persist data that affects reproducibility, including explicit electrical topology and stored resistor samples. Keep transient UI state out of the circuit document unless a feature requires it.
- Validate documents before saving. A failed save must not mark the editor clean or replace the previous file with partial content.

## Changes and review

- Make changes in focused modules and avoid unrelated formatting or refactoring.
- Before adding an abstraction, identify multiple real consumers or a concrete requirement; otherwise prefer the simpler implementation.
- Explain non-obvious engineering choices in concise comments or documentation. Comments should explain why, not restate the code.
- When reporting work, state what changed, which files own the behavior, how it was checked, and any known limitations.
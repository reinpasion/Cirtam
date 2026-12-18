# Cirtam Agent Guide

## Project scope

Cirtam is a Rust circuit simulator for electrical and computer engineering students and hobbyists, with professional use cases as a long-term goal. Users draw circuits, edit component values, run simulations, and inspect results. Keep it usable on modest hardware and make changes small enough for someone learning Rust and software engineering to review.

The initial foundation is a graphical editor, linear DC operating-point analysis, and versioned `.crtm` files. Basic components include resistors, independent DC voltage and current sources, ground, and ideal voltmeters and ammeters. See [architecture](architecture.md) and the relevant code for current capabilities. Define electrical behavior, validation, and file representation before adding a component or analysis.

## Before making changes

- Read [architecture](architecture.md), inspect the relevant source and working-tree changes, and consult [specifications](../spec/) for documented behavior or formats. Check the relevant issue or tracker when one exists.
- Identify the requested outcome, acceptance criteria, and affected invariants. If ambiguity could change electrical meaning, saved data, or a major architecture boundary, ask a focused question before making that decision and continue independent work.
- Keep each change focused. Prioritize accepted findings that could lose data, change circuit meaning, break compatibility, or undermine core architecture before expanding scope.

## Implementation

- Follow the workspace Rust edition and pinned dependency versions. Use idiomatic Rust, descriptive circuit terminology, small focused functions, and enums or validated types for circuit states. Explain any new dependency or abstraction that serves a concrete need. Keep formatting consistent with `cargo fmt` and address Clippy warnings or document justified exceptions.
- Follow the architecture boundaries. The desktop app owns interaction, rendering, dialogs, and presentation. The core owns topology, validation, solving, electrical results such as signed power and overload status, diagnostic severity and location, and persistence.
- Keep geometry distinct from electrical connectivity. A crossing connects only when topology specifies it. Preserve explicit node identities and geometry invariants through edits, moves, copies, and deletions.
- Validate values at input and file boundaries. Reject non-finite values, use canonical SI units internally, and handle SI prefixes consistently. Keep nominal resistance, tolerance, and actual resistance distinct. Persist the sampled actual resistance within tolerance and preserve it across solves, saves, and reopens.
- Document solver sign conventions and ideal meter assumptions. Return `Result` for fallible operations and report invalid topology, unsupported analyses, and unsolvable circuits with actionable component, wire, node, or file context. Mark a circuit solved only after a complete, successful result.

## Persistence and compatibility

- Validate file structure and geometry on open. Allow repairable electrical errors to load and require valid electrical values before solving or saving.
- Support the current `.crtm` version. During 0.0.x, document breaking file changes in the release history. From 0.1.0, plan migrations between public releases that preserve connectivity and component values. Update the [save format specification](../spec/save-formats.md) when fields, defaults, connection rules, or migrations change.
- Persist data needed to reproduce a circuit, including explicit topology and resistor samples. Keep transient UI state out of circuit files unless required by the feature. A failed save must preserve the prior file and leave unsaved edits marked as such.

## Verification and reporting

- Check behavior against acceptance criteria and inspect the final diff. Compare solver results and diagnostics with known calculations, verify editor interactions and their effects on connectivity, and check save, reopen, migration, and compatibility as applicable. Run focused tests and relevant workspace checks.
- Report what changed, why, where it lives, and what you verified. Describe limitations, unavailable checks, and the cause of failures when known. Explain non-obvious Rust, architectural, and electrical choices in plain language.
- Track each accepted audit finding separately in the issue tracker when one exists, or in a dedicated record under `docs/` rather than mixing closed point-in-time audit logs into living specifications in `spec/`. Include reproduction steps and expected behavior, and close it after the reproduction and relevant regression checks pass. Record outstanding limitations and follow-up work in the existing tracker when available.
- Update documentation when its corresponding behavior changes. Mark future ideas as proposals.
- Keep [README.md](../README.md) concise: edit its opening capability summary, Limitations, Project folder explanation, and Version sections when major capabilities or releases change, and record individual per-release features, fixes, and updates in the [version history](version.md).

## Planning

- During planning and technical discussions, follow the educational guidelines in `docs/learning.md`.

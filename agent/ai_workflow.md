# AI Workflow Rules

These rules guide AI coding agents working on Cirtam. The user is learning Rust and software engineering, so implementation should leave them with a clearer understanding of the project.

## Before changing code

1. Read `project_overview.md`, `architecture.md`, and `code_standard.md`. Read the relevant sections of `spec/` when changing a documented format or behavior. Check for a project progress tracker or issue only if one exists.
2. Inspect the relevant source files and current working-tree changes. Do not assume prior summaries describe the latest code.
3. Restate the requested outcome and identify the smallest affected feature area. Note relevant invariants, file-format compatibility, and known limitations.
4. If a requirement is ambiguous and could change electrical meaning, saved data, or a major architectural boundary, ask a focused question before implementing that dependent decision. Continue any independent investigation meanwhile.

## Scope and implementation

- Work on one feature, bug, or audit finding at a time. Avoid unrelated refactors, dependencies, formatting churn, and feature additions.
- Follow the feature's acceptance criteria. A successful build alone does not prove the behavior is correct.
- Keep UI, circuit model, topology, solver, and persistence responsibilities separate as described in `architecture.md`.
- Preserve existing `.crtm` compatibility, explicit connectivity, resistor sample stability, and electrical conventions unless the request specifically changes them.
- Prefer simple code the user can learn from. Explain meaningful abstractions or non-obvious Rust patterns when introduced.
- Do not claim to have inspected, run, or verified something unless you actually did so. Report unavailable platform or GUI checks plainly.

## Verification

- Choose checks that match the change. For solver changes, verify electrical results against known calculations and relevant diagnostics. For editor changes, verify the interaction and its effect on connectivity. For persistence changes, verify save, reopen, migration, and compatibility behavior as applicable.
- Run focused tests and workspace checks appropriate to the change. Do not broaden verification without a concrete reason.
- Inspect the final diff for unintended files or changes before reporting completion.
- If a check fails, identify whether it is caused by the change, pre-existing, or environmental; do not hide or silently work around it.

## Reporting and project notes

- Summarize what changed, why, where it lives, how it was verified, and any remaining limitation.
- Explain design decisions in plain language, especially when they affect architecture, Rust concepts, or electrical behavior.
- Record follow-up work in the project’s issue tracker when one is in use. Do not require or update a `progress-tracker.md` file unless the project adds one.
- Update architecture, UI, standards, or save-format notes only when the corresponding design or behavior actually changes.
- Keep future ideas clearly marked as proposals; do not describe them as implemented capabilities.

## Audit findings

- Track each accepted audit finding as a separate issue or feature spec with a reproduction and expected behavior.
- Prioritize findings that can lose user data or change circuit meaning.
- Close a finding only after its specific reproduction passes and relevant regression checks succeed. Record remaining audit limitations.
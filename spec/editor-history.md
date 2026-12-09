# Editor History

The desktop editor retains at most 100 circuit snapshots in each undo and redo
stack. Committing a new edit at capacity discards the oldest undo snapshot and
clears the redo stack.

## Audit finding — editor snapshots accumulate without a limit

**Status** Closed. The focused editor regression and `cargo test --locked` passed.

Place a DC voltage source and commit 105 distinct value edits. Undo repeatedly.
Before the fix, all 105 prior values were reachable because each edit retained a
full copy of the circuit without a retention limit.

The editor keeps at most 100 snapshots in each history stack, discarding the
oldest snapshot when adding another at capacity. The regression
`editor_history_caps_snapshots_and_clears_redo_on_new_edit` verifies that the
oldest five snapshots are discarded, the 100 most recent edits can be undone and
redone, and a new edit after undo clears the redo branch.

Verification used automated tests on Windows. Native desktop interaction and
behavior on macOS and Linux were not verified.

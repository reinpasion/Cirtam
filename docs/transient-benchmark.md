# Transient solver performance in v0.0.13

Measured on December 3, 2026, on an Intel Core i5-1135G7 at 2.40 GHz
(8 logical processors), Windows x64 build 26300, with Rust 1.100.0
(`x86_64-pc-windows-msvc`). The benchmark uses Cargo's optimized `release`
profile with the locked dependencies and runs on one thread.

```powershell
cargo run --locked --release -p cirtam-core --example transient_ladders
```

The [benchmark](../crates/cirtam-core/examples/transient_ladders.rs) builds
explicitly connected ladders driven by a grounded 0-to-10 V step at time zero.
Each stage has a 1 kΩ series resistor and a 10 µF capacitor to the common return.
The three fixtures passed circuit validation and an untimed Backward Euler
step before any measurements. Each returned a reading for every component,
with finite voltages and finite currents and powers where present, and no
diagnostics.

Each of seven trials per fixture started with fresh zero-voltage capacitor
state, ran 50 warmup steps, and timed 1,000 more steps at a fixed 1 ms timestep.
One wall-clock timer covered each measured batch of core steps, including
reading generation and capacitor-state updates. Fixture creation, desktop run
scheduling, sample retention, and UI refresh were outside the timed region.

| Fixture | RC stages | Components | Wire segments | Median (µs/step) | Trial range (µs/step) | 10,000 steps, extrapolated |
|---|---:|---:|---:|---:|---:|---:|
| Small | 4 | 10 | 17 | 16.020 | 14.476–17.095 | 0.160 s |
| Medium | 64 | 130 | 257 | 515.044 | 374.059–592.063 | 5.150 s |
| At component limit | 255 | 512 | 1,021 | 10,226.387 | 9,084.005–12,889.674 | 102.264 s |

The solve limits are 512 components and 2,048 wire segments. The extrapolations
multiply the baseline median by 10,000.

## Solver phase timings

The medium and at-limit runtimes warranted a second measurement. In a scratch
copy of the same release build, four `Instant` timestamps bracketed the
following contiguous phases of `solve_linear`. The harness summed phase times
over each 1,000-step batch after discarding warmup totals and took medians
across the seven batch averages.

- **Topology and validation** runs from before `validate_geometry` to before
  `node_count` is assigned. It includes component validation, net construction,
  ground and path checks, and topology diagnostics.
- **Matrix assembly** runs from that point to the `eliminate` call and includes
  matrix allocation, Backward Euler companion terms, and equation stamping.
- **Elimination** covers the `eliminate` call, including row scaling, pivoting,
  row updates, and back substitution.

The topology percentage is the median of the topology time divided by the full
step time in each instrumented trial. The full step also includes reading
generation, state updates, and timer overhead. Use the baseline table for core
step latency because the phase run adds timing instrumentation and runs separately.

| Fixture | Topology and validation (µs/step) | Assembly (µs/step) | Elimination (µs/step) | Full step (µs/step) | Topology share |
|---|---:|---:|---:|---:|---:|
| Small | 11.171 | 1.078 | 0.802 | 14.315 | 78.2% |
| Medium | 130.547 | 9.851 | 261.990 | 415.624 | 31.6% |
| At component limit | 389.074 | 80.403 | 9,889.994 | 10,379.261 | 3.7% |

## Recommendation

Defer topology reuse as the first optimization. At 512 components, eliminating
the entire measured topology and validation phase would save about 4% of the
step time at most. On the medium ladder that phase takes about one-third of the
step, so reuse is worth reconsidering if medium Timed runs become a priority.
That share is an upper bound because a real implementation would retain checks
that depend on the current step. The small ladder already runs in about 16 µs
per step on this machine.

For the largest ladder, the smallest candidate to test is skipping an elimination
row update when its multiplier is exactly zero. The ladder matrix starts mostly
zero, and the current dense loop updates each remaining row. Measure this change
with the same fixtures and verify readings and numeric diagnostics before
considering broader changes to the solver. This initial measurement left the
solver and the v0.0.13 release unchanged.

## Audit follow-up on the zero multiplier

Two release builds used the locked dependencies and the harness above. The
baseline used commit `2d24877`. The candidate added only an exact-zero check
before the elimination row update. Runs used baseline, candidate, candidate,
baseline order. Each table entry is the median of seven trials in µs/step.

| Stages | Baseline 1 | Candidate 1 | Candidate 2 | Baseline 2 |
|---:|---:|---:|---:|---:|
| 4 | 9.719 | 7.332 | 13.678 | 8.217 |
| 64 | 315.329 | 123.171 | 170.596 | 336.460 |
| 255 | 12,228.459 | 1,024.025 | 1,277.603 | 11,697.026 |

Both candidate runs improved the medium and largest ladders. The small
ladder showed no consistent difference. The working tree keeps the shortcut.
The fixture checks and workspace tests cover finite readings, overload
diagnostics, and failed solves. Topology caching remains deferred for single-pass linear ladders. However,
separating validation, topology, and symbolic matrix structure from numeric
stamping becomes much higher leverage once multi-point AC sweeps and
multi-iteration nonlinear Newton-Raphson solves multiply per-solve setup
overhead; that split is scheduled in the
[symbolic/numeric solver separation](roadmap.md#5-symbolicnumeric-solver-separation)
milestone of the roadmap.

## Desktop test verification (v0.0.13)

*Note: This section records a separate desktop test-isolation fix verified
during the same v0.0.13 check, unrelated to transient solver performance.*

The three assertions below failed when the saved Dynamic Search preference was
off. Each failed in isolation and in the serial desktop suite. The same failures
reproduced in a separately built copy of the uncommitted v0.0.13 workspace from
before the benchmark. Turning Dynamic Search on in the disposable test profile
made the original tests pass.

| Test in `app::interaction_tests` | Failing assertion |
|---|---|
| `canvas_search_arrows_keep_selection_on_move_and_canvas_remains_interactive` | `matches!(editor.tool, Tool::Place { kind: Kind::Resistor, .. })` |
| `canvas_search_yields_to_unsaved_dialog` | `shows_text(&output, "w")` |
| `canvas_typing_respects_panel_boundaries_and_text_focus` | `editor.palette.is_some()` |

The frame harness sends pointer and keyboard events through the editor's usual
focus handling. When the canvas is eligible for input, `canvas_keys` still
requires Dynamic Search to be enabled before text can open the palette and
focus its input. `Editor::default()` loaded the saved preference, so the tests
could skip the palette entirely before reaching the focus behavior they were
meant to exercise. Each fixture now enables Dynamic Search explicitly. The
existing assertions still cover component placement, dialog priority, and focus
in the sidebar search field.

After the fix, all three focused tests, all 89 serial desktop tests, and all
130 workspace tests passed with Dynamic Search off in the disposable profile.
`cargo fmt --all -- --check` also passed.

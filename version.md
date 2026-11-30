# Cirtam Version History

Completed updates are listed newest first.

## Upcoming

- **0.0.5** — Add capacitor saving and loading while preserving compatibility with existing circuit files.

## 0.0.4 — Capacitor placement and editing

- Added an ideal non-polarized capacitor with a default of 10 µF. Place, rotate, move, and wire it in the desktop editor, and edit its capacitance with SI prefixes.
- Saving and running circuits that contain capacitors show a message explaining when support is planned.

## 0.0.3 — Legacy wire junction regression

- Added a regression check that version 1 coordinate-based files connect component terminals lying inside a wire segment and preserve the expected current-load readings.

See the [roadmap](roadmap.md) for the full sequence.

## 0.0.2 — Ideal capacitor specification

- Added the [ideal capacitor specification](spec/capacitor.md), covering capacitance in farads with SI prefixes, voltage and current conventions, and open-circuit behavior at a DC operating point.
- Defined the first RC charging reference circuit, its initial conditions, and fixed-step Backward Euler as the initial transient integration method. Recorded Gear 2 and trapezoidal integration as planned successors.

## 0.0.1 — Initial foundation

- Added a desktop circuit editor supporting resistors, independent DC voltage and current sources, ground, and ideal voltmeters and ammeters.
- Added linear DC operating-point solving and circuit diagnostics.
- Added saving and opening `.crtm` circuit files.
- Added Timed and Live runs that sample DC operating points, with pause and resume and run-local source edits in Live mode.

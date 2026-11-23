# Cirtam Project Overview

## Goal

Build a circuit simulator in Rust, starting with fundamental circuits and gradually expanding to topics relevant to electrical engineering, electronics engineering, and computer engineering. Long term, the goal is to explore whether it can meet professional use cases.

Cirtam should run well on modest hardware. The project is also a way for its creator to learn Rust, project structure, and software engineering through small, reviewable steps.

## Intended users

Electrical and computer engineering students, hobbyists, and potentially professional users.

## Product

Cirtam is a circuit simulator. Users should be able to draw circuits, set component values, simulate them, and inspect results. It is not intended to be an educational course or lesson tool.

## Scope

Begin with basic DC circuits and expand gradually. The initial analysis is linear DC operating point. Components such as capacitors, inductors, LEDs, and microcontrollers belong in later stages after their simulation behavior is defined.

## Cirtam 0.1

The 0.1 foundation is a graphical circuit editor and DC solver supporting resistors, independent DC voltage and current sources, ground, and ideal voltmeters and ammeters. Circuits are stored in `.crtm` files.

Address accepted audit findings that affect electrical meaning, data compatibility, or core architecture before expanding the product scope. Track accepted findings in the project issue tracker when one is in use; do not rely on an undocumented list.
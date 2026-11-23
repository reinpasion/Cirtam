Here’s how I’d combine the three videos into a practical way to build Cirtam. The shared lesson is: \*\*you stay in charge of the product and engineering decisions; AI helps implement small, clearly defined pieces of work.\*\*



###### **1. Write down what Cirtam is before expanding it**



The first video’s spec-first approach fits your goal of learning Rust and software development. Keep a small set of project notes that coding agents read before making changes: Cirtam’s purpose and scope, architecture, UI conventions, Rust code standards, AI workflow rules, and current progress. The video describes this as a six-file context system with an `AGENTS.md` entry point. 



For Cirtam, the notes should make clear that the desktop UI, circuit model, topology, solver, and `.crtm` file format have separate responsibilities. They should also record electrical rules—like explicit connections, ideal meter behavior, and how resistor tolerance samples persist—so future work doesn’t accidentally change them.



###### **2. Treat each feature as a small, reviewable spec**



Before implementation, write one feature spec with:



\- The user outcome and reason for the feature

\- What’s in scope and out of scope

\- Expected interactions and electrical behavior

\- Which parts of the project may need to change

\- How you will check the finished behavior



Then have Sol or another coding agent inspect the project, implement that spec, and report what changed, how it was checked, and what remains limited. This follows the first video’s one-feature-at-a-time workflow. 



###### **3. Use the ArtCraft criticism as a quality check**



The second video’s warning, as we’ve discussed it, is that fast feature generation can make software look substantial before it is reliable, maintainable, or well designed. The related ArtCraft discussion also separates “it runs” from deeper questions of quality and long-term maintenance. 



For Cirtam, that means resisting feature sprawl. Finish and verify things like saving, wiring, and solver behavior before adding advanced components. Use familiar CAD interactions where they help, while keeping Cirtam’s visual identity its own. Be clear that 0.1 is a DC simulator with defined limits; don’t present it as ready for professional engineering use just because it builds.



###### **4. Use MCP tools only when they solve a specific gap**



The third video presents MCP servers as a way to give an AI coding agent relevant tools and up-to-date context—for example, documentation, issue trackers, or runtime error reports. 



For Cirtam, useful integrations might include repository issues and code review once the GitHub workflow is in place, or a purpose-built tool later that loads a circuit, runs the solver, and returns readings and diagnostics. You don’t need to install every MCP server from the video. Use the existing Rust build, tests, Clippy, and manual app checks where they already answer the question. Add an integration only when it makes a real task clearer or easier to verify.



###### **5. Start 0.2 by closing the 0.1 audit findings**



Before taking on new features, turn the auditor’s findings into separate specs and work through them in priority order: prevent Save As from accidentally overwriting the current file, fix rapid selection and disconnected-terminal targeting, resolve the file-version ambiguity, then address node-ID and malformed-data repair cases. Decide the project license before publishing. The audit reported passing build, formatting, Clippy, and tests, but also documented these issues; passing checks alone didn’t eliminate them.



For every change, ask the agent to show evidence for the specific behavior—for example, “Ctrl+Shift+S opens Save As even if Shift is released before the frame is processed,” not just “Save As fixed.” The audit’s concrete reproductions are a strong starting point for those checks.



This combines the three ideas into one Cirtam workflow: \*\*document the system, specify one change, use AI tools where they help, review the actual implementation, and verify the behavior that matters.\*\* I haven’t created or changed project files; this is the process I recommend applying.


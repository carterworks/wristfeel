# Brief: specification and test side

Rules for a worker who reads the reference's source to write a specification or a test:

- You write documentation and tests; you never write or modify platform or game behaviour in any file anywhere, including scratch copies; to show a test can pass, show it passes against the reference.
- Behaviour learned from the reference goes into `docs/hw/platform_spec.md`, each point marked SEEN (observed by running the reference) or READ ONLY (taken from reading it and not observed).
- "Able to fail" is shown from the reference by a flipped sibling case: a second case that differs in one condition and gives a different result in the reference.
- Cases are written on more than one line and in both horizontal modes by default.
- A case that is meant to show that nothing happens must contain something that a wrong implementation would change, and its check must look where that change would land; for example, in round 2-1 the first version of the `line224_write` case drew no row and could not fail.
- AGENTS.md rule 11: "Licence wall: whoever reads the reference emulator's source (`$GPGX_SRC`, or third-party code under `oracle/`) writes specifications and tests only, never code under `src/`. A task that edits `src/platform` never reads that source; it works from `docs/hw/*.md`."

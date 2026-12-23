# Burial, not finished

Never compiled. Delete this folder once it is built in.

Already in their places, but in no build: `crates/valley-core/src/burial.rs`, `crates/valley-app/src/graves.rs`.

To go on, from the root of this worktree (the scripts name its path):

1. `cp drafts/burial/tests-burial.rs crates/valley-core/tests/burial.rs`
2. `python drafts/burial/1-engine.py` puts burial into the engine (uses `sub.py`). Run the `burial::` tests, then commit.
3. `python drafts/burial/2-viewer.py` draws it, `3-pictures-test.py` adds the test that takes the pictures.
4. `python drafts/burial/4-measuring-tool.py` adds who was buried, and why the others were not, to the measuring tool `crates/valley-cli/examples/wear.rs`.

Each script stops without a word written to that file if a line it looks for has changed. All of them were
tried against the commit they came with. Settings and their sources are in `docs/CALIBRATION.md`.

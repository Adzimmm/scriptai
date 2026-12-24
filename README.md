# ScriptAI

A light, native app for Mac and Windows, for writing film, drama and video scripts, in Rust.
You type the story; the app handles the format. The AI only suggests: nothing changes until you press Accept.

* Build and install on a Mac: `tools/make_app.sh`
* The Windows installer, built on a Mac: `tools/make_windows.sh`
* Tests: `cargo test -p <crate>` (see `docs/AGENTS.md` for the map)
* The plan: `docs/BLUEPRINT.txt`; the state of the build: `docs/PLAN.md`

Files are saved in `~/Documents/ScriptAI`; the app's own folder is `~/Library/Application Support/ScriptAI`
(`SCRIPTAI_HOME` and `SCRIPTAI_OUT` move them, for tests).

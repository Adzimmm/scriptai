# ScriptAI

A light, native app for Mac and Windows, for writing film, drama and video scripts, in Rust.
You type the story; the app handles the format. The Agent (Claude or ChatGPT, with the writer's own account) works on the script through its own tools; each change is one Undo.
It cannot read other files or run programs, and a script marked private never goes to it.

* Build and install on a Mac: `tools/make_app.sh`
* The Windows installer, built on a Mac: `tools/make_windows.sh`
* Tests: `cargo test -p <crate>` (see `docs/AGENTS.md` for the map)
* The plan: `docs/BLUEPRINT.txt`; the state of the build: `docs/PLAN.md`

Files are saved in `~/Documents/ScriptAI`; the app's own folder is `~/Library/Application Support/ScriptAI`
(`SCRIPTAI_HOME` and `SCRIPTAI_OUT` move them, for tests).

# Working on ScriptAI

ScriptAI is a light, native Mac app for writing film, drama and video scripts, in Rust with egui. One writer uses it,
on a MacBook M2 with 8 GB. The plan the writer approved is `docs/BLUEPRINT.txt` (text of the whole blueprint) and
`docs/wireframes/*.png` (numbered callouts are explained in the text). The numbers in the plan are targets.

Read first: this file, the parts of the blueprint your task names, `crates/sa-model/src/*.rs`, and the crate you own.
The doc comments in the crates are the contract.

## The map

| Crate | Job |
|---|---|
| `sa-model` | The script's data: paragraphs, side data, transactions. No screens, files or AI. |
| `sa-element` | Return/Tab table, Autocomplete, Format Check, Time Estimate, cast |
| `sa-page` | Paragraphs to pages of 54 lines |
| `sa-file` | `.scriptai`, journal, recovery, backups, versions |
| `sa-fdx` | Final Draft files |
| `sa-text` | Fountain, TXT; import of PDF, DOCX, TXT with guessed Elements |
| `sa-pdf`, `sa-office` | PDF; XLSX and DOCX |
| `sa-ai` | Runs the writer's Claude or ChatGPT program: text in, JSON out, no tools |
| `sa-session` | The Control center: the only thing that changes a script (commands, Undo, suggestions, saving) |
| `sa-kit` | Theme, fonts, icons, widgets, `tr()`, drawing a screen to a PNG for tests |
| `sa-canvas` | The page the writer types on |
| `sa-ui-*` | The other screens |
| `apps/scriptai` | The window, the menu bar, file dialogs, and what connects the screens |

## Rules

* **Change only the crate(s) you own.** Several people work in this folder at the same time. Keep the public names and
  signatures you were given; you may add. If you need a change somewhere else, say so in your report (or message
  "main" if you are stuck without it), do not make it yourself.
* **No git commands that write** (no commit, stash, checkout, reset). The lead commits.
* **Your own target folder:** put `CARGO_TARGET_DIR=<the one in your brief> CARGO_BUILD_JOBS=2` in front of every cargo
  command, and name your crate: `cargo test -p sa-page`. Never build the whole workspace. The Mac has 8 GB of memory.
* No new dependencies beyond the workspace's list (root `Cargo.toml`) unless your brief names one. No `cargo update`.
* Keep every command under a minute. Do not sleep or poll.
* Use only made-up sample text (the blueprint's THE LAST LAMP: AINA, PAK MAN, ZUL). Never read the writer's own files.
* Format with `rustfmt --edition 2024 <your files>` (see `rustfmt.toml`). No warnings left in your crate.
* `unsafe` only for macOS calls (objc2), each with a one-line reason.
* Comments are short, plain English, and say why, not what. No banners, no "NEW", no history.
* Text the writer sees is plain, short English, wrapped in `sa_kit::tr("…")` in UI crates. Terms such as Scene Heading,
  Action, Dialogue stay as they are.
* Test what matters: the rules in the blueprint, the edges (empty script, one very long paragraph, "é", "’", emoji),
  and anything you fixed. A test must fail if the rule is broken.

## Your report

When you finish, answer in at most 15 lines: what works (and how you checked), what does not or is a guess, anything
you added to the public API, anything you need from another crate. No code.

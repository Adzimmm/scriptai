# State of the build (24 December 2026)

Working and installed: Start, writing page, Script Map, Scenes, Agent, Import, Export, Script Info and versions,
Settings, Board and Storyline, Breakdown and Shot List, Characters, English and Malay (`tools/strings.py` lists texts with
no Malay line).

Tried in the real app: typing, Tab/Return flow, ⌘S, recovery after kill -9, opening a .fountain from Finder, Malay,
Continue with the real Claude, a 99-page script, 0% CPU at rest.

Not proven: the last click of the first Save dialog and of Export in the real window; FDX in the real Final Draft; imports
of real PDFs; page counts against Final Draft; XLSX/DOCX in the real apps; Claude's quota message; sign-in; the planning
screens' AI and most features with the real programs; Send to the other apps; accented input with a real keyboard.

Next ideas: text put in by accessibility tools (AXSelectedText) is ignored by the page; ⌥1-⌥3 to pick an option; "Ask
again" on the page; Find "only this character".
Decisions: planning and import AI has no tools (text in, JSON out); the Agent has only the script's own tools; paragraph
text never holds a line break.

## Windows (24 December 2026)

Repository: github.com/Adzimmm/scriptai (public: AI Suite downloads the app from its releases). `tools/make_windows.sh` builds the installer and a zip on the Mac
with Zig and NSIS. `.github/workflows/windows.yml` (started by hand) builds, installs, uses and photographs it on a real
Windows, and runs the tests there; on 24 December GitHub refused to start it because of the account's billing.

Different on Windows: a menu bar drawn by the app (`menu.rs`), Ctrl for ⌘, Alt+1 to 5 for the views, Segoe UI and
Segoe's symbols, PDF text through `pdf-extract` (its tests pass on the Mac with `--features portable-pdf`), files in
Documents\ScriptAI and %APPDATA%\ScriptAI, `claude.exe`/`codex.exe` found in their installers' folders and npm's.

Not proven: ScriptAI has never been run on Windows. To look at first: the icons, the menus with the keyboard, saving over
an open file, recovery after a crash, Claude and ChatGPT, log in and log out.

## The Agent (24 December 2026)

The panel and brain of the family's other apps (`../adzim-agent`, needed beside this repo to build). `ScriptAI --mcp` is
the tool server the brain starts; it reaches the open window through a local connection with a password
(`apps/scriptai/src/agent.rs`). The tools are in `sa-session/src/agent.rs`: each change is one Undo step, and paragraphs
the writer changed since the Agent read them are refused. Unlike in the other apps the brain has no shell and no files
but the attached ones, because scripts from other people may carry instructions. On Windows the setup brings uv.exe, which gets Python the first time the Agent is opened.

## The super (24 December 2026)

"Welcome to ScriptAI" stands large over the first screen when the app opens, then moves up to its place over the templates and
stays there. A click or a key sends it on; opening a file at once skips it (`sa-ui-start/src/welcome.rs`).

## Glass and log out (24 December 2026)

Settings: Look (Same as the Mac, Light, Dark), Liquid Glass (always on, no switch) in seven colours or the writer's own, and Log in / Log out
for Claude and ChatGPT (View > Light or Dark, Agent > Log In or Log Out…). The glass is drawn by
`sa_kit::area`: use it for every part of the window that lies under the rest, never `rect_filled(…, p.panel)`.

## AI Suite

`tools/make_windows.sh` also writes `dist/suite/`: the zip and picture AI Suite installs from. They go into a release of
this repository tagged `v<version>-<first 8 of the commit>`, and the entry into `suite.json` of `Adzimmm/AI-Suite`
(the format: `adzim/SUITE-FORMAT.md` in PremiereAI's repository). The setup and the disk image are in `v<version>`.

## The app's own set of templates

Sixteen, in `crates/sa-session/src/set.txt`: written for this app, in English and Malay, so every installer has them. They
stand first in the group Templates, in the language of the app, and cannot be removed. How a line is read is at the top of the file.

## Own templates

On the first screen, under the four of the app, with the same look: Final Draft templates (`.fdxt`, or a zip of them; dropping works too) are copied to `Templates` in
the app's own folder. Beats of the first outline level become Acts, the others Idea Cards; outline text that repeats
them is left out. Final Draft's own templates are its property: never put them in this repository or in a release.

## Windows graphics

DirectX 12 first (`apps/scriptai/src/graphics.rs`), as in the other apps of the family: up to 0.1.1 wgpu could
take Vulkan, and the window was reported to flicker on a PC. That Vulkan was the cause is likely, not proven. `SHOT_STEADY=1` with any `shots` example checks that a screen stands still at Windows' scales.

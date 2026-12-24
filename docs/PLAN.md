# State of the build (24 December 2026)

Working and installed: Start, writing page, Script Map, Scenes, Assistant, Import, Export, Script Info and versions,
Settings, Board and Storyline, Breakdown and Shot List, Characters, English and Malay (`tools/strings.py` lists texts with
no Malay line).

Tried in the real app: typing, Tab/Return flow, ⌘S, recovery after kill -9, opening a .fountain from Finder, Malay,
Continue with the real Claude, a 99-page script, 0% CPU at rest.

Not proven: the last click of the first Save dialog and of Export in the real window; FDX in the real Final Draft; imports
of real PDFs; page counts against Final Draft; XLSX/DOCX in the real apps; Claude's quota message; sign-in; the planning
screens' AI and most features with the real programs; Send to the other apps; accented input with a real keyboard.

Next ideas: text put in by accessibility tools (AXSelectedText) is ignored by the page; ⌥1-⌥3 to pick an option; "Ask
again" on the page; Find "only this character".
Decisions: the AI has no tools and no MCP (text in, JSON out); paragraph text never holds a line break.

## Windows port (started 24 December 2026)

Repository: github.com/Adzimmm/scriptai (private). Loop: `cargo check --target x86_64-pc-windows-msvc` on the Mac, then
`.github/workflows/windows.yml` builds, tests, photographs the running app and makes the installer (Inno Setup).

- [ ] sa-ai: `pipes.rs` (sockets + process group on macOS; pipes + threads + job object on Windows), finding `claude` and
      `codex` on Windows without going through .cmd files, the environment they need, `Runner::sign_out`
- [ ] folders through `dirs` (Documents/ScriptAI, %APPDATA%\ScriptAI); sa-file without inodes
- [ ] sa-kit: Segoe UI Variable, icons from Segoe Fluent Icons / MDL2, "⌘⇧S" shown as "Ctrl+Shift+S"
- [ ] sa-text: PDF text without PDFKit (feature `portable-pdf`, so that the Mac can run its tests)
- [ ] app: `system.rs` instead of `mac.rs`; a menu bar drawn by the app where there is no system one; exe icon
- [ ] Log out / Log in rows for Claude and ChatGPT in Settings and in the Assistant's menu

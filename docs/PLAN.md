# State of the build

Phase 1 engine crates are done and tested: sa-model, sa-element, sa-page, sa-file, sa-fdx, sa-text, sa-pdf, sa-office,
sa-ai, sa-session, sa-kit. Icon: `adzim/brand/ScriptAI.icns` (final-A).
Screens being built: sa-canvas, sa-ui-main, sa-ui-assist, sa-ui-start + sa-ui-files. `apps/scriptai` connects them.

Then: connect, test the real app (SCRIPTAI_HOME and SCRIPTAI_OUT point at a scratch folder), `adzim/make_app.sh`,
Malay table `crates/sa-kit/src/bm.tsv`, README. Then Phase 2 screens in sa-ui-plan (Board, Breakdown, Characters).

Not proven: FDX in the real Final Draft, imports of real PDFs, page counts against Final Draft, XLSX/DOCX in the real
apps, Claude's real quota message, sign-in.
Decisions: the AI has no tools and no MCP (text in, JSON out); paragraph text never holds a line break.

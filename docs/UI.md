# Drawing ScriptAI's screens

Read `crates/sa-kit/src/*.rs` first and look at `target/shots/kit-light.png`: every screen is made from that kit. The
`lib.rs` of your crate is the contract with the app; keep its public names and signatures (you may add). Session
methods are in `crates/sa-session/src`. `Session::sample()` is the script to draw with.

The writer said: modern, and it must not look AI-made. Think of the best Mac tools for writers (iA Writer, Ulysses,
Highland, Things). So:

* The wireframes give the content and the order, **not the look**. Their boxes, tinted cards and numbered dots are not
  wanted. Use space, alignment, weight and hairlines instead of boxes. No box inside a box. No row of equal cards.
* Colour only says who is acting (`Who`). Everything else is ink on neutral grey. At most one Primary button in view.
* One type size does most of the work: 13 pt; second lines 12 or 11 pt in ink2. Weight before size. No all-capitals
  labels, no letter-spaced labels. Script words (headings, names, lines) may be in Courier when they are quoted text.
* Paddings from 4, 8, 12, 16, 24. Things in a column share one left edge, numbers one right edge.
* No emoji, sparkles, gradients, glow, pill badges, coloured side stripes, decorative icons beside every label.
* Everything quiet until the pointer is on it. Row actions appear on hover, and also in the right-click menu.
* Plain, short English in `tr("…")` / `trf("…{}…", &[&x])` (literal strings only). A button says what it does.
  Tooltips give the shortcut. Empty states say in one line what will be here.
* Light and dark both. Names and texts can be long: cut with "…" (`line`), never overlap or push things off screen.
* Reachable with the keyboard; every control has a name for VoiceOver (the shot test checks this).
* A 120 page script must stay smooth: draw only what is visible, never lay out or search the whole script each frame
  (the session's derived data is cached; keep your own caches keyed by `s.revision()`). Call `request_repaint` only
  while something moves.
* Never keep script text of your own that can go stale; read it from the session.

See your work: write `examples/shots.rs` in your crate with `sa_kit::shot::Shot` (sizes 1280x800 for whole windows, the
panel's own size otherwise; keys, clicks and drags can be played first) writing to `target/shots/<crate>/…png`, run it
with `cargo run -p <crate> --example shots`, look at every picture with the Read tool, be hard on it, and improve at
least twice. Look at light and dark, an empty script, a very long title, a narrow window, hover, open menus.
Test behaviour with egui_kittest-free unit tests where logic is separate, and through `Shot::run` with a session
inspected afterwards where it is not.
Never run `cargo run -p scriptai` (the real window is the writer's screen).

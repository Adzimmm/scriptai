//! Draw a screen to a PNG with no window, and press keys or click in it first. For examples and tests.
//!
//! ```ignore
//! sa_kit::shot::Shot::new(1280.0, 800.0).dark(false).run("out.png", |ui| my_screen(ui, &mut state));
//! ```

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Ui, vec2};
use std::path::Path;

/// What happens before the picture, one a frame.
pub enum Do {
    Text(&'static str),
    Key(Key, Modifiers),
    Click(Pos2),
    DoubleClick(Pos2),
    Move(Pos2),
    /// Press at the first point and let go at the second.
    Drag(Pos2, Pos2),
    /// Press and move, without letting go: shows a drag under way.
    Hold(Pos2, Pos2),
    Scroll(Pos2, f32),
    /// Let time pass (animations).
    Wait,
}

pub struct Shot {
    size: egui::Vec2,
    dark: bool,
    steps: Vec<Do>,
}

impl Shot {
    pub fn new(w: f32, h: f32) -> Self {
        Shot { size: vec2(w, h), dark: false, steps: Vec::new() }
    }
    pub fn dark(mut self, dark: bool) -> Self {
        self.dark = dark;
        self
    }
    pub fn then(mut self, step: Do) -> Self {
        self.steps.push(step);
        self
    }

    /// Draws at 2 pixels a point and writes the PNG (folders are made).
    pub fn run<'a>(self, to: impl AsRef<Path>, mut draw: impl FnMut(&mut Ui) + 'a) {
        let dark = self.dark;
        let mut h = egui_kittest::Harness::builder()
            .with_size(self.size)
            .with_pixels_per_point(2.0)
            .allow_missing_glyphs()
            .wgpu()
            .build_ui(move |ui| {
                crate::setup(ui.ctx(), dark);
                draw(ui);
            });
        h.run_steps(3);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for s in self.steps {
            let events: Vec<Vec<Event>> = match s {
                Do::Text(t) => t.chars().map(|c| vec![Event::Text(c.to_string())]).collect(),
                Do::Key(key, modifiers) => [true, false]
                    .map(|pressed| vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }])
                    .into(),
                Do::Click(p) => vec![vec![Event::PointerMoved(p)], vec![button(p, true)], vec![button(p, false)]],
                Do::DoubleClick(p) => vec![
                    vec![Event::PointerMoved(p)],
                    vec![button(p, true)],
                    vec![button(p, false)],
                    vec![button(p, true)],
                    vec![button(p, false)],
                ],
                Do::Move(p) => vec![vec![Event::PointerMoved(p)]],
                Do::Drag(a, b) | Do::Hold(a, b) => {
                    let mut v = vec![vec![Event::PointerMoved(a)], vec![button(a, true)]];
                    v.extend((1..=6).map(|i| vec![Event::PointerMoved(a + (b - a) * (i as f32 / 6.0))]));
                    if matches!(s, Do::Drag(..)) {
                        v.push(vec![button(b, false)]);
                    }
                    v
                }
                Do::Scroll(p, y) => vec![
                    vec![Event::PointerMoved(p)],
                    vec![Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, y),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: Modifiers::NONE,
                    }],
                ],
                Do::Wait => vec![vec![]; 20],
            };
            for frame in events {
                let m =
                    if let Some(Event::Key { modifiers, .. }) = frame.first() { *modifiers } else { Modifiers::NONE };
                h.input_mut().events.push(Event::ModifiersChanged(m));
                h.input_mut().events.extend(frame);
                h.step();
            }
        }
        h.run_steps(12);
        if std::env::var_os("SHOT_STEADY").is_some() {
            steady(&mut h, to.as_ref());
            return;
        }
        let image = h.render().expect("draw the screen");
        if let Some(d) = to.as_ref().parent() {
            std::fs::create_dir_all(d).expect("make the folder");
        }
        image.save(to).expect("write the picture");
    }
}

/// With `SHOT_STEADY` set: does the screen stand still when nothing happens? At the scales Windows has, a size that is
/// rounded one way and then the other makes it flicker. Says where the frames differ.
fn steady(h: &mut egui_kittest::Harness<'_>, name: &Path) {
    let name = name.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    for scale in [1.0, 1.25, 1.5, 1.75] {
        h.set_pixels_per_point(scale);
        h.run_steps(12);
        let frame = |h: &mut egui_kittest::Harness<'_>| {
            h.step();
            h.output().shapes.iter().map(|s| format!("{s:?}")).collect::<Vec<_>>()
        };
        let mut before = frame(h);
        let (mut changes, mut first) = (0, None);
        for _ in 0..30 {
            let now = frame(h);
            if now != before {
                changes += 1;
                let i = now.iter().zip(&before).position(|(a, b)| a != b).unwrap_or(now.len().min(before.len()));
                first.get_or_insert_with(|| {
                    let cut = |v: &[String]| v.get(i).map(|s| s.chars().take(260).collect::<String>());
                    format!(
                        "{} and {} shapes, number {i}: {:?} / {:?}",
                        before.len(),
                        now.len(),
                        cut(&before),
                        cut(&now)
                    )
                });
            }
            before = now;
        }
        println!("{name} at {scale}: {changes} changes in 30 frames. {}", first.unwrap_or_default());
    }
}

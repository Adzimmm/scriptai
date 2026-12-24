//! The Storyline's numbers: where each scene and Act begins and ends, in pages or minutes.

use sa_model::Act;
use sa_page::LINES;
use sa_session::Session;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    #[default]
    Pages,
    Minutes,
}

/// The script measured in one unit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measure {
    /// For each scene, its start and end.
    pub scenes: Vec<(f32, f32)>,
    /// The end of the script.
    pub end: f32,
    /// How much of the unit one page is.
    pub page: f32,
}

impl Measure {
    pub fn new(s: &Session, unit: Unit) -> Measure {
        let (scenes, pages) = pages(s);
        if unit == Unit::Pages {
            return Measure { scenes, end: pages, page: 1.0 };
        }
        let total = s.total_seconds() / 60.0;
        let mut at = total - s.scene_seconds().iter().sum::<f32>() / 60.0;
        let scenes = s.scene_seconds().iter().map(|x| {
            let from = at;
            at += x / 60.0;
            (from, at)
        });
        let scenes = scenes.collect();
        // a script with hardly anything in it says nothing about its pace: a page a minute
        let page = if pages > 0.5 && total > 0.1 { total / pages } else { 1.0 };
        Measure { scenes, end: total, page }
    }
}

/// Each scene from its Scene Heading to the next one, and the length of the script, in pages.
fn pages(s: &Session) -> (Vec<(f32, f32)>, f32) {
    let l = s.layout();
    let row = |page: usize, line: usize| {
        page as f32 + l.pages[page].lines.get(line).map_or(0.0, |x| f32::from(x.row)) / f32::from(LINES)
    };
    let last = l.pages.len() - 1;
    let used = l.pages[last].lines.last().map_or(0.0, |x| f32::from(x.row) + 1.0);
    let end = last as f32 + used / f32::from(LINES);
    let start = |para: usize| l.starts.get(para).map_or(end, |&(p, n)| row(p as usize, n as usize));
    (s.scenes().iter().map(|x| (start(x.paras.start), start(x.paras.end))).collect(), end)
}

/// Start and end of each Act, one after the other, in the unit.
pub fn acts(list: &[Act], page: f32) -> Vec<(f32, f32)> {
    let mut at = 0.0;
    let one = |a: &Act| {
        let from = at;
        at += a.pages.max(0.0) * page;
        (from, at)
    };
    list.iter().map(one).collect()
}

/// The target of an Act, in pages, when its end is dragged to `at`: whole eighths, at least one.
pub fn target(from: f32, at: f32, page: f32) -> f32 {
    (((at - from) / page * 8.0).round() / 8.0).max(0.125)
}

/// Before which scene a scene lands when it is let go at `at`: the nearest end of a block.
pub fn landing(scenes: &[(f32, f32)], at: f32) -> usize {
    scenes.iter().take_while(|(a, b)| at > (a + b) / 2.0).count()
}

/// The distance between two numbers on the ruler, so that they are `room` points apart or more.
pub fn step(points: f32, room: f32) -> f32 {
    let steps = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0];
    steps.into_iter().find(|n| n * points >= room).unwrap_or(1000.0)
}

/// Three Acts for a script this long: a quarter, a half, a quarter.
pub fn three(pages: f32) -> [f32; 3] {
    let whole = pages.ceil().max(4.0);
    let one = (whole * 2.0).round() / 8.0;
    [one, whole - 2.0 * one, one]
}

#[cfg(test)]
mod tests {
    use super::*;
    use sa_model::{Element, Project};

    #[test]
    fn scenes_follow_each_other_and_fill_the_script() {
        let s = Session::sample();
        for unit in [Unit::Pages, Unit::Minutes] {
            let m = Measure::new(&s, unit);
            assert_eq!(m.scenes.len(), 3);
            assert_eq!(m.scenes[0].0, 0.0);
            for w in m.scenes.windows(2) {
                assert!((w[0].1 - w[1].0).abs() < 1e-4 && w[0].1 > w[0].0, "{unit:?} {m:?}");
            }
            assert!((m.scenes[2].1 - m.end).abs() < 1e-4);
        }
        let m = Measure::new(&s, Unit::Minutes);
        assert!((m.end * 60.0 - s.total_seconds()).abs() < 0.01);
        assert!((m.page * Measure::new(&s, Unit::Pages).end - m.end).abs() < 1e-3);
    }

    #[test]
    fn widths_are_the_real_lengths() {
        let s = Session::sample();
        let m = Measure::new(&s, Unit::Pages);
        for (x, row) in m.scenes.iter().zip(s.scene_rows()) {
            assert!(((x.1 - x.0) * 8.0 - row.eighths as f32).abs() <= 1.0, "{x:?} {}", row.eighths);
        }
    }

    #[test]
    fn text_before_the_first_scene_moves_it_along() {
        let mut p = Project::blank("x");
        p.paras = vec![p.para(Element::Action, "a. ".repeat(400)), p.para(Element::SceneHeading, "INT. A - DAY")];
        let m = Measure::new(&Session::new(p), Unit::Pages);
        assert!(m.scenes[0].0 > 0.3);
        let empty = Measure::new(&Session::new(Project::blank("y")), Unit::Minutes);
        assert!(empty.scenes.is_empty() && empty.page == 1.0 && empty.end == 0.0);
    }

    #[test]
    fn dragging_an_act_and_a_scene() {
        let list = [5.0, 3.75, 5.0].map(|pages| Act { pages, ..Act::default() });
        assert_eq!(acts(&list, 2.0), [(0.0, 10.0), (10.0, 17.5), (17.5, 27.5)]);
        assert_eq!(target(10.0, 20.1, 2.0), 5.0);
        assert_eq!(target(10.0, 2.0, 2.0), 0.125);
        let scenes = [(0.0, 5.0), (5.0, 9.0), (9.0, 14.0)];
        let lands: Vec<_> = [0.0, 2.4, 2.6, 7.1, 13.0, 99.0].iter().map(|x| landing(&scenes, *x)).collect();
        assert_eq!(lands, [0, 0, 1, 2, 3, 3]);
        assert_eq!(three(14.0).iter().sum::<f32>(), 14.0);
        assert_eq!((step(65.0, 40.0), step(9.0, 40.0), step(0.5, 40.0)), (1.0, 5.0, 100.0));
    }
}

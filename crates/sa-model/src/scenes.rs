use crate::{Element, Id, Para};
use std::ops::Range;

/// One scene, worked out from the paragraphs: from its Scene Heading to just before the next one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    /// The Scene Heading paragraph's id.
    pub id: Id,
    /// Paragraph indexes, the heading first.
    pub paras: Range<usize>,
    /// "1", "2", … or the fixed number.
    pub number: String,
}

/// Every scene in order. Text before the first Scene Heading belongs to none. Numbers count up; a scene with a fixed
/// number keeps it and does not use up a count, unless that number is itself a plain count.
pub fn scenes(paras: &[Para]) -> Vec<Scene> {
    let mut out: Vec<Scene> = Vec::new();
    let mut n = 0u32;
    for (i, p) in paras.iter().enumerate() {
        if p.element != Element::SceneHeading {
            continue;
        }
        if let Some(last) = out.last_mut() {
            last.paras.end = i;
        }
        let number = match p.scene.as_ref().and_then(|s| s.number.clone()).filter(|s| !s.trim().is_empty()) {
            Some(fixed) => {
                if let Ok(v) = fixed.trim().parse::<u32>() {
                    n = v;
                }
                fixed
            }
            None => {
                n += 1;
                n.to_string()
            }
        };
        out.push(Scene { id: p.id, paras: i..paras.len(), number });
    }
    out
}

/// The index in `scenes` of the scene that holds a paragraph.
pub fn scene_at(scenes: &[Scene], para: usize) -> Option<usize> {
    let i = scenes.partition_point(|s| s.paras.start <= para);
    i.checked_sub(1)
}

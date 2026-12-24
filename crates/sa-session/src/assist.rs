//! Between the script and the AI: builds the [`sa_ai::Request`] ("Will read") and turns the answer into suggestions.

use crate::Session;
use sa_ai::{Brain, Feature, Reply, Request};
use sa_model::Id;
use std::collections::HashMap;

/// What the panel shows under "Will read", before anything is sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadList {
    /// Numbers of the scenes sent in full.
    pub scenes: Vec<String>,
    /// Summaries of the other scenes go too.
    pub summaries: bool,
    /// The whole script ("Read all").
    pub all: bool,
    pub tokens: usize,
}

/// What the writer asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub feature: Feature,
    pub instruction: String,
    /// The Read all button.
    pub read_all: bool,
    /// Scenes the writer allowed after the AI asked for them.
    pub allowed: Vec<Id>,
    /// Scenes the writer refused.
    pub refused: Vec<Id>,
    pub history: Vec<(String, String)>,
}

/// A request ready to send, and what its keys stand for.
#[derive(Clone, Debug)]
pub struct Built {
    pub request: Request,
    pub reads: ReadList,
    /// The piece keys ("p12") and each paragraph's id and fingerprint when it was read.
    pub keys: HashMap<String, (Id, u64)>,
}

/// None when there is nothing to work on (Rewrite without a selection) or the script is Private. STUB.
pub fn build_request(s: &Session, a: &Asked) -> Option<Built> {
    let _ = (s, a);
    None
}

/// Turn an answer into suggestions; returns how many. Only paragraphs the AI really read can be touched. STUB.
pub fn take_reply(s: &mut Session, b: &Built, brain: Brain, r: &Reply) -> usize {
    let _ = (s, b, brain, r);
    0
}

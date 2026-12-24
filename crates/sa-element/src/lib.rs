//! What the app knows about the way scripts are written: Return and Tab, Autocomplete, Format Check, Time Estimate.

mod cast;
mod check;
mod complete;
mod flow;
mod heading;
mod time;

pub use cast::{CastMember, cast};
pub use check::{Issue, IssueKind, check};
pub use complete::{Completion, Memory, complete};
pub use flow::{AfterReturn, AfterTab, after_return, after_tab, recognise};
pub use heading::{Heading, cue_name, heading, next_part};
pub use time::{clock, seconds};

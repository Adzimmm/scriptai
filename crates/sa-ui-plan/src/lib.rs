//! The planning screens: Idea Board with the Storyline, Breakdown with the Shot List, Character Book.

mod ai;
mod board;
mod breakdown;
mod characters;
mod deck;
mod drafts;
// their pretend AI is a shell script
#[cfg(all(test, unix))]
mod fake;
mod lane;
mod parts;
mod pictures;
mod pointer;
mod shotlist;
mod storyline;
#[cfg(all(test, unix))]
mod tests;

pub use ai::Ai;
pub use board::Board;
pub use breakdown::Breakdown;
pub use characters::Characters;
pub use pictures::is_picture;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The cursor was moved: show the Script view and scroll to it.
    Reveal,
    /// Drop in a picture: the app opens the file dialog and calls [`Board::add_picture`].
    PickPicture,
    /// Write the .xlsx and open GridAI.
    SendToGridAi,
}

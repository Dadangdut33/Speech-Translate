mod burn_in;
mod delivery;
mod edits;
mod home;
mod panels;
#[cfg(test)]
mod tests;

pub(in crate::editor_window) use delivery::Delivery;
pub(in crate::editor_window) use edits::apply;

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::editor_window) enum Panel {
    Edit,
    Tracks,
    Style,
    Tools,
    Regroup,
    Deliver,
}

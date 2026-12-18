//! The bundled desktop UI (milestone m-3): the song window of the original, drawn from the
//! SVG art set `assets/ui` with egui, with the original's widget behavior
//! (docs/ui_spec.md). `model` holds the state and the events the engine must hear; `link`
//! turns them into the original panel's messages and the real-time player's commands and
//! takes the player's snapshot back into the panel (task-045); `session` opens songs and the
//! built-in kit; `behavior` is the widgets' interaction math; `app` is the window.

pub mod about;
pub mod app;
pub mod arpeggiator;
pub mod art;
pub mod audio;
pub mod behavior;
pub mod browser;
pub mod crash;
pub mod document;
mod drums;
pub mod error_box;
pub mod generator;
mod graphite_rack;
pub mod info;
pub mod key_help;
pub mod keys;
pub mod layout;
pub mod link;
pub mod live_macros;
pub mod logo_anim;
pub mod menu;
pub mod midi;
pub mod mod_info;
pub mod model;
pub mod palette;
mod pads;
mod scenes;
mod snapshot;
pub mod session;
pub mod settings;
mod user_bank;
pub mod shortcuts;
pub mod sidechain;
pub mod studio;
pub mod version;

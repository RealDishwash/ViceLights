//! ViceLights: Windows Dynamic Lighting devices (monitors, keyboards, mice, cases) follow GTA VI.
//!
//! The script (on the game's script thread) only reads the game's state into [`plugin::STATE`]. A thread of its own
//! drives the lights, so a slow device can never hold up a frame.

pub mod config;
pub mod scene;

#[cfg(windows)]
mod lights;
#[cfg(windows)]
mod plugin;

#![forbid(unsafe_code)]

mod clicks;
mod colors;
#[path = "../desktop_input/mod.rs"]
pub mod desktop_input;
mod entries;
mod hover;
mod lenses;
mod linear;
mod picture;
mod pointer;
mod press;
mod press_scale;
mod radial;
mod segments;
mod sliders;
mod steps;
mod switches;
mod tabs;
mod time;
mod typing;
mod vertical;

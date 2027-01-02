#![forbid(unsafe_code)]
//! Everything except the window: text, Fountain and Markdown rules, layout, painting, files.
pub mod config;
pub mod editor;
pub mod file;
pub mod font;
pub mod md;
pub mod pages;
pub mod pdf;
pub mod script;
pub mod style;
pub mod table;
pub mod text;
pub mod view;

//! UniBridge: Leptos screens over an Axum and SQLite server.
#![recursion_limit = "512"]

pub mod api;
pub mod app;
pub mod bridge;
pub mod catalog;
pub mod components;
pub mod i18n;
pub mod icon_paths;
pub mod model;
pub mod pages;
#[cfg(feature = "ssr")]
pub mod server;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(app::App);
}

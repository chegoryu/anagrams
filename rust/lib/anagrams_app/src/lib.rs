//! The anagrams web UI: a Leptos app rendered on the server and hydrated in the browser,
//! and the search API it uses to stream matches from the server.

pub mod api;
mod app;
#[cfg(target_arch = "wasm32")]
mod client;
mod form;
pub mod messages;
mod search;

pub use app::{App, shell};

/// Base name of the WebAssembly bundle files (`<name>.js` and `<name>_bg.wasm`).
pub const OUTPUT_NAME: &str = "anagrams_app";

/// URL path directory the WebAssembly bundle is served from.
pub const PKG_DIR: &str = "pkg";

/// Entry point of the WebAssembly bundle, called by the hydration script of [`shell`].
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(App);
}

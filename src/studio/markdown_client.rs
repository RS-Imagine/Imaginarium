//! On-demand browser rendering. HTML still comes from the shared Markdown renderer.
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen]
pub fn analyze_markdown(source: &str, count: bool, private_media: bool) -> String {
    if count {
        crate::word_count::editor_label(source)
    } else {
        crate::markdown::render_live(source, private_media).html
    }
}

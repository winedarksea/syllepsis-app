//! A PDF text-extractor compiled to WASM and run by the Syllepsis plugin host as an
//! `import_source`. It demonstrates the import hook: given the raw bytes of a `.pdf`, it returns
//! the document's plain text and each page's span in it, which the host feeds into the existing
//! text-import preview→chunk→commit pipeline so the user can split it into notes that remember
//! their pages.

mod page_text;

use extism_pdk::*;
use lopdf::Document;
use serde::Serialize;

#[derive(Serialize)]
struct ImportOutput {
    text: String,
    /// Byte span of each page in `text`, so the host can label notes with page numbers.
    pages: Vec<page_text::PageSpan>,
}

#[plugin_fn]
pub fn import(data: Vec<u8>) -> FnResult<Json<ImportOutput>> {
    let doc = Document::load_mem(&data)?;
    // Pages are keyed by page number; iterate in order so the extracted text reads top-to-bottom.
    let mut page_numbers: Vec<u32> = doc.get_pages().keys().copied().collect();
    page_numbers.sort_unstable();
    let pages = page_numbers
        .into_iter()
        .map(|number| (number, doc.extract_text(&[number])));
    let assembled = page_text::assemble_page_texts(pages);
    Ok(Json(ImportOutput {
        text: assembled.text,
        pages: assembled.pages,
    }))
}

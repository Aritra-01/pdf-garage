//! Additional PDF Garage tool implementations.
//!
//! Page-structure operations, metadata, stamping, sanitising, and text
//! import/export. Everything here runs on the same pure-Rust engine as
//! `engine.rs` and therefore compiles to WebAssembly unchanged.

use crate::engine::{
    ensure_font, escape_text, media_box, oid, open, page_id, page_numbers_of, save,
};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat};

pub type Res<T> = Result<T, String>;

// ---------------------------------------------------------------------------
// Page tree helpers
// ---------------------------------------------------------------------------

fn catalog_id(doc: &Document) -> Res<ObjectId> {
    doc.trailer
        .get(b"Root")
        .ok()
        .and_then(|object| object.as_reference().ok())
        .ok_or_else(|| "This PDF has no document catalog.".to_string())
}

/// Collapse any nested page tree into a single `/Pages` node and return the
/// page object ids in order. Almost every structural tool starts here, because
/// a flat tree makes reordering and deletion unambiguous.
pub fn flatten_pages(doc: &mut Document) -> Res<Vec<ObjectId>> {
    let ordered: Vec<ObjectId> = doc.get_pages().values().copied().collect();
    if ordered.is_empty() {
        return Err("This PDF has no pages.".to_string());
    }

    let root = doc.add_object(Object::Dictionary(Dictionary::new()));
    let mut tree = Dictionary::new();
    tree.set("Type", "Pages");
    tree.set(
        "Kids",
        Object::Array(ordered.iter().map(|&id| Object::Reference(id)).collect()),
    );
    tree.set("Count", ordered.len() as i64);
    doc.objects.insert(root, Object::Dictionary(tree));

    for &id in &ordered {
        if let Ok(dict) = doc.get_dictionary_mut(id) {
            dict.set("Type", "Page");
            dict.set("Parent", root);
        }
    }

    let catalog = catalog_id(doc)?;
    doc.get_dictionary_mut(catalog)
        .map_err(|e| format!("Catalog error: {e}"))?
        .set("Pages", root);

    Ok(ordered)
}

fn set_page_order(doc: &mut Document, order: &[ObjectId]) -> Res<()> {
    let catalog = catalog_id(doc)?;
    let root = doc
        .get_dictionary(catalog)
        .ok()
        .and_then(|dict| dict.get(b"Pages").ok())
        .and_then(|object| object.as_reference().ok())
        .ok_or_else(|| "This PDF has no page tree.".to_string())?;

    let tree = doc
        .get_dictionary_mut(root)
        .map_err(|e| format!("Page tree error: {e}"))?;
    tree.set(
        "Kids",
        Object::Array(order.iter().map(|&id| Object::Reference(id)).collect()),
    );
    tree.set("Count", order.len() as i64);
    Ok(())
}

/// Resolve a page-number list against a document, preserving the given order
/// and ignoring numbers that do not exist.
fn pick_pages(doc: &Document, wanted: &[u32]) -> Vec<ObjectId> {
    let map = doc.get_pages();
    let mut out = Vec::new();
    for number in wanted {
        if let Some(&id) = map.get(number) {
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Extract / divide / reverse / organise
// ---------------------------------------------------------------------------

/// Keep only the listed pages, in the listed order.
pub fn extract_pages(bytes: &[u8], wanted: &[u32]) -> Res<Vec<u8>> {
    if wanted.is_empty() {
        return Err("Choose at least one page to keep.".to_string());
    }
    let mut doc = open(bytes)?;
    let all_pages = flatten_pages(&mut doc)?;

    // Resolve the requested order against object ids up front: page *numbers*
    // shift as soon as anything is removed.
    let kept = {
        let map = doc.get_pages();
        let mut kept: Vec<ObjectId> = Vec::new();
        for number in wanted {
            if let Some(&id) = map.get(number) {
                if !kept.contains(&id) {
                    kept.push(id);
                }
            }
        }
        kept
    };
    if kept.is_empty() {
        return Err("None of those page numbers exist in this PDF.".to_string());
    }

    set_page_order(&mut doc, &kept)?;
    for id in all_pages {
        if !kept.contains(&id) {
            doc.objects.remove(&id);
        }
    }

    doc.renumber_objects();
    save(&mut doc)
}

/// Split into chunks of `per_file` pages, delivered as separate documents.
pub fn divide_pages(bytes: &[u8], per_file: usize) -> Res<Vec<(String, Vec<u8>)>> {
    let per_file = per_file.max(1);
    let mut doc = open(bytes)?;
    flatten_pages(&mut doc)?;
    let total = doc.get_pages().len();
    if total == 0 {
        return Err("This PDF has no pages.".to_string());
    }

    let mut outputs = Vec::new();
    let mut start = 1usize;
    while start <= total {
        let end = (start + per_file - 1).min(total);
        let mut piece = doc.clone();

        let drop: Vec<u32> = (1..=total as u32)
            .filter(|number| *number < start as u32 || *number > end as u32)
            .collect();
        if !drop.is_empty() {
            piece.delete_pages(&drop);
        }
        piece.renumber_objects();

        let name = if start == end {
            format!("pages/page-{start}.pdf")
        } else {
            format!("pages/pages-{start}-{end}.pdf")
        };
        outputs.push((name, save(&mut piece)?));
        start = end + 1;
    }

    Ok(outputs)
}

/// Reverse the order of every page.
pub fn reverse_pages(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let mut order = flatten_pages(&mut doc)?;
    order.reverse();
    set_page_order(&mut doc, &order)?;
    doc.renumber_objects();
    save(&mut doc)
}

/// Reorder pages using an explicit list such as `3,1,2`.
pub fn organize_pages(bytes: &[u8], order: &[u32]) -> Res<Vec<u8>> {
    if order.is_empty() {
        return Err("Give the new page order, for example 3,1,2.".to_string());
    }
    let mut doc = open(bytes)?;
    flatten_pages(&mut doc)?;

    let picked = pick_pages(&doc, order);
    if picked.is_empty() {
        return Err("None of those page numbers exist in this PDF.".to_string());
    }
    if picked.len() != order.len() {
        return Err(format!(
            "Only {} of the {} page numbers in that order exist in this PDF.",
            picked.len(),
            order.len()
        ));
    }

    set_page_order(&mut doc, &picked)?;
    doc.renumber_objects();
    save(&mut doc)
}
pub fn add_blank_pages(bytes: &[u8], count: usize, at_start: bool) -> Res<Vec<u8>> {
    let count = count.clamp(1, 500);
    let mut doc = open(bytes)?;
    let mut order = flatten_pages(&mut doc)?;

    let reference = media_box(&doc, order[0]);
    let catalog = catalog_id(&doc)?;
    let root = doc
        .get_dictionary(catalog)
        .ok()
        .and_then(|dict| dict.get(b"Pages").ok())
        .and_then(|object| object.as_reference().ok())
        .ok_or_else(|| "This PDF has no page tree.".to_string())?;

    let mut blanks = Vec::new();
    for _ in 0..count {
        let id = doc.add_object(Object::Dictionary(Dictionary::new()));
        let mut page = Dictionary::new();
        page.set("Type", "Page");
        page.set("Parent", root);
        page.set(
            "MediaBox",
            Object::Array(vec![
                Object::Real(reference[0] as f32),
                Object::Real(reference[1] as f32),
                Object::Real(reference[2] as f32),
                Object::Real(reference[3] as f32),
            ]),
        );
        page.set("Resources", Object::Dictionary(Dictionary::new()));
        doc.objects.insert(id, Object::Dictionary(page));
        blanks.push(id);
    }

    if at_start {
        blanks.extend(order);
        order = blanks;
    } else {
        order.extend(blanks);
    }

    set_page_order(&mut doc, &order)?;
    doc.renumber_objects();
    save(&mut doc)
}

/// True when a content stream cannot put any visible mark on the page.
///
/// A page whose stream only sets up text state and shows an empty string is
/// blank; one that draws a rectangle, an image or real glyphs is not.
fn content_is_blank(content: &[u8]) -> bool {
    let text = String::from_utf8_lossy(content);

    // Any non-empty string shown with Tj or ' counts as visible text.
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'(' {
            // Read the literal string, honouring escapes.
            let mut end = index + 1;
            let mut escaped = false;
            let mut has_visible = false;
            while end < bytes.len() {
                let byte = bytes[end];
                if escaped {
                    if !(byte as char).is_whitespace() {
                        has_visible = true;
                    }
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b')' {
                    break;
                } else if !(byte as char).is_whitespace() {
                    has_visible = true;
                }
                end += 1;
            }
            if has_visible {
                return false;
            }
            index = end;
        }
        index += 1;
    }

    // Hex strings can hold text too.
    if let Some(start) = text.find('<') {
        if let Some(len) = text[start..].find('>') {
            let body: String = text[start + 1..start + len]
                .chars()
                .filter(|c| c.is_ascii_hexdigit())
                .collect();
            if body.chars().any(|c| c != '0') {
                return false;
            }
        }
    }

    // Any drawing or painting operator means something is visible.
    const DRAWING_OPS: [&str; 16] = [
        " Do", " re", " sh", " S ", " s ", " f ", " F ", " B ", " b ", " l ", " c ", " v ",
        " y ", " m ", "\nS\n", "\nf\n",
    ];
    let padded = format!(" {text} ");
    if DRAWING_OPS.iter().any(|op| padded.contains(op)) {
        // `q`/`Q`/`cm` alone are not marks, and neither is `re` used only for a
        // clip. Treat a clip-only stream as blank.
        let without_clip = padded
            .replace(" W n ", " ")
            .replace(" W* n ", " ")
            .replace(" re ", " ");
        if DRAWING_OPS.iter().any(|op| without_clip.contains(op)) {
            return false;
        }
    }

    true
}

/// Remove pages that carry no visible content.
pub fn remove_blank_pages(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let order = flatten_pages(&mut doc)?;

    let mut blank_numbers = Vec::new();
    for (index, &id) in order.iter().enumerate() {
        let content = doc.get_page_content(id);
        if content_is_blank(&content) {
            blank_numbers.push((index + 1) as u32);
        }
    }

    if blank_numbers.is_empty() {
        return Err("No blank pages were found in this PDF.".to_string());
    }
    if blank_numbers.len() == order.len() {
        return Err("Every page looks blank — nothing was removed.".to_string());
    }

    doc.delete_pages(&blank_numbers);
    doc.renumber_objects();
    save(&mut doc)
}

// ---------------------------------------------------------------------------
// Interleave
// ---------------------------------------------------------------------------

/// Build one document by pulling pages out of several sources in a custom order.
fn compose(sources: &[Document], picks: &[(usize, ObjectId)]) -> Res<Document> {
    let mut out = Document::with_version("1.7");
    let mut next_id = 1u32;
    let mut page_ids = Vec::new();
    let mut maps: Vec<std::collections::HashMap<ObjectId, ObjectId>> = Vec::new();

    for source in sources {
        let mut ids: Vec<ObjectId> = source.objects.keys().copied().collect();
        ids.sort_by_key(|id| (id.0, id.1));
        let mut map = std::collections::HashMap::new();
        for old in ids {
            map.insert(old, oid(next_id));
            next_id += 1;
        }
        maps.push(map);
    }

    // Copy every object with remapped references.
    for (index, source) in sources.iter().enumerate() {
        for (old_id, object) in source.objects.iter() {
            let Some(&new_id) = maps[index].get(old_id) else {
                continue;
            };
            let mut object = object.clone();
            remap(&mut object, &maps[index]);
            out.objects.insert(new_id, object);
        }
    }

    for (source_index, page) in picks {
        if let Some(&mapped) = maps[*source_index].get(page) {
            page_ids.push(mapped);
        }
    }
    if page_ids.is_empty() {
        return Err("None of those pages could be copied.".to_string());
    }

    let pages_id = oid(next_id);
    next_id += 1;

    for &id in &page_ids {
        if let Ok(dict) = out.get_dictionary_mut(id) {
            dict.set("Type", "Page");
            dict.set("Parent", pages_id);
        }
    }

    let mut tree = Dictionary::new();
    tree.set("Type", "Pages");
    tree.set(
        "Kids",
        Object::Array(page_ids.iter().map(|&id| Object::Reference(id)).collect()),
    );
    tree.set("Count", page_ids.len() as i64);
    out.objects.insert(pages_id, Object::Dictionary(tree));

    let catalog = oid(next_id);
    let mut dict = Dictionary::new();
    dict.set("Type", "Catalog");
    dict.set("Pages", pages_id);
    out.objects.insert(catalog, Object::Dictionary(dict));

    out.trailer.set("Root", catalog);
    out.max_id = next_id;
    out.renumber_objects();
    Ok(out)
}

fn remap(object: &mut Object, map: &std::collections::HashMap<ObjectId, ObjectId>) {
    match object {
        Object::Reference(id) => {
            if let Some(new) = map.get(id) {
                *id = *new;
            }
        }
        Object::Array(items) => items.iter_mut().for_each(|item| remap(item, map)),
        Object::Dictionary(dict) => dict.iter_mut().for_each(|(_, value)| remap(value, map)),
        Object::Stream(stream) => stream.dict.iter_mut().for_each(|(_, value)| remap(value, map)),
        _ => {}
    }
}

/// Interleave the pages of two PDFs: A1, B1, A2, B2, …
pub fn alternate_merge(bytes: &[u8], append_bytes: &[u8]) -> Res<Vec<u8>> {
    let mut first = open(bytes)?;
    let mut second = open(append_bytes)?;
    let first_pages = flatten_pages(&mut first)?;
    let second_pages = flatten_pages(&mut second)?;

    let mut picks: Vec<(usize, ObjectId)> = Vec::new();
    let longest = first_pages.len().max(second_pages.len());
    for index in 0..longest {
        if let Some(&page) = first_pages.get(index) {
            picks.push((0, page));
        }
        if let Some(&page) = second_pages.get(index) {
            picks.push((1, page));
        }
    }

    let mut doc = compose(&[first, second], &picks)?;
    save(&mut doc)
}

// ---------------------------------------------------------------------------
// Crop
// ---------------------------------------------------------------------------

/// Apply a uniform crop margin (in points) to every page.
pub fn crop_pages(bytes: &[u8], top: f64, right: f64, bottom: f64, left: f64) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let order = flatten_pages(&mut doc)?;

    for id in order {
        let [x0, y0, x1, y1] = media_box(&doc, id);
        let crop = [
            x0 + left.max(0.0),
            y0 + bottom.max(0.0),
            x1 - right.max(0.0),
            y1 - top.max(0.0),
        ];
        if crop[2] - crop[0] < 18.0 || crop[3] - crop[1] < 18.0 {
            return Err("That crop leaves less than a quarter-inch of page.".to_string());
        }
        if let Ok(dict) = doc.get_dictionary_mut(id) {
            dict.set(
                "CropBox",
                Object::Array(vec![
                    Object::Real(crop[0] as f32),
                    Object::Real(crop[1] as f32),
                    Object::Real(crop[2] as f32),
                    Object::Real(crop[3] as f32),
                ]),
            );
        }
    }

    save(&mut doc)
}

// ---------------------------------------------------------------------------
// N-up / booklet imposition
// ---------------------------------------------------------------------------

/// Place several source pages onto each new sheet using form XObjects.
pub fn n_up(bytes: &[u8], per_sheet: usize, margin: f64) -> Res<Vec<u8>> {
    let per_sheet = per_sheet.clamp(2, 16);
    let mut doc = open(bytes)?;
    let order = flatten_pages(&mut doc)?;

    // Columns/rows that best tile the requested count.
    let columns = match per_sheet {
        2 => 2,
        3 | 4 => 2,
        5 | 6 | 8 | 9 => 3,
        _ => 4,
    };
    let rows = (per_sheet + columns - 1) / columns;

    // Build a form XObject for every source page.
    let mut forms: Vec<(ObjectId, f64, f64)> = Vec::new();
    for &page in &order {
        let [x0, y0, x1, y1] = media_box(&doc, page);
        let width = (x1 - x0).abs();
        let height = (y1 - y0).abs();
        let content = doc.get_page_content(page);

        let mut dict = Dictionary::new();
        dict.set("Type", "XObject");
        dict.set("Subtype", "Form");
        dict.set(
            "BBox",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Real(width as f32),
                Object::Real(height as f32),
            ]),
        );
        dict.set("Resources", Object::Dictionary(crate::engine::effective_resources(&doc, page)));

        let id = doc.add_object(Object::Stream(Stream::new(dict, content)));
        forms.push((id, width, height));
    }

    // Sheet geometry, taken from the first original page.
    let [sx0, sy0, sx1, sy1] = media_box(&doc, order[0]);
    let sheet_w = (sx1 - sx0).abs().max(200.0);
    let sheet_h = (sy1 - sy0).abs().max(200.0);

    let cell_w = (sheet_w - margin * 2.0) / columns as f64;
    let cell_h = (sheet_h - margin * 2.0) / rows as f64;

    let root_id = {
        let catalog = catalog_id(&doc)?;
        doc.get_dictionary(catalog)
            .ok()
            .and_then(|dict| dict.get(b"Pages").ok())
            .and_then(|object| object.as_reference().ok())
            .ok_or_else(|| "This PDF has no page tree.".to_string())?
    };
    let _ = root_id;

    let mut sheet_ids: Vec<ObjectId> = Vec::new();

    let pages_root = oid(doc.max_id + 1);
    doc.max_id += 1;

    for chunk in forms.chunks(per_sheet) {
        let mut content = String::new();
        // White background so overlapping cells look intentional.
        content.push_str(&format!("q 1 1 1 rg 0 0 {sheet_w:.3} {sheet_h:.3} re f Q\n"));

        for (slot, (form_id, width, height)) in chunk.iter().enumerate() {
            let column = slot % columns;
            let row = slot / columns;
            let scale = (cell_w / width).min(cell_h / height).min(1.0);
            let draw_w = width * scale;
            let draw_h = height * scale;
            let cell_x = margin + column as f64 * cell_w;
            let cell_y = sheet_h - margin - (row as f64 + 1.0) * cell_h;
            let offset_x = cell_x + (cell_w - draw_w) / 2.0;
            let offset_y = cell_y + (cell_h - draw_h) / 2.0;

            content.push_str(&format!(
                "q {draw_w:.3} 0 0 {draw_h:.3} {offset_x:.3} {offset_y:.3} cm /Fm{form_id} Do Q\n",
                form_id = form_id.0
            ));
        }

        let stream_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content.into_bytes())));

        let mut resources = Dictionary::new();
        let mut xobjects = Dictionary::new();
        for (form_id, _, _) in chunk.iter() {
            xobjects.set(
                format!("Fm{}", form_id.0),
                Object::Reference(*form_id),
            );
        }
        resources.set("XObject", Object::Dictionary(xobjects));

        let page_id = doc.add_object(Object::Dictionary(Dictionary::new()));
        let mut page = Dictionary::new();
        page.set("Type", "Page");
        page.set("Parent", pages_root);
        page.set(
            "MediaBox",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Real(sheet_w as f32),
                Object::Real(sheet_h as f32),
            ]),
        );
        page.set("Resources", Object::Dictionary(resources));
        page.set("Contents", stream_id);
        doc.objects.insert(page_id, Object::Dictionary(page));
        sheet_ids.push(page_id);
    }

    let mut tree = Dictionary::new();
    tree.set("Type", "Pages");
    tree.set(
        "Kids",
        Object::Array(sheet_ids.iter().map(|&id| Object::Reference(id)).collect()),
    );
    tree.set("Count", sheet_ids.len() as i64);
    doc.objects.insert(pages_root, Object::Dictionary(tree));

    let catalog = catalog_id(&doc)?;
    doc.get_dictionary_mut(catalog)
        .map_err(|e| format!("Catalog error: {e}"))?
        .set("Pages", pages_root);

    // Drop the original pages so the output contains only the imposed sheets.
    for id in order {
        doc.objects.remove(&id);
    }

    doc.renumber_objects();
    save(&mut doc)
}

/// Saddle-stitch booklet imposition: pages are paired so the folded stack reads
/// in order after printing duplex and folding in half.
pub fn booklet(bytes: &[u8], margin: f64) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let order = flatten_pages(&mut doc)?;
    let count = order.len();

    // Pad to a multiple of four with blanks.
    let padded = ((count + 3) / 4) * 4;
    let mut sequence: Vec<Option<ObjectId>> = order.iter().map(|&id| Some(id)).collect();
    sequence.resize(padded, None);

    // Leaf i on the front, leaf (padded-1-i) on the back.
    let mut picks: Vec<(usize, ObjectId)> = Vec::new();
    let mut sheets: Vec<(Option<ObjectId>, Option<ObjectId>)> = Vec::new();
    for index in 0..(padded / 2) {
        let left = sequence[index];
        let right = sequence[padded - 1 - index];
        if index % 2 == 0 {
            sheets.push((right, left));
        } else {
            sheets.push((left, right));
        }
    }
    for (left, right) in sheets {
        if let Some(id) = left {
            picks.push((0, id));
        }
        if let Some(id) = right {
            picks.push((0, id));
        }
    }

    // Reuse the n-up machinery on the reordered document.
    let reordered = compose(&[doc], &picks)?;
    let mut buffer = Vec::new();
    {
        let mut temp = reordered;
        temp.renumber_objects();
        temp.save_to(&mut buffer)
            .map_err(|e| format!("Could not write PDF: {e}"))?;
    }
    n_up(&buffer, 2, margin)
}

// ---------------------------------------------------------------------------
// Metadata
// ---------------------------------------------------------------------------

fn info_dict(doc: &Document) -> Option<&Dictionary> {
    doc.trailer
        .get(b"Info")
        .ok()
        .and_then(|object| object.as_reference().ok())
        .and_then(|id| doc.get_dictionary(id).ok())
}

fn text_value(dict: &Dictionary, key: &[u8]) -> String {
    dict.get(key)
        .ok()
        .and_then(|object| match object {
            Object::String(bytes, _) => Some(decode_pdf_text(bytes)),
            _ => None,
        })
        .unwrap_or_default()
}

/// PDF strings are usually PDFDocEncoding or UTF-16BE with a BOM.
fn decode_pdf_text(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .map(|pair| {
                if pair.len() == 2 {
                    u16::from_be_bytes([pair[0], pair[1]])
                } else {
                    0
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        bytes.iter().map(|&byte| byte as char).collect()
    }
}

pub fn view_metadata(bytes: &[u8]) -> Res<String> {
    let doc = open(bytes)?;
    let info = info_dict(&doc);
    let get = |key: &[u8]| {
        info.map(|dict| text_value(dict, key))
            .unwrap_or_default()
    };

    let pages = doc.get_pages();
    let mut entries = vec![
        format!("\"title\": {}", json_string(&get(b"Title"))),
        format!("\"author\": {}", json_string(&get(b"Author"))),
        format!("\"subject\": {}", json_string(&get(b"Subject"))),
        format!("\"keywords\": {}", json_string(&get(b"Keywords"))),
        format!("\"creator\": {}", json_string(&get(b"Creator"))),
        format!("\"producer\": {}", json_string(&get(b"Producer"))),
        format!("\"creationDate\": {}", json_string(&get(b"CreationDate"))),
        format!("\"modDate\": {}", json_string(&get(b"ModDate"))),
        format!("\"pageCount\": {}", pages.len()),
        format!("\"encrypted\": {}", doc.is_encrypted()),
        format!("\"version\": {}", json_string(&doc.version)),
    ];
    entries.push(format!("\"objectCount\": {}", doc.objects.len()));
    Ok(format!("{{{}}}", entries.join(", ")))
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub struct Metadata {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    pub creator: String,
    pub producer: String,
}

pub fn edit_metadata(bytes: &[u8], meta: &Metadata) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;

    let existing = doc
        .trailer
        .get(b"Info")
        .ok()
        .and_then(|object| object.as_reference().ok());

    let mut dict = existing
        .and_then(|id| doc.get_dictionary(id).ok().cloned())
        .unwrap_or_default();

    let mut set = |key: &str, value: &str| {
        if !value.is_empty() {
            dict.set(key.as_bytes().to_vec(), Object::String(
                value.as_bytes().to_vec(),
                StringFormat::Literal,
            ));
        }
    };
    set("Title", &meta.title);
    set("Author", &meta.author);
    set("Subject", &meta.subject);
    set("Keywords", &meta.keywords);
    set("Creator", &meta.creator);
    set("Producer", &meta.producer);

    let id = doc.add_object(Object::Dictionary(dict));
    doc.trailer.set("Info", id);
    doc.renumber_objects();
    save(&mut doc)
}

pub fn remove_metadata(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    doc.trailer.remove(b"Info");
    if let Ok(catalog) = catalog_id(&doc).and_then(|id| {
        doc.get_dictionary_mut(id)
            .map_err(|e| format!("Catalog error: {e}"))
    }) {
        // Drop the XMP metadata stream reference if present.
        let mut keep = Dictionary::new();
        for (key, value) in catalog.iter() {
            if key.as_slice() != b"Metadata" {
                keep.set(key.clone(), value.clone());
            }
        }
        *catalog = keep;
    }
    doc.renumber_objects();
    save(&mut doc)
}

pub fn page_dimensions(bytes: &[u8]) -> Res<String> {
    let mut doc = open(bytes)?;
    let order = flatten_pages(&mut doc)?;
    let mut rows = Vec::new();
    for (index, id) in order.iter().enumerate() {
        let [x0, y0, x1, y1] = media_box(&doc, *id);
        let width = (x1 - x0).abs();
        let height = (y1 - y0).abs();
        rows.push(format!(
            "{{\"page\": {}, \"width\": {:.0}, \"height\": {:.0}, \"orientation\": \"{}\"}}",
            index + 1,
            width,
            height,
            if width > height { "landscape" } else { "portrait" }
        ));
    }
    Ok(format!("{{\"pages\": [{}]}}", rows.join(", ")))
}

pub fn timestamp_now(bytes: &[u8], date: &str) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let stamp = if date.trim().is_empty() {
        "D:20260101000000Z".to_string()
    } else {
        let cleaned: String = date
            .chars()
            .filter(|c| c.is_ascii_digit())
            .take(14)
            .collect();
        if cleaned.len() < 14 {
            return Err("Use a date like 2026-11-27T10:30:00.".to_string());
        }
        format!("D:{cleaned}Z")
    };

    let existing = doc
        .trailer
        .get(b"Info")
        .ok()
        .and_then(|object| object.as_reference().ok());
    let mut dict = existing
        .and_then(|id| doc.get_dictionary(id).ok().cloned())
        .unwrap_or_default();
    dict.set("CreationDate", Object::String(stamp.as_bytes().to_vec(), StringFormat::Literal));
    dict.set("ModDate", Object::String(stamp.as_bytes().to_vec(), StringFormat::Literal));

    let id = doc.add_object(Object::Dictionary(dict));
    doc.trailer.set("Info", id);
    doc.renumber_objects();
    save(&mut doc)
}

/// Rebuild the cross-reference data and re-save, which repairs many files that
/// otherwise fail to open.
pub fn repair(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    flatten_pages(&mut doc)?;
    doc.renumber_objects();
    save(&mut doc)
}

// ---------------------------------------------------------------------------
// Stamping helpers
// ---------------------------------------------------------------------------

struct Run {
    text: String,
    x: f64,
    y: f64,
    size: f64,
    color: (f64, f64, f64),
}

fn draw_runs(doc: &mut Document, page: ObjectId, runs: &[Run]) -> Res<()> {
    if runs.is_empty() {
        return Ok(());
    }
    let mut content = String::new();
    for run in runs {
        let (r, g, b) = run.color;
        content.push_str("q\nBT\n");
        content.push_str(&format!("{r:.3} {g:.3} {b:.3} rg\n"));
        content.push_str(&format!("/TXT {:.2} Tf\n", run.size));
        content.push_str(&format!("1 0 0 1 {:.3} {:.3} Tm\n", run.x, run.y));
        content.push_str(&format!("({}) Tj\nET\nQ\n", escape_text(&run.text)));
    }
    crate::engine::prepend_content(doc, page, content.into_bytes())
}

/// Header and footer text with `{page}` / `{total}` placeholders.
pub struct HeaderFooter {
    pub header_left: String,
    pub header_center: String,
    pub header_right: String,
    pub footer_left: String,
    pub footer_center: String,
    pub footer_right: String,
    pub font_size: f64,
    pub color: (f64, f64, f64),
}

pub fn header_footer(bytes: &[u8], options: &HeaderFooter) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let numbers = page_numbers_of(&doc);
    let total = numbers.len();

    for (index, number) in numbers.iter().enumerate() {
        let id = page_id(&doc, *number)?;
        let [x0, y0, x1, y1] = media_box(&doc, id);
        let width = (x1 - x0).abs();
        let margin = 40.0;
        let size = options.font_size;

        ensure_font(&mut doc, id, "TXT")?;

        let fill = |template: &str| {
            template
                .replace("{page}", &(index + 1).to_string())
                .replace("{total}", &total.to_string())
        };
        let approximate = |text: &str| text.chars().count() as f64 * size * 0.5;

        let mut runs = Vec::new();
        let header_y = y1 - margin;
        let footer_y = y0 + margin * 0.6;

        let slots = [
            (&options.header_left, x0 + margin, header_y),
            (
                &options.header_center,
                x0 + (width - approximate(&fill(&options.header_center))) / 2.0,
                header_y,
            ),
            (
                &options.header_right,
                x1 - margin - approximate(&fill(&options.header_right)),
                header_y,
            ),
            (&options.footer_left, x0 + margin, footer_y),
            (
                &options.footer_center,
                x0 + (width - approximate(&fill(&options.footer_center))) / 2.0,
                footer_y,
            ),
            (
                &options.footer_right,
                x1 - margin - approximate(&fill(&options.footer_right)),
                footer_y,
            ),
        ];

        for (template, x, y) in slots {
            if template.trim().is_empty() {
                continue;
            }
            runs.push(Run {
                text: fill(template),
                x,
                y,
                size,
                color: options.color,
            });
        }

        draw_runs(&mut doc, id, &runs)?;
    }

    save(&mut doc)
}

/// A single text stamp placed at a named position on every page.
pub struct Stamp {
    pub text: String,
    pub position: String,
    pub font_size: f64,
    pub color: (f64, f64, f64),
    pub opacity: f64,
}

pub fn add_stamp(bytes: &[u8], stamp: &Stamp) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let numbers = page_numbers_of(&doc);
    let size = stamp.font_size;
    let text = stamp.text.clone();
    if text.trim().is_empty() {
        return Err("Enter the stamp text.".to_string());
    }

    for number in numbers {
        let id = page_id(&doc, number)?;
        let [x0, y0, x1, y1] = media_box(&doc, id);
        let width = (x1 - x0).abs();
        let height = (y1 - y0).abs();
        let pad = 36.0;
        let text_width = text.chars().count() as f64 * size * 0.5;

        let (x, y) = match stamp.position.as_str() {
            "top-left" => (x0 + pad, y1 - pad - size),
            "top-center" => (x0 + (width - text_width) / 2.0, y1 - pad - size),
            "top-right" => (x1 - pad - text_width, y1 - pad - size),
            "middle-left" => (x0 + pad, y0 + height / 2.0),
            "center" => (x0 + (width - text_width) / 2.0, y0 + height / 2.0),
            "middle-right" => (x1 - pad - text_width, y0 + height / 2.0),
            "bottom-left" => (x0 + pad, y0 + pad),
            "bottom-center" => (x0 + (width - text_width) / 2.0, y0 + pad),
            _ => (x1 - pad - text_width, y0 + pad),
        };

        ensure_font(&mut doc, id, "TXT")?;
        crate::engine::ensure_graphics_state(&mut doc, id, "STGS", stamp.opacity.clamp(0.05, 1.0))?;

        let (r, g, b) = stamp.color;
        let content = format!(
            "q\n/STGS gs\n{r:.3} {g:.3} {b:.3} rg\nBT\n/TXT {size:.2} Tf\n1 0 0 1 {x:.3} {y:.3} Tm\n({text}) Tj\nET\nQ\n",
            text = escape_text(&text)
        );
        crate::engine::prepend_content(&mut doc, id, content.into_bytes())?;
    }

    save(&mut doc)
}

/// Fill the page background with a solid colour, behind existing content.
pub fn background_color(bytes: &[u8], color: (f64, f64, f64)) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let order = flatten_pages(&mut doc)?;
    let (r, g, b) = color;

    for id in order {
        let [x0, y0, x1, y1] = media_box(&doc, id);
        let width = (x1 - x0).abs();
        let height = (y1 - y0).abs();
        let content = format!(
            "q\n{r:.3} {g:.3} {b:.3} rg\n{x0:.3} {y0:.3} {width:.3} {height:.3} re f\nQ\n"
        );
        crate::engine::prepend_content(&mut doc, id, content.into_bytes())?;
    }

    save(&mut doc)
}

/// Attach a `/PageLabels` number tree so viewers show "i, ii, iii" or "1, 2, 3".
pub fn page_labels(bytes: &[u8], style: &str, start: i64) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let count = doc.get_pages().len();
    if count == 0 {
        return Err("This PDF has no pages.".to_string());
    }

    let style_code = match style {
        "lowercase-letters" => "a",
        "uppercase-letters" => "A",
        "lowercase-roman" => "r",
        "uppercase-roman" => "R",
        _ => "D",
    };

    let mut label = Dictionary::new();
    label.set("S", style_code);
    label.set("St", start.max(1));

    let mut number_tree = Dictionary::new();
    number_tree.set("Nums", Object::Array(vec![Object::Integer(0), Object::Dictionary(label)]));

    let tree_id = doc.add_object(Object::Dictionary(number_tree));
    let catalog = catalog_id(&doc)?;
    doc.get_dictionary_mut(catalog)
        .map_err(|e| format!("Catalog error: {e}"))?
        .set("PageLabels", tree_id);

    doc.renumber_objects();
    save(&mut doc)
}

// ---------------------------------------------------------------------------
// Security / sanitising
// ---------------------------------------------------------------------------

/// Restrict what a reader can do without requiring a password to open the file.
/// The owner password keeps the restrictions removable by whoever set them.
pub fn change_permissions(bytes: &[u8], password: &str, printing: bool, copying: bool) -> Res<Vec<u8>> {
    if password.is_empty() {
        return Err("Set an owner password, so the restrictions can be lifted later.".to_string());
    }
    let mut doc = open(bytes)?;
    if doc.is_encrypted() {
        doc.decrypt("").map_err(|_| {
            "This PDF is already password protected. Remove that protection first.".to_string()
        })?;
    }

    let file_id = format!("{:016x}{:016x}", doc.objects.len() as u64, 0x5044464752414745u64).into_bytes();
    doc.trailer.set(
        "ID",
        Object::Array(vec![
            Object::string_literal(file_id.clone()),
            Object::string_literal(file_id),
        ]),
    );

    let permissions = crate::security::permissions_value(
        crate::security::Allow {
            printing,
            copying,
        },
        3,
    );

    // Empty user password: the document opens, but on the terms below.
    crate::security::encrypt(&mut doc, "", password, permissions, 3, 16)?;
    save(&mut doc)
}

/// Remove encryption without asking for a password (owner-level unlock).
pub fn remove_restrictions(bytes: &[u8]) -> Res<Vec<u8>> {
    let probe = Document::load_mem(bytes).map_err(|e| format!("Could not read PDF: {e}"))?;
    if !probe.is_encrypted() {
        let mut doc = probe;
        doc.renumber_objects();
        return save(&mut doc);
    }
    crate::engine::unlock(bytes, "")
}

/// Strip metadata, annotations, embedded files, scripts and attachments.
pub fn sanitize(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let order = flatten_pages(&mut doc)?;

    doc.trailer.remove(b"Info");

    for id in order {
        if let Ok(dict) = doc.get_dictionary_mut(id) {
            let mut cleaned = Dictionary::new();
            for (key, value) in dict.iter() {
                // Annotations can carry links, scripts and form data.
                if key.as_slice() == b"Annots" {
                    continue;
                }
                if key.as_slice() == b"AA" || key.as_slice() == b"StructParents" {
                    continue;
                }
                cleaned.set(key.clone(), value.clone());
            }
            *dict = cleaned;
        }
    }

    if let Ok(catalog) = catalog_id(&doc).and_then(|id| {
        doc.get_dictionary_mut(id)
            .map_err(|e| format!("Catalog error: {e}"))
    }) {
        let mut cleaned = Dictionary::new();
        for (key, value) in catalog.iter() {
            if matches!(
                key.as_slice(),
                b"Metadata" | b"Names" | b"Outlines" | b"AcroForm" | b"OpenAction" | b"AA"
            ) {
                continue;
            }
            cleaned.set(key.clone(), value.clone());
        }
        *catalog = cleaned;
    }

    // Remove any JavaScript actions and embedded file streams left behind.
    let doomed: Vec<ObjectId> = doc
        .objects
        .iter()
        .filter(|(_, object)| match object {
            Object::Dictionary(dict) => matches!(
                dict.get(b"S").ok().and_then(|o| o.as_name().ok()),
                Some(b"JavaScript")
            ),
            Object::Stream(stream) => stream
                .dict
                .get(b"Type")
                .ok()
                .and_then(|o| o.as_name().ok())
                == Some(b"EmbeddedFile"),
            _ => false,
        })
        .map(|(id, _)| *id)
        .collect();
    for id in doomed {
        doc.objects.remove(&id);
    }

    doc.renumber_objects();
    save(&mut doc)
}

pub fn remove_annotations(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let order = flatten_pages(&mut doc)?;
    let mut removed = 0usize;

    for id in order {
        if let Ok(dict) = doc.get_dictionary_mut(id) {
            if dict.get(b"Annots").is_ok() {
                dict.remove(b"Annots");
                removed += 1;
            }
        }
    }
    if removed == 0 {
        return Err("This PDF has no annotations to remove.".to_string());
    }

    doc.renumber_objects();
    save(&mut doc)
}

// ---------------------------------------------------------------------------
// Text documents (txt / markdown to PDF)
// ---------------------------------------------------------------------------

const PAGE_W: f64 = 595.0;
const PAGE_H: f64 = 842.0;
const MARGIN: f64 = 56.0;

struct Line {
    text: String,
    size: f64,
    bold: bool,
    space_after: f64,
}

fn wrap(text: &str, size: f64, usable: f64) -> Vec<String> {
    let per_char = size * 0.5;
    let max_chars = (usable / per_char).floor().max(12.0) as usize;
    let mut out = Vec::new();
    let mut current = String::new();

    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.chars().count() + 1 + word.chars().count() <= max_chars {
            current.push(' ');
            current.push_str(word);
        } else {
            out.push(current.clone());
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn markdown_lines(markdown: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut in_code = false;

    for raw in markdown.lines() {
        let trimmed = raw.trim_end();
        let plain = trimmed.trim_start();

        if plain.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            lines.push(Line {
                text: trimmed.to_string(),
                size: 9.0,
                bold: false,
                space_after: 1.0,
            });
            continue;
        }
        if plain.is_empty() {
            lines.push(Line {
                text: String::new(),
                size: 6.0,
                bold: false,
                space_after: 2.0,
            });
            continue;
        }

        let heading = plain.chars().take_while(|c| *c == '#').count();
        if heading > 0 && heading <= 6 {
            let body = plain[heading..].trim();
            let size = match heading {
                1 => 22.0,
                2 => 18.0,
                3 => 15.0,
                _ => 12.5,
            };
            for (index, piece) in wrap(body, size, PAGE_W - MARGIN * 2.0).iter().enumerate() {
                lines.push(Line {
                    text: piece.clone(),
                    size,
                    bold: true,
                    space_after: if index == 0 { 4.0 } else { 1.0 },
                });
            }
            continue;
        }

        let (text, bullet) = if plain.starts_with("- ") || plain.starts_with("* ") {
            (format!("• {}", plain[2..].trim()), true)
        } else if plain.starts_with("> ") {
            (format!("  {}", plain[2..].trim()), false)
        } else {
            (plain.to_string(), false)
        };
        let _ = bullet;

        // Strip the most common inline markers so the PDF reads cleanly.
        let text = text
            .replace("**", "")
            .replace("__", "")
            .replace("`", "")
            .replace("![", "[")
            .trim()
            .to_string();

        for piece in wrap(&text, 11.0, PAGE_W - MARGIN * 2.0) {
            lines.push(Line {
                text: piece,
                size: 11.0,
                bold: false,
                space_after: 2.5,
            });
        }
    }
    lines
}

fn plain_lines(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let cleaned = raw.replace('\t', "    ");
        if cleaned.trim().is_empty() {
            lines.push(Line {
                text: String::new(),
                size: 6.0,
                bold: false,
                space_after: 2.0,
            });
            continue;
        }
        for piece in wrap(&cleaned, 11.0, PAGE_W - MARGIN * 2.0) {
            lines.push(Line {
                text: piece,
                size: 11.0,
                bold: false,
                space_after: 2.5,
            });
        }
    }
    if lines.is_empty() {
        lines.push(Line {
            text: String::new(),
            size: 11.0,
            bold: false,
            space_after: 2.0,
        });
    }
    lines
}

fn build_text_pdf(lines: &[Line], title: &str) -> Res<Vec<u8>> {
    let mut doc = Document::with_version("1.7");
    let font_regular = {
        let mut dict = Dictionary::new();
        dict.set("Type", "Font");
        dict.set("Subtype", "Type1");
        dict.set("BaseFont", "Helvetica");
        dict.set("Encoding", "WinAnsiEncoding");
        doc.add_object(Object::Dictionary(dict))
    };
    let font_bold = {
        let mut dict = Dictionary::new();
        dict.set("Type", "Font");
        dict.set("Subtype", "Type1");
        dict.set("BaseFont", "Helvetica-Bold");
        dict.set("Encoding", "WinAnsiEncoding");
        doc.add_object(Object::Dictionary(dict))
    };

    let pages_root = oid(doc.max_id + 1);
    doc.max_id += 1;

    let mut page_ids: Vec<ObjectId> = Vec::new();
    let mut content = String::new();
    let mut cursor = PAGE_H - MARGIN;
    let mut started = false;

    let flush = |content: &mut String,
                 page_ids: &mut Vec<ObjectId>,
                 doc: &mut Document|
     -> Result<(), String> {
        if content.is_empty() {
            return Ok(());
        }
        let stream = doc.add_object(Object::Stream(Stream::new(
            Dictionary::new(),
            content.clone().into_bytes(),
        )));
        content.clear();

        let mut resources = Dictionary::new();
        let mut fonts = Dictionary::new();
        fonts.set("F1", font_regular);
        fonts.set("F2", font_bold);
        resources.set("Font", Object::Dictionary(fonts));

        let page = doc.add_object(Object::Dictionary(Dictionary::new()));
        let mut dict = Dictionary::new();
        dict.set("Type", "Page");
        dict.set("Parent", pages_root);
        dict.set(
            "MediaBox",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Real(PAGE_W as f32),
                Object::Real(PAGE_H as f32),
            ]),
        );
        dict.set("Resources", Object::Dictionary(resources));
        dict.set("Contents", stream);
        doc.objects.insert(page, Object::Dictionary(dict));
        page_ids.push(page);
        Ok(())
    };

    content.push_str("BT\n");
    for line in lines {
        let advance = line.size * 1.45 + line.space_after;
        if cursor - advance < MARGIN {
            content.push_str("ET\n");
            flush(&mut content, &mut page_ids, &mut doc)?;
            content.push_str("BT\n");
            cursor = PAGE_H - MARGIN;
            started = false;
        }
        if !started {
            content.push_str(&format!(
                "/{} {:.2} Tf\n1 0 0 1 {MARGIN:.2} {cursor:.2} Tm\n",
                if line.bold { "F2" } else { "F1" },
                line.size
            ));
            started = true;
        } else {
            content.push_str(&format!(
                "/{} {:.2} Tf\n0 -{advance:.3} Td\n",
                if line.bold { "F2" } else { "F1" },
                line.size
            ));
        }
        if !line.text.is_empty() {
            content.push_str(&format!("({}) Tj\n", escape_text(&line.text)));
        }
        cursor -= advance;
    }
    content.push_str("ET\n");
    flush(&mut content, &mut page_ids, &mut doc)?;

    if page_ids.is_empty() {
        return Err("Nothing to write.".to_string());
    }

    let mut tree = Dictionary::new();
    tree.set("Type", "Pages");
    tree.set(
        "Kids",
        Object::Array(page_ids.iter().map(|&id| Object::Reference(id)).collect()),
    );
    tree.set("Count", page_ids.len() as i64);
    doc.objects.insert(pages_root, Object::Dictionary(tree));

    let catalog = oid(doc.max_id + 1);
    doc.max_id += 1;
    let mut dict = Dictionary::new();
    dict.set("Type", "Catalog");
    dict.set("Pages", pages_root);
    doc.objects.insert(catalog, Object::Dictionary(dict));
    doc.trailer.set("Root", catalog);

    if !title.is_empty() {
        let mut info = Dictionary::new();
        info.set(
            "Title",
            Object::String(title.as_bytes().to_vec(), StringFormat::Literal),
        );
        info.set(
            "Producer",
            Object::String(b"PDF Garage".to_vec(), StringFormat::Literal),
        );
        let info_id = doc.add_object(Object::Dictionary(info));
        doc.trailer.set("Info", info_id);
    }

    let mut buffer = Vec::new();
    doc.save_to(&mut buffer)
        .map_err(|e| format!("Could not write PDF: {e}"))?;
    Ok(buffer)
}

pub fn text_to_pdf(text: &str, title: &str) -> Res<Vec<u8>> {
    if text.trim().is_empty() {
        return Err("There is no text to convert.".to_string());
    }
    build_text_pdf(&plain_lines(text), title)
}

pub fn markdown_to_pdf(markdown: &str) -> Res<Vec<u8>> {
    if markdown.trim().is_empty() {
        return Err("There is no markdown to convert.".to_string());
    }
    let title = markdown
        .lines()
        .find(|line| line.trim_start().starts_with("# "))
        .map(|line| line.trim_start_matches('#').trim().to_string())
        .unwrap_or_default();
    build_text_pdf(&markdown_lines(markdown), &title)
}

// ---------------------------------------------------------------------------
// Text exports
// ---------------------------------------------------------------------------

pub fn pdf_to_markdown(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let numbers = page_numbers_of(&doc);
    if numbers.is_empty() {
        return Err("This PDF has no pages.".to_string());
    }

    let mut out = String::new();
    for number in numbers {
        let text = doc.extract_text(&[number]).unwrap_or_default();
        let trimmed = text.trim();
        if number > 1 {
            out.push_str("\n---\n\n");
        }
        out.push_str(&format!("## Page {number}\n\n"));
        if trimmed.is_empty() {
            out.push_str("_No selectable text on this page._\n");
        } else {
            out.push_str(trimmed);
            out.push('\n');
        }
    }
    Ok(out.into_bytes())
}

pub fn pdf_to_json(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let order = flatten_pages(&mut doc)?;
    let mut rows = Vec::new();

    for (index, id) in order.iter().enumerate() {
        let [x0, y0, x1, y1] = media_box(&doc, *id);
        let text = doc.extract_text(&[(index + 1) as u32]).unwrap_or_default();
        rows.push(format!(
            "{{\"page\": {}, \"width\": {:.0}, \"height\": {:.0}, \"text\": {}}}",
            index + 1,
            (x1 - x0).abs(),
            (y1 - y0).abs(),
            json_string(&text)
        ));
    }

    Ok(format!("{{\"pageCount\": {}, \"pages\": [{}]}}", rows.len(), rows.join(", ")).into_bytes())
}

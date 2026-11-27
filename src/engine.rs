//! PDF Garage processing engine.
//!
//! Every operation is implemented in pure Rust on top of `lopdf`, so the whole
//! PDF feature set compiles to WebAssembly and runs entirely in the browser.

use flate2::write::ZlibEncoder;
use flate2::Compression;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::collections::HashMap;
use std::io::Write;

pub type Res<T> = Result<T, String>;

/// Build an object id with generation 0.
#[inline]
pub(crate) fn oid(number: u32) -> ObjectId {
    (number, 0)
}

// ---------------------------------------------------------------------------
// Document helpers
// ---------------------------------------------------------------------------

pub fn open(bytes: &[u8]) -> Res<Document> {
    if !bytes.starts_with(b"%PDF") {
        // Some PDFs have leading junk; lopdf tolerates it, but give a clear error
        // for files that clearly are not PDFs.
        if !bytes.windows(4).any(|w| w == b"%PDF") {
            return Err("That file is not a valid PDF.".to_string());
        }
    }
    let mut doc = Document::load_mem(bytes).map_err(|e| format!("Could not read PDF: {e}"))?;
    doc.adjust_zero_pages();
    Ok(doc)
}

pub(crate) fn save(doc: &mut Document) -> Res<Vec<u8>> {
    let mut out = Vec::new();
    doc.save_to(&mut out)
        .map_err(|e| format!("Could not write PDF: {e}"))?;
    Ok(out)
}

pub(crate) fn page_numbers_of(doc: &Document) -> Vec<u32> {
    doc.get_pages().keys().copied().collect()
}

pub(crate) fn page_id(doc: &Document, number: u32) -> Res<ObjectId> {
    doc.get_pages()
        .get(&number)
        .copied()
        .ok_or_else(|| format!("Page {number} does not exist in this PDF."))
}

/// Walk up the page tree to find an inherited attribute.
fn inherited(doc: &Document, start: ObjectId, key: &[u8]) -> Option<Object> {
    let mut current = Some(start);
    let mut guard = 0;
    while let Some(id) = current {
        guard += 1;
        if guard > 64 {
            break;
        }
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(value) = dict.get(key) {
            return Some(value.clone());
        }
        current = dict
            .get(b"Parent")
            .ok()
            .and_then(|p| p.as_reference().ok());
    }
    None
}

/// Effective `/Resources` dictionary for a page (own or inherited).
pub(crate) fn effective_resources(doc: &Document, page: ObjectId) -> Dictionary {
    match inherited(doc, page, b"Resources") {
        Some(Object::Dictionary(d)) => d,
        Some(Object::Reference(id)) => doc
            .get_dictionary(id)
            .map(|d| d.clone())
            .unwrap_or_default(),
        _ => Dictionary::new(),
    }
}

/// Read the page's media box, falling back to US Letter.
pub(crate) fn media_box(doc: &Document, page: ObjectId) -> [f64; 4] {
    if let Some(Object::Array(arr)) = inherited(doc, page, b"MediaBox") {
        let nums: Vec<f64> = arr
            .iter()
            .filter_map(|o| match o {
                Object::Integer(i) => Some(*i as f64),
                Object::Real(r) => Some(*r as f64),
                _ => None,
            })
            .collect();
        if nums.len() == 4 {
            return [nums[0], nums[1], nums[2], nums[3]];
        }
    }
    [0.0, 0.0, 612.0, 792.0]
}

/// Make sure the page has a locally-defined font resource, returning its name.
pub(crate) fn ensure_font(doc: &mut Document, page: ObjectId, font_name: &str) -> Res<()> {
    let mut font_dict = Dictionary::new();
    font_dict.set("Type", "Font");
    font_dict.set("Subtype", "Type1");
    font_dict.set("BaseFont", "Helvetica");
    font_dict.set("Encoding", "WinAnsiEncoding");
    let font_id = doc.add_object(Object::Dictionary(font_dict));

    let mut resources = effective_resources(doc, page);
    let mut fonts = resources
        .get(b"Font")
        .ok()
        .and_then(|o| o.as_dict().ok())
        .cloned()
        .unwrap_or_default();
    fonts.set(font_name.as_bytes(), font_id);
    resources.set("Font", Object::Dictionary(fonts));

    let page_dict = doc
        .get_dictionary_mut(page)
        .map_err(|e| format!("Page dictionary error: {e}"))?;
    page_dict.set("Resources", Object::Dictionary(resources));
    Ok(())
}

/// Make sure the page has a locally-defined graphics state for transparency.
pub(crate) fn ensure_graphics_state(doc: &mut Document, page: ObjectId, name: &str, alpha: f64) -> Res<()> {
    let mut gs = Dictionary::new();
    gs.set("Type", "ExtGState");
    gs.set("ca", Object::Real(alpha as f32));
    gs.set("CA", Object::Real(alpha as f32));
    let gs_id = doc.add_object(Object::Dictionary(gs));

    let mut resources = effective_resources(doc, page);
    let mut states = resources
        .get(b"ExtGState")
        .ok()
        .and_then(|o| o.as_dict().ok())
        .cloned()
        .unwrap_or_default();
    states.set(name.as_bytes(), gs_id);
    resources.set("ExtGState", Object::Dictionary(states));

    let page_dict = doc
        .get_dictionary_mut(page)
        .map_err(|e| format!("Page dictionary error: {e}"))?;
    page_dict.set("Resources", Object::Dictionary(resources));
    Ok(())
}

/// Prepend a content stream to a page rather than replacing the existing one.
pub(crate) fn prepend_content(doc: &mut Document, page: ObjectId, prefix: Vec<u8>) -> Res<()> {
    let existing = doc.get_page_content(page);
    let mut combined = Vec::with_capacity(prefix.len() + existing.len() + 2);
    combined.extend_from_slice(&prefix);
    combined.extend_from_slice(b"\n");
    combined.extend_from_slice(&existing);

    let stream = Stream::new(Dictionary::new(), combined);
    let stream_id = doc.add_object(Object::Stream(stream));

    let page_dict = doc
        .get_dictionary_mut(page)
        .map_err(|e| format!("Page dictionary error: {e}"))?;
    page_dict.set("Contents", stream_id);
    Ok(())
}

/// Escape text for a PDF literal string in the WinAnsi encoding.
pub(crate) fn escape_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 => {}
            c if (c as u32) < 256 => out.push(c),
            // Outside WinAnsi: substitute a middle dot so the stream stays valid.
            _ => out.push('\u{00B7}'),
        }
    }
    out
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    let _ = encoder.write_all(data);
    encoder.finish().unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Object remapping (used by merge)
// ---------------------------------------------------------------------------

fn remap_object(obj: &mut Object, map: &HashMap<ObjectId, ObjectId>) {
    match obj {
        Object::Reference(id) => {
            if let Some(new) = map.get(id) {
                *id = *new;
            }
        }
        Object::Array(items) => {
            for item in items.iter_mut() {
                remap_object(item, map);
            }
        }
        Object::Dictionary(dict) => {
            for (_, value) in dict.iter_mut() {
                remap_object(value, map);
            }
        }
        Object::Stream(stream) => {
            for (_, value) in stream.dict.iter_mut() {
                remap_object(value, map);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// MERGE
// ---------------------------------------------------------------------------

pub fn merge(files: &[Vec<u8>]) -> Res<Vec<u8>> {
    if files.len() < 2 {
        return Err("Add at least two PDFs to merge.".to_string());
    }

    let mut merged = Document::with_version("1.7");
    let mut next_id: u32 = 1;
    let mut all_pages: Vec<ObjectId> = Vec::new();

    for bytes in files {
        let mut doc = open(bytes)?;
        doc.adjust_zero_pages();

        // Snapshot page object ids and inline inherited attributes, because the
        // parent chain disappears when we transplant the pages.
        let pages: Vec<ObjectId> = doc.get_pages().values().copied().collect();
        for &pid in &pages {
            let box_ = inherited(&doc, pid, b"MediaBox");
            let res = inherited(&doc, pid, b"Resources");
            let rot = inherited(&doc, pid, b"Rotate");
            if let Ok(dict) = doc.get_dictionary_mut(pid) {
                if dict.get(b"MediaBox").is_err() {
                    if let Some(v) = box_ {
                        dict.set("MediaBox", v);
                    }
                }
                if dict.get(b"Resources").is_err() {
                    if let Some(v) = res {
                        dict.set("Resources", v);
                    }
                }
                if dict.get(b"Rotate").is_err() {
                    if let Some(v) = rot {
                        dict.set("Rotate", v);
                    }
                }
            }
        }

        // Build a stable remap from the source ids onto fresh ids.
        let mut old_ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
        old_ids.sort_by_key(|id| (id.0, id.1));
        let mut map: HashMap<ObjectId, ObjectId> = HashMap::with_capacity(old_ids.len());
        for old in old_ids {
            map.insert(old, oid(next_id));
            next_id += 1;
        }

        for (old_id, object) in doc.objects.iter() {
            let Some(&new_id) = map.get(old_id) else { continue };
            let mut object = object.clone();
            remap_object(&mut object, &map);
            merged.objects.insert(new_id, object);
        }

        for pid in pages {
            if let Some(&new_pid) = map.get(&pid) {
                all_pages.push(new_pid);
            }
        }
    }

    if all_pages.is_empty() {
        return Err("None of those PDFs contained any pages.".to_string());
    }

    let pages_id = oid(next_id);
    next_id += 1;

    for &pid in &all_pages {
        if let Ok(dict) = merged.get_dictionary_mut(pid) {
            dict.set("Type", "Page");
            dict.set("Parent", pages_id);
        }
    }

    let mut pages_dict = Dictionary::new();
    pages_dict.set("Type", "Pages");
    pages_dict.set("Kids", Object::Array(all_pages.iter().map(|&id| Object::Reference(id)).collect()));
    pages_dict.set("Count", all_pages.len() as i64);
    merged.objects.insert(pages_id, Object::Dictionary(pages_dict));

    let catalog_id = oid(next_id);
    let mut catalog = Dictionary::new();
    catalog.set("Type", "Catalog");
    catalog.set("Pages", pages_id);
    merged.objects.insert(catalog_id, Object::Dictionary(catalog));

    merged.trailer.set("Root", catalog_id);
    merged.max_id = next_id;
    merged.renumber_objects();

    save(&mut merged)
}

// ---------------------------------------------------------------------------
// SPLIT
// ---------------------------------------------------------------------------

pub fn split(bytes: &[u8], ranges: Option<Vec<(u32, u32)>>) -> Res<Vec<(String, Vec<u8>)>> {
    let doc = open(bytes)?;
    let numbers = page_numbers_of(&doc);
    if numbers.is_empty() {
        return Err("This PDF has no pages.".to_string());
    }

    let groups: Vec<(String, Vec<u32>)> = match ranges {
        Some(list) if !list.is_empty() => {
            let mut groups = Vec::new();
            for (start, end) in list {
                let pages: Vec<u32> = numbers
                    .iter()
                    .copied()
                    .filter(|n| *n >= start && *n <= end)
                    .collect();
                if !pages.is_empty() {
                    let name = if start == end {
                        format!("pages/page-{start}.pdf")
                    } else {
                        format!("pages/pages-{start}-{end}.pdf")
                    };
                    groups.push((name, pages));
                }
            }
            groups
        }
        _ => numbers
            .iter()
            .map(|n| (format!("pages/page-{n}.pdf"), vec![*n]))
            .collect(),
    };

    if groups.is_empty() {
        return Err("That page range does not match any pages.".to_string());
    }

    let mut outputs = Vec::with_capacity(groups.len());
    for (name, pages) in groups {
        let mut piece = doc.clone();
        let keep: Vec<u32> = page_numbers_of(&piece)
            .into_iter()
            .filter(|n| !pages.contains(n))
            .collect();
        if !keep.is_empty() {
            piece.delete_pages(&keep);
        }
        piece.renumber_objects();
        piece.compress();
        outputs.push((name, save(&mut piece)?));
    }

    Ok(outputs)
}

// ---------------------------------------------------------------------------
// COMPRESS
// ---------------------------------------------------------------------------

pub fn compress(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;

    // Drop duplicates/zero-length streams, then re-encode every stream with the
    // best deflate setting.
    doc.delete_zero_length_streams();
    doc.compress();

    // Remove objects that are no longer reachable from the catalog.
    let mut reachable: std::collections::HashSet<ObjectId> = std::collections::HashSet::new();
    let mut stack: Vec<ObjectId> = Vec::new();
    if let Ok(root) = doc.trailer.get(b"Root").and_then(|o| o.as_reference()) {
        stack.push(root);
    }
    while let Some(id) = stack.pop() {
        if !reachable.insert(id) {
            continue;
        }
        if let Ok(object) = doc.get_object(id) {
            collect_refs(object, &mut stack);
        }
    }
    for page in doc.get_pages().values() {
        if reachable.insert(*page) {
            if let Ok(object) = doc.get_object(*page) {
                collect_refs(object, &mut stack);
            }
        }
    }
    // Drain anything newly discovered.
    while let Some(id) = stack.pop() {
        if !reachable.insert(id) {
            continue;
        }
        if let Ok(object) = doc.get_object(id) {
            collect_refs(object, &mut stack);
        }
    }

    let dead: Vec<ObjectId> = doc
        .objects
        .keys()
        .copied()
        .filter(|id| !reachable.contains(id))
        .collect();
    for id in dead {
        doc.objects.remove(&id);
    }

    doc.renumber_objects();
    save(&mut doc)
}

fn collect_refs(object: &Object, out: &mut Vec<ObjectId>) {
    match object {
        Object::Reference(id) => out.push(*id),
        Object::Array(items) => items.iter().for_each(|o| collect_refs(o, out)),
        Object::Dictionary(dict) => dict.iter().for_each(|(_, o)| collect_refs(o, out)),
        Object::Stream(stream) => stream.dict.iter().for_each(|(_, o)| collect_refs(o, out)),
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// ROTATE
// ---------------------------------------------------------------------------

pub fn rotate(bytes: &[u8], angle: i64, pages: Option<Vec<u32>>) -> Res<Vec<u8>> {
    if angle % 90 != 0 {
        return Err("Rotation must be a multiple of 90 degrees.".to_string());
    }
    let mut doc = open(bytes)?;
    let targets: Vec<u32> = pages.unwrap_or_else(|| page_numbers_of(&doc));
    if targets.is_empty() {
        return Err("This PDF has no pages.".to_string());
    }

    for number in targets {
        let id = page_id(&doc, number)?;
        let current = doc
            .get_dictionary(id)
            .ok()
            .and_then(|d| d.get(b"Rotate").ok())
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0);
        let next = ((current + angle) % 360 + 360) % 360;
        if let Ok(dict) = doc.get_dictionary_mut(id) {
            dict.set("Rotate", next);
        }
    }

    save(&mut doc)
}

// ---------------------------------------------------------------------------
// WATERMARK
// ---------------------------------------------------------------------------

pub struct WatermarkOptions {
    pub text: String,
    pub font_size: f64,
    pub opacity: f64,
    pub color: (f64, f64, f64),
    pub diagonal: bool,
    pub repeat: bool,
}

impl Default for WatermarkOptions {
    fn default() -> Self {
        Self {
            text: "PDF Garage".to_string(),
            font_size: 48.0,
            opacity: 0.3,
            color: (0.5, 0.5, 0.5),
            diagonal: true,
            repeat: false,
        }
    }
}

pub fn watermark(bytes: &[u8], options: &WatermarkOptions) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let numbers = page_numbers_of(&doc);
    if numbers.is_empty() {
        return Err("This PDF has no pages.".to_string());
    }

    let text = escape_text(&options.text);
    if text.trim().is_empty() {
        return Err("Enter the watermark text.".to_string());
    }

    // Rough Helvetica advance width: 0.5 em per character on average.
    let text_width = text.chars().count() as f64 * options.font_size * 0.5;
    let (r, g, b) = options.color;

    for number in numbers {
        let id = page_id(&doc, number)?;
        let [x0, y0, x1, y1] = media_box(&doc, id);
        let width = (x1 - x0).abs();
        let height = (y1 - y0).abs();
        let cx = x0 + width / 2.0;
        let cy = y0 + height / 2.0;

        ensure_font(&mut doc, id, "WMF")?;
        ensure_graphics_state(&mut doc, id, "WMGS", options.opacity)?;

        let mut content = String::new();
        content.push_str("q\n/WMGS gs\n");
        content.push_str(&format!("{r:.3} {g:.3} {b:.3} rg\n"));
        content.push_str(&format!("/WMF {:.2} Tf\n", options.font_size));

        if options.repeat {
            // A grid of marks spread across the page.
            let step_x = text_width + 80.0;
            let step_y = options.font_size * 3.0;
            let mut y = y0 + step_y / 2.0;
            let mut row = 0;
            while y < y1 {
                let mut x = x0 + (if row % 2 == 0 { 20.0 } else { step_x / 2.0 });
                while x < x1 {
                    write_mark(&mut content, &text, x, y, options.font_size, options.diagonal);
                    x += step_x;
                }
                y += step_y;
                row += 1;
            }
        } else {
            // One centred mark, rotated about its own baseline midpoint.
            let rad = if options.diagonal {
                std::f64::consts::FRAC_PI_4
            } else {
                0.0
            };
            let (sin, cos) = rad.sin_cos();
            // Shift back along the baseline so the text is centred.
            let tx = cx - (text_width / 2.0) * cos;
            let ty = cy - (text_width / 2.0) * sin;
            content.push_str("BT\n");
            content.push_str(&format!(
                "{:.5} {:.5} {:.5} {:.5} {:.3} {:.3} Tm\n",
                cos, sin, -sin, cos, tx, ty
            ));
            content.push_str(&format!("({text}) Tj\nET\n"));
        }

        content.push_str("Q\n");
        prepend_content(&mut doc, id, content.into_bytes())?;
    }

    save(&mut doc)
}

fn write_mark(content: &mut String, text: &str, x: f64, y: f64, size: f64, diagonal: bool) {
    let rad = if diagonal { std::f64::consts::FRAC_PI_4 } else { 0.0 };
    let (sin, cos) = rad.sin_cos();
    content.push_str("BT\n");
    content.push_str(&format!(
        "{cos:.5} {sin:.5} {:.5} {cos:.5} {x:.3} {y:.3} Tm\n",
        -sin,
        cos = cos,
        sin = sin,
        x = x,
        y = y
    ));
    content.push_str(&format!("/WMF {:.2} Tf\n", size));
    content.push_str(&format!("({text}) Tj\nET\n"));
}

// ---------------------------------------------------------------------------
// PAGE NUMBERS
// ---------------------------------------------------------------------------

pub struct NumberingOptions {
    pub position: String,
    pub start_at: u32,
    pub font_size: f64,
    pub format: String,
}

impl Default for NumberingOptions {
    fn default() -> Self {
        Self {
            position: "bottom-center".to_string(),
            start_at: 1,
            font_size: 11.0,
            format: "{n}".to_string(),
        }
    }
}

pub fn page_numbers(bytes: &[u8], options: &NumberingOptions) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let numbers = page_numbers_of(&doc);
    if numbers.is_empty() {
        return Err("This PDF has no pages.".to_string());
    }

    for (index, number) in numbers.iter().enumerate() {
        let id = page_id(&doc, *number)?;
        let [x0, y0, x1, y1] = media_box(&doc, id);
        let width = (x1 - x0).abs();

        ensure_font(&mut doc, id, "PNF")?;

        let label = options
            .format
            .replace("{n}", &(options.start_at + index as u32).to_string())
            .replace("{total}", &numbers.len().to_string());
        let label = escape_text(&label);
        let approx = label.chars().count() as f64 * options.font_size * 0.5;

        let (tx, ty) = match options.position.as_str() {
            "bottom-left" => (x0 + 40.0, y0 + 28.0),
            "bottom-right" => (x1 - 40.0 - approx, y0 + 28.0),
            "top-left" => (x0 + 40.0, y1 - 40.0),
            "top-right" => (x1 - 40.0 - approx, y1 - 40.0),
            "top-center" => (x0 + (width - approx) / 2.0, y1 - 40.0),
            _ => (x0 + (width - approx) / 2.0, y0 + 28.0),
        };

        let mut content = String::new();
        content.push_str("q\n0 0 0 rg\n");
        content.push_str(&format!("/PNF {:.2} Tf\n", options.font_size));
        content.push_str("BT\n");
        content.push_str(&format!("1 0 0 1 {tx:.3} {ty:.3} Tm\n"));
        content.push_str(&format!("({label}) Tj\nET\nQ\n"));

        prepend_content(&mut doc, id, content.into_bytes())?;
    }

    save(&mut doc)
}

// ---------------------------------------------------------------------------
// DELETE PAGES
// ---------------------------------------------------------------------------

pub fn delete_pages(bytes: &[u8], pages: &[u32]) -> Res<Vec<u8>> {
    let mut doc = open(bytes)?;
    let numbers = page_numbers_of(&doc);
    if pages.is_empty() {
        return Err("Choose at least one page to remove.".to_string());
    }
    let valid: Vec<u32> = pages
        .iter()
        .copied()
        .filter(|n| numbers.contains(n))
        .collect();
    if valid.is_empty() {
        return Err("None of those page numbers exist in this PDF.".to_string());
    }
    let remaining: Vec<u32> = numbers
        .into_iter()
        .filter(|n| !valid.contains(n))
        .collect();
    if remaining.is_empty() {
        return Err("You cannot delete every page â€” keep at least one.".to_string());
    }

    doc.delete_pages(&valid);
    doc.renumber_objects();
    save(&mut doc)
}

// ---------------------------------------------------------------------------
// EXTRACT TEXT
// ---------------------------------------------------------------------------

pub fn extract_text(bytes: &[u8]) -> Res<String> {
    let doc = open(bytes)?;
    let numbers = page_numbers_of(&doc);
    if numbers.is_empty() {
        return Err("This PDF has no pages.".to_string());
    }

    let mut out = String::new();
    for number in numbers {
        match doc.extract_text(&[number]) {
            Ok(text) => {
                let trimmed = text.trim();
                out.push_str(&format!("--- Page {number} ---\n"));
                if trimmed.is_empty() {
                    out.push_str("[no selectable text on this page]\n");
                } else {
                    out.push_str(trimmed);
                    out.push('\n');
                }
                out.push('\n');
            }
            Err(_) => {
                out.push_str(&format!("--- Page {number} ---\n[no selectable text on this page]\n\n"));
            }
        }
    }

    if out.trim().is_empty() {
        return Err("No text could be extracted. This PDF may be a scan.".to_string());
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// IMAGES TO PDF
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub enum PageSize {
    Fit,
    A4,
    Letter,
}

pub fn images_to_pdf(files: &[Vec<u8>], size: PageSize, margin: f64) -> Res<Vec<u8>> {
    if files.is_empty() {
        return Err("Add at least one image.".to_string());
    }

    let mut doc = Document::with_version("1.7");
    let pages_id = oid(1);
    let mut next_id: u32 = 2;
    let mut kids: Vec<ObjectId> = Vec::new();

    for data in files {
        let placed = place_image(data)?;
        let (px_w, px_h) = placed.size;

        let (page_w, page_h, draw_w, draw_h, offset_x, offset_y) = match size {
            PageSize::Fit => (px_w, px_h, px_w, px_h, 0.0, 0.0),
            PageSize::A4 | PageSize::Letter => {
                let (page_w, page_h) = if px_w > px_h {
                    (842.0, 595.0)
                } else {
                    (595.0, 842.0)
                };
                let avail_w = (page_w - margin * 2.0).max(1.0);
                let avail_h = (page_h - margin * 2.0).max(1.0);
                let scale = (avail_w / px_w).min(avail_h / px_h);
                let draw_w = px_w * scale;
                let draw_h = px_h * scale;
                (
                    page_w,
                    page_h,
                    draw_w,
                    draw_h,
                    (page_w - draw_w) / 2.0,
                    (page_h - draw_h) / 2.0,
                )
            }
        };

        let mut image_dict = Dictionary::new();
        image_dict.set("Type", "XObject");
        image_dict.set("Subtype", "Image");
        image_dict.set("Width", px_w.round() as i64);
        image_dict.set("Height", px_h.round() as i64);
        image_dict.set("BitsPerComponent", 8);
        image_dict.set("ColorSpace", placed.color_space);

        let mut stream = Stream::new(image_dict, placed.data);
        if let Some(filter) = placed.filter {
            stream.dict.set("Filter", filter);
        }
        if let Some(decode) = placed.decode {
            stream.dict.set("Decode", decode);
        }

        let image_id = oid(next_id);
        next_id += 1;
        doc.objects.insert(image_id, Object::Stream(stream));

        let mut xobjects = Dictionary::new();
        xobjects.set("Im0", image_id);
        let mut resources = Dictionary::new();
        resources.set("XObject", Object::Dictionary(xobjects));

        let content = format!(
            "q\n{draw_w:.3} 0 0 {draw_h:.3} {offset_x:.3} {offset_y:.3} cm\n/Im0 Do\nQ\n"
        );
        let content_id = oid(next_id);
        next_id += 1;
        doc.objects.insert(
            content_id,
            Object::Stream(Stream::new(Dictionary::new(), content.into_bytes())),
        );

        let page_id = oid(next_id);
        next_id += 1;

        let mut page = Dictionary::new();
        page.set("Type", "Page");
        page.set("Parent", pages_id);
        page.set(
            "MediaBox",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Real(page_w as f32),
                Object::Real(page_h as f32),
            ]),
        );
        page.set("Resources", Object::Dictionary(resources));
        page.set("Contents", content_id);
        doc.objects.insert(page_id, Object::Dictionary(page));
        kids.push(page_id);
    }

    let mut pages = Dictionary::new();
    pages.set("Type", "Pages");
    pages.set(
        "Kids",
        Object::Array(kids.iter().map(|&id| Object::Reference(id)).collect()),
    );
    pages.set("Count", kids.len() as i64);
    doc.objects.insert(pages_id, Object::Dictionary(pages));

    let catalog_id = oid(next_id);
    let mut catalog = Dictionary::new();
    catalog.set("Type", "Catalog");
    catalog.set("Pages", pages_id);
    doc.objects.insert(catalog_id, Object::Dictionary(catalog));

    doc.trailer.set("Root", catalog_id);
    doc.max_id = next_id + 1;

    save(&mut doc)
}

struct PlacedImage {
    data: Vec<u8>,
    size: (f64, f64),
    filter: Option<&'static str>,
    color_space: &'static str,
    decode: Option<Object>,
}

fn place_image(data: &[u8]) -> Res<PlacedImage> {
    if data.starts_with(&[0xFF, 0xD8]) {
        // JPEG can be embedded verbatim with DCTDecode.
        let (w, h, components) = jpeg_info(data)?;
        let (color_space, decode) = match components {
            1 => ("DeviceGray", None),
            4 => (
                "DeviceCMYK",
                Some(Object::Array(vec![
                    Object::Integer(1),
                    Object::Integer(0),
                    Object::Integer(1),
                    Object::Integer(0),
                    Object::Integer(1),
                    Object::Integer(0),
                    Object::Integer(1),
                    Object::Integer(0),
                ])),
            ),
            _ => ("DeviceRGB", None),
        };
        return Ok(PlacedImage {
            data: data.to_vec(),
            size: (w, h),
            filter: Some("DCTDecode"),
            color_space,
            decode,
        });
    }

    // Anything else: decode to raw RGB and deflate.
    let img = image::load_from_memory(data)
        .map_err(|_| "That file is not a supported image (use JPG or PNG).".to_string())?;
    let rgb = img.to_rgb8();
    let (w, h) = rgb.dimensions();
    let compressed = deflate(rgb.as_raw());

    Ok(PlacedImage {
        data: compressed,
        size: (w as f64, h as f64),
        filter: Some("FlateDecode"),
        color_space: "DeviceRGB",
        decode: None,
    })
}

fn jpeg_info(data: &[u8]) -> Res<(f64, f64, u8)> {
    let mut i = 2;
    while i + 9 < data.len() {
        if data[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        // SOF0..SOF15 except DHT(C4), JPG(C8), DAC(CC)
        if (0xC0..=0xCF).contains(&marker)
            && marker != 0xC4
            && marker != 0xC8
            && marker != 0xCC
        {
            let h = u16::from_be_bytes([data[i + 5], data[i + 6]]) as f64;
            let w = u16::from_be_bytes([data[i + 7], data[i + 8]]) as f64;
            let components = data[i + 9];
            if w > 0.0 && h > 0.0 {
                return Ok((w, h, components));
            }
            return Err("That JPEG reports an invalid size.".to_string());
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        i += 2 + len.max(2);
    }
    Err("Could not read the JPEG dimensions.".to_string())
}

// ---------------------------------------------------------------------------
// UNLOCK / PROTECT
// ---------------------------------------------------------------------------

pub fn unlock(bytes: &[u8], password: &str) -> Res<Vec<u8>> {
    // The security dictionary and file identifier can be read from an encrypted
    // file even though its objects cannot.
    let probe = Document::load_mem(bytes).map_err(|e| format!("Could not read PDF: {e}"))?;

    if !probe.is_encrypted() {
        let mut doc = probe;
        doc.adjust_zero_pages();
        doc.renumber_objects();
        return save(&mut doc);
    }

    let file_id = probe
        .trailer
        .get(b"ID")
        .ok()
        .and_then(|object| object.as_array().ok())
        .and_then(|array| array.first())
        .and_then(|object| object.as_str().ok())
        .map(|bytes| bytes.to_vec())
        .unwrap_or_default();

    let encrypt_id = probe
        .trailer
        .get(b"Encrypt")
        .ok()
        .and_then(|object| object.as_reference().ok())
        .ok_or_else(|| "This PDF's security dictionary could not be read.".to_string())?;

    let params = probe
        .get_dictionary(encrypt_id)
        .ok()
        .and_then(crate::security::Params::from_dict)
        .ok_or_else(|| {
            "This PDF's security dictionary could not be read.".to_string()
        })?;

    // Re-parse with the trailer's /Encrypt reference blanked out so the object
    // graph is actually materialised, then decrypt it ourselves.
    let stripped = strip_encrypt_reference(bytes)
        .ok_or_else(|| "This PDF's security dictionary could not be located.".to_string())?;

    let mut doc = Document::load_mem(&stripped).map_err(|e| format!("Could not read PDF: {e}"))?;
    crate::security::decrypt(&mut doc, password, &file_id, &params)?;

    doc.trailer.remove(b"Encrypt");
    doc.trailer.remove(b"ID");
    doc.adjust_zero_pages();
    doc.renumber_objects();

    save(&mut doc)
}

pub fn protect(bytes: &[u8], password: &str, allow_printing: bool, allow_copying: bool) -> Res<Vec<u8>> {
    if password.is_empty() {
        return Err("Choose a password first.".to_string());
    }

    let mut doc = open(bytes)?;
    if doc.is_encrypted() {
        doc.decrypt("").map_err(|_| {
            "This PDF is already password protected. Unlock it first.".to_string()
        })?;
    }

    // PDF encryption derives the file encryption key from the trailer's /ID, so
    // the identifier has to be in place before the security handler runs.
    //
    // It is deliberately printable ASCII: a PDF string literal is escaped when
    // written and decoded when read, so keeping to hex guarantees the value
    // survives a save/load round-trip unchanged (otherwise the file could never
    // be decrypted again).
    let mut hash_a: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes.iter() {
        hash_a ^= *byte as u64;
        hash_a = hash_a.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut hash_b: u64 = 0x9e37_79b9_7f4a_7c15;
    for byte in bytes.iter().rev().take(8192) {
        hash_b ^= *byte as u64;
        hash_b = hash_b.wrapping_mul(0x0000_0100_0000_01b3);
    }
    for byte in password.bytes() {
        hash_a ^= byte as u64;
        hash_a = hash_a.wrapping_mul(0x0000_0100_0000_01b3);
        hash_b ^= (byte as u64).rotate_left(9);
        hash_b = hash_b.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let file_id = format!("{hash_a:016x}{hash_b:016x}").into_bytes();

    doc.trailer.set(
        "ID",
        Object::Array(vec![
            Object::string_literal(file_id.clone()),
            Object::string_literal(file_id),
        ]),
    );

    let permissions = crate::security::permissions_value(
        crate::security::Allow {
            printing: allow_printing,
            copying: allow_copying,
        },
        REVISION,
    );

    crate::security::encrypt(&mut doc, password, password, permissions, REVISION, KEY_LEN)?;

    save(&mut doc)
}

/// Revision 3 of the standard security handler: RC4 with a 128-bit key.
const REVISION: i64 = 3;
const KEY_LEN: usize = 16;

/// Blank out the trailer's `/Encrypt â€¦ R` reference in place.
///
/// The bytes are replaced with spaces rather than removed so that every byte
/// offset in the file â€” and therefore the cross-reference table â€” stays valid.
/// Without this, a parser refuses to materialise the objects of an encrypted
/// document, and there is nothing left to decrypt.
fn strip_encrypt_reference(bytes: &[u8]) -> Option<Vec<u8>> {
    let needle = b"/Encrypt";
    let mut found = None;
    let mut index = 0;
    while index + needle.len() <= bytes.len() {
        if &bytes[index..index + needle.len()] == needle {
            found = Some(index);
        }
        index += 1;
    }
    let start = found?;

    // Walk the `<number> <generation> R` that follows the key.
    let mut end = start + needle.len();
    let mut terminated = false;
    while end < bytes.len() && end < start + 48 {
        match bytes[end] {
            b'R' => {
                end += 1;
                terminated = true;
                break;
            }
            b'/' | b'>' | b']' => break,
            _ => end += 1,
        }
    }
    if !terminated {
        return None;
    }

    let mut out = bytes.to_vec();
    for slot in &mut out[start..end] {
        *slot = b' ';
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// SUMMARY (page count, sizes, encryption state)
// ---------------------------------------------------------------------------

pub fn inspect(bytes: &[u8]) -> Res<String> {
    let doc = open(bytes)?;
    let pages = doc.get_pages();
    let first = pages.values().next().copied();
    let (w, h) = match first {
        Some(id) => {
            let [x0, y0, x1, y1] = media_box(&doc, id);
            ((x1 - x0).abs(), (y1 - y0).abs())
        }
        None => (0.0, 0.0),
    };
    let enc = doc.is_encrypted();
    Ok(format!("{}|{:.0}|{:.0}|{}", pages.len(), w, h, enc))
}

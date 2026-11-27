//! PDF Garage â€” WebAssembly entry point.
//!
//! The entire PDF toolkit lives in `engine`, written in pure Rust. This module
//! exposes a single `run` function to JavaScript; the browser does all the work
//! locally, so files never leave the user's machine.

mod engine;
mod security;
mod tools;
mod zip;

use engine::{
    NumberingOptions, PageSize, WatermarkOptions,
};
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Options {
    text: Option<String>,
    font_size: Option<f64>,
    opacity: Option<f64>,
    color: Option<String>,
    diagonal: Option<bool>,
    repeat: Option<bool>,
    angle: Option<i64>,
    pages: Option<String>,
    position: Option<String>,
    start_at: Option<u32>,
    format: Option<String>,
    password: Option<String>,
    printing: Option<bool>,
    copying: Option<bool>,
    page_size: Option<String>,
    margin: Option<f64>,
    ranges: Option<String>,
    order: Option<String>,
    per_file: Option<u32>,
    per_sheet: Option<u32>,
    count: Option<u32>,
    at_start: Option<bool>,
    style: Option<String>,
    start: Option<i64>,
    title: Option<String>,
    author: Option<String>,
    subject: Option<String>,
    keywords: Option<String>,
    creator: Option<String>,
    producer: Option<String>,
    date: Option<String>,
    header_left: Option<String>,
    header_center: Option<String>,
    header_right: Option<String>,
    footer_left: Option<String>,
    footer_center: Option<String>,
    footer_right: Option<String>,
}

impl Options {
    fn text(&self) -> String {
        self.text.clone().unwrap_or_else(|| "PDF Garage".to_string())
    }
    fn font_size(&self) -> f64 {
        self.font_size.unwrap_or(48.0).clamp(4.0, 400.0)
    }
    fn opacity(&self) -> f64 {
        self.opacity.unwrap_or(0.3).clamp(0.02, 1.0)
    }
    fn diagonal(&self) -> bool {
        self.diagonal.unwrap_or(true)
    }
    fn repeat(&self) -> bool {
        self.repeat.unwrap_or(false)
    }
    fn angle(&self) -> i64 {
        self.angle.unwrap_or(90)
    }
    fn color(&self) -> (f64, f64, f64) {
        parse_color(self.color.as_deref().unwrap_or("#808080"))
    }
    fn password(&self) -> String {
        self.password.clone().unwrap_or_default()
    }
}

fn parse_color(value: &str) -> (f64, f64, f64) {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        ) {
            return (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
        }
    }
    (0.5, 0.5, 0.5)
}

/// Parse `"1-3,5,9-11"` into a sorted, de-duplicated page list.
fn parse_pages(value: &str) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for chunk in value.split(|c| c == ',' || c == ';' || c == ' ') {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }
        if let Some((a, b)) = chunk.split_once('-') {
            if let (Ok(a), Ok(b)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                if hi - lo <= 5_000 {
                    for n in lo..=hi {
                        out.push(n);
                    }
                }
            }
        } else if let Ok(n) = chunk.parse::<u32>() {
            out.push(n);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Parse `"3,1,2"` keeping the order the user typed (unlike `parse_pages`,
/// which sorts). Ranges run forwards, or backwards when written `5-2`.
fn parse_order(value: &str) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for chunk in value.split(|c| c == ',' || c == ';' || c == ' ') {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }
        if let Some((a, b)) = chunk.split_once('-') {
            if let (Ok(a), Ok(b)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                if hi - lo <= 5_000 {
                    if a <= b {
                        for n in lo..=hi {
                            out.push(n);
                        }
                    } else {
                        for n in (lo..=hi).rev() {
                            out.push(n);
                        }
                    }
                }
            }
        } else if let Ok(n) = chunk.parse::<u32>() {
            out.push(n);
        }
    }
    out
}

fn read_files(files: &js_sys::Array) -> Vec<Vec<u8>> {
    let mut out = Vec::with_capacity(files.length() as usize);
    for i in 0..files.length() {
        let value = files.get(i);
        if js_sys::Uint8Array::instanceof(&value) {
            out.push(js_sys::Uint8Array::new(&value).to_vec());
        } else if js_sys::ArrayBuffer::instanceof(&value) {
            let buffer = js_sys::ArrayBuffer::from(value);
            out.push(js_sys::Uint8Array::new(&buffer).to_vec());
        }
    }
    out
}

fn make_result(filename: &str, mime: &str, bytes: Vec<u8>) -> Result<JsValue, JsValue> {
    let object = js_sys::Object::new();
    let array = js_sys::Uint8Array::from(bytes.as_slice());
    js_sys::Reflect::set(&object, &JsValue::from_str("filename"), &JsValue::from_str(filename))?;
    js_sys::Reflect::set(&object, &JsValue::from_str("mime"), &JsValue::from_str(mime))?;
    js_sys::Reflect::set(&object, &JsValue::from_str("size"), &JsValue::from_f64(bytes.len() as f64))?;
    js_sys::Reflect::set(&object, &JsValue::from_str("data"), &array)?;
    Ok(object.into())
}

fn fail(message: String) -> JsValue {
    JsValue::from_str(&message)
}

/// Run a tool. `files` is an array of `Uint8Array`, `options` a plain object.
#[wasm_bindgen]
pub fn run(tool: &str, files: js_sys::Array, options: JsValue) -> Result<JsValue, JsValue> {
    let opts: Options = if options.is_undefined() || options.is_null() {
        Options::default()
    } else {
        serde_wasm_bindgen::from_value(options).unwrap_or_default()
    };
    let inputs = read_files(&files);

    if inputs.is_empty() && tool != "images-to-pdf" {
        return Err(fail("Choose a file first.".to_string()));
    }

    let outcome = match tool {
        "merge" => engine::merge(&inputs).and_then(|bytes| {
            make_result("pdf-garage-merged.pdf", "application/pdf", bytes)
                .map_err(|e| format!("{e:?}"))
        }),

        "split" => {
            let ranges = opts
                .ranges
                .as_deref()
                .map(|r| {
                    let mut groups = Vec::new();
                    for part in r.split(',') {
                        if let Some((a, b)) = part.trim().split_once('-') {
                            if let (Ok(a), Ok(b)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) {
                                groups.push((a, b));
                            }
                        } else if let Ok(n) = part.trim().parse::<u32>() {
                            groups.push((n, n));
                        }
                    }
                    groups
                })
                .filter(|g| !g.is_empty());

            engine::split(&inputs[0], ranges).and_then(|parts| {
                if parts.len() == 1 {
                    let (name, bytes) = parts.into_iter().next().unwrap();
                    let filename = name.rsplit('/').next().unwrap_or("split.pdf").to_string();
                    make_result(&filename, "application/pdf", bytes).map_err(|e| format!("{e:?}"))
                } else {
                    let archive = zip::build(&parts);
                    make_result("pdf-garage-split.zip", "application/zip", archive)
                        .map_err(|e| format!("{e:?}"))
                }
            })
        }

        "compress" => engine::compress(&inputs[0]).and_then(|bytes| {
            make_result("pdf-garage-compressed.pdf", "application/pdf", bytes)
                .map_err(|e| format!("{e:?}"))
        }),

        "rotate" => {
            let pages = opts.pages.as_deref().map(parse_pages).filter(|p| !p.is_empty());
            engine::rotate(&inputs[0], opts.angle(), pages).and_then(|bytes| {
                make_result("pdf-garage-rotated.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "watermark" => {
            let options = WatermarkOptions {
                text: opts.text(),
                font_size: opts.font_size(),
                opacity: opts.opacity(),
                color: opts.color(),
                diagonal: opts.diagonal(),
                repeat: opts.repeat(),
            };
            engine::watermark(&inputs[0], &options).and_then(|bytes| {
                make_result("pdf-garage-watermarked.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "page-numbers" => {
            let options = NumberingOptions {
                position: opts
                    .position
                    .clone()
                    .unwrap_or_else(|| "bottom-center".to_string()),
                start_at: opts.start_at.unwrap_or(1).max(1),
                font_size: opts.font_size.unwrap_or(11.0).clamp(6.0, 72.0),
                format: opts.format.clone().unwrap_or_else(|| "{n}".to_string()),
            };
            engine::page_numbers(&inputs[0], &options).and_then(|bytes| {
                make_result("pdf-garage-numbered.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "delete-pages" => {
            let pages = parse_pages(opts.pages.as_deref().unwrap_or(""));
            engine::delete_pages(&inputs[0], &pages).and_then(|bytes| {
                make_result("pdf-garage-edited.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "extract-text" => engine::extract_text(&inputs[0]).and_then(|text| {
            make_result(
                "pdf-garage-text.txt",
                "text/plain;charset=utf-8",
                text.into_bytes(),
            )
            .map_err(|e| format!("{e:?}"))
        }),

        "images-to-pdf" => {
            let size = match opts.page_size.as_deref() {
                Some("a4") => PageSize::A4,
                Some("letter") => PageSize::Letter,
                _ => PageSize::Fit,
            };
            engine::images_to_pdf(&inputs, size, opts.margin.unwrap_or(24.0))
                .and_then(|bytes| {
                    make_result("pdf-garage-images.pdf", "application/pdf", bytes)
                        .map_err(|e| format!("{e:?}"))
                })
        }

        "unlock" => engine::unlock(&inputs[0], &opts.password()).and_then(|bytes| {
            make_result("pdf-garage-unlocked.pdf", "application/pdf", bytes)
                .map_err(|e| format!("{e:?}"))
        }),

        "protect" => {
            let printing = opts.printing.unwrap_or(true);
            let copying = opts.copying.unwrap_or(false);
            engine::protect(&inputs[0], &opts.password(), printing, copying).and_then(|bytes| {
                make_result("pdf-garage-protected.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        // ---- page structure ------------------------------------------------

        "extract-pages" => {
            let pages = parse_pages(opts.pages.as_deref().unwrap_or(""));
            tools::extract_pages(&inputs[0], &pages)
                .and_then(|bytes| {
                    make_result("pdf-garage-extracted.pdf", "application/pdf", bytes)
                        .map_err(|e| format!("{e:?}"))
                })
        }

        "divide-pages" => {
            let per_file = opts.per_file.unwrap_or(1).max(1) as usize;
            tools::divide_pages(&inputs[0], per_file).and_then(|parts| {
                if parts.len() == 1 {
                    let (name, bytes) = parts.into_iter().next().unwrap();
                    let filename = name.rsplit('/').next().unwrap_or("divided.pdf").to_string();
                    make_result(&filename, "application/pdf", bytes).map_err(|e| format!("{e:?}"))
                } else {
                    make_result("pdf-garage-divided.zip", "application/zip", zip::build(&parts))
                        .map_err(|e| format!("{e:?}"))
                }
            })
        }

        "reverse-pages" => tools::reverse_pages(&inputs[0]).and_then(|bytes| {
            make_result("pdf-garage-reversed.pdf", "application/pdf", bytes)
                .map_err(|e| format!("{e:?}"))
        }),

        "organize-pdf" => {
            let order = parse_order(opts.order.as_deref().unwrap_or(""));
            tools::organize_pages(&inputs[0], &order).and_then(|bytes| {
                make_result("pdf-garage-organized.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "add-blank-page" => {
            let count = opts.count.unwrap_or(1) as usize;
            let at_start = opts.at_start.unwrap_or(false);
            tools::add_blank_pages(&inputs[0], count, at_start).and_then(|bytes| {
                make_result("pdf-garage-blank-pages.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "remove-blank-pages" => tools::remove_blank_pages(&inputs[0]).and_then(|bytes| {
            make_result("pdf-garage-blanks-removed.pdf", "application/pdf", bytes)
                .map_err(|e| format!("{e:?}"))
        }),

        "alternate-merge" => {
            if inputs.len() < 2 {
                return Err(fail("Choose two PDFs to interleave.".to_string()));
            }
            tools::alternate_merge(&inputs[0], &inputs[1]).and_then(|bytes| {
                make_result("pdf-garage-interleaved.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "crop-pdf" => {
            let margin = opts.margin.unwrap_or(24.0).max(0.0);
            tools::crop_pages(&inputs[0], margin, margin, margin, margin).and_then(|bytes| {
                make_result("pdf-garage-cropped.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "n-up-pdf" => {
            let per_sheet = opts.per_sheet.unwrap_or(4) as usize;
            let margin = opts.margin.unwrap_or(18.0);
            tools::n_up(&inputs[0], per_sheet, margin).and_then(|bytes| {
                make_result("pdf-garage-nup.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "booklet" => {
            let margin = opts.margin.unwrap_or(18.0);
            tools::booklet(&inputs[0], margin).and_then(|bytes| {
                make_result("pdf-garage-booklet.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        // ---- metadata & info ----------------------------------------------

        "view-metadata" => tools::view_metadata(&inputs[0])
            .and_then(|text| {
                make_result(
                    "pdf-garage-metadata.json",
                    "application/json",
                    text.into_bytes(),
                )
                .map_err(|e| format!("{e:?}"))
            }),

        "edit-metadata" => {
            let meta = tools::Metadata {
                title: opts.title.clone().unwrap_or_default(),
                author: opts.author.clone().unwrap_or_default(),
                subject: opts.subject.clone().unwrap_or_default(),
                keywords: opts.keywords.clone().unwrap_or_default(),
                creator: opts.creator.clone().unwrap_or_default(),
                producer: opts.producer.clone().unwrap_or_default(),
            };
            tools::edit_metadata(&inputs[0], &meta).and_then(|bytes| {
                make_result("pdf-garage-metadata-set.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "remove-metadata" => tools::remove_metadata(&inputs[0]).and_then(|bytes| {
            make_result("pdf-garage-clean.pdf", "application/pdf", bytes)
                .map_err(|e| format!("{e:?}"))
        }),

        "page-dimensions" => tools::page_dimensions(&inputs[0]).and_then(|text| {
            make_result(
                "pdf-garage-dimensions.json",
                "application/json",
                text.into_bytes(),
            )
            .map_err(|e| format!("{e:?}"))
        }),

        "timestamp-pdf" => {
            let date = opts.date.clone().unwrap_or_default();
            tools::timestamp_now(&inputs[0], &date).and_then(|bytes| {
                make_result("pdf-garage-timestamped.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "repair-pdf" => tools::repair(&inputs[0]).and_then(|bytes| {
            make_result("pdf-garage-repaired.pdf", "application/pdf", bytes)
                .map_err(|e| format!("{e:?}"))
        }),

        // ---- stamping ------------------------------------------------------

        "header-footer" => {
            let options = tools::HeaderFooter {
                header_left: opts.header_left.clone().unwrap_or_default(),
                header_center: opts.header_center.clone().unwrap_or_default(),
                header_right: opts.header_right.clone().unwrap_or_default(),
                footer_left: opts.footer_left.clone().unwrap_or_default(),
                footer_center: opts.footer_center.clone().unwrap_or_default(),
                footer_right: opts.footer_right.clone().unwrap_or_default(),
                font_size: opts.font_size.unwrap_or(9.0).clamp(6.0, 24.0),
                color: opts.color(),
            };
            tools::header_footer(&inputs[0], &options).and_then(|bytes| {
                make_result("pdf-garage-header-footer.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "add-stamps" => {
            let stamp = tools::Stamp {
                text: opts.text.clone().unwrap_or_default(),
                position: opts
                    .position
                    .clone()
                    .unwrap_or_else(|| "top-right".to_string()),
                font_size: opts.font_size.unwrap_or(13.0).clamp(6.0, 96.0),
                color: opts.color(),
                opacity: opts.opacity(),
            };
            tools::add_stamp(&inputs[0], &stamp).and_then(|bytes| {
                make_result("pdf-garage-stamped.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "background-color" => {
            let color = opts.color();
            tools::background_color(&inputs[0], color).and_then(|bytes| {
                make_result("pdf-garage-background.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "add-page-labels" => {
            let style = opts
                .style
                .clone()
                .unwrap_or_else(|| "decimal".to_string());
            let start = opts.start.unwrap_or(1);
            tools::page_labels(&inputs[0], &style, start).and_then(|bytes| {
                make_result("pdf-garage-labels.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        // ---- security & sanitising -----------------------------------------

        "change-permissions" => {
            let printing = opts.printing.unwrap_or(true);
            let copying = opts.copying.unwrap_or(false);
            tools::change_permissions(&inputs[0], &opts.password(), printing, copying).and_then(
                |bytes| {
                    make_result("pdf-garage-permissions.pdf", "application/pdf", bytes)
                        .map_err(|e| format!("{e:?}"))
                },
            )
        }

        "remove-restrictions" => tools::remove_restrictions(&inputs[0]).and_then(|bytes| {
            make_result("pdf-garage-unrestricted.pdf", "application/pdf", bytes)
                .map_err(|e| format!("{e:?}"))
        }),

        "sanitize-pdf" => tools::sanitize(&inputs[0]).and_then(|bytes| {
            make_result("pdf-garage-sanitized.pdf", "application/pdf", bytes)
                .map_err(|e| format!("{e:?}"))
        }),

        "remove-annotations" => tools::remove_annotations(&inputs[0]).and_then(|bytes| {
            make_result("pdf-garage-no-annotations.pdf", "application/pdf", bytes)
                .map_err(|e| format!("{e:?}"))
        }),

        // ---- text documents ------------------------------------------------

        "txt-to-pdf" => {
            let text = String::from_utf8_lossy(&inputs[0]).to_string();
            tools::text_to_pdf(&text, "Document").and_then(|bytes| {
                make_result("pdf-garage-text.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "markdown-to-pdf" => {
            let text = String::from_utf8_lossy(&inputs[0]).to_string();
            tools::markdown_to_pdf(&text).and_then(|bytes| {
                make_result("pdf-garage-markdown.pdf", "application/pdf", bytes)
                    .map_err(|e| format!("{e:?}"))
            })
        }

        "pdf-to-markdown" => tools::pdf_to_markdown(&inputs[0]).and_then(|bytes| {
            make_result(
                "pdf-garage-markdown.md",
                "text/markdown;charset=utf-8",
                bytes,
            )
            .map_err(|e| format!("{e:?}"))
        }),

        "pdf-to-json" => tools::pdf_to_json(&inputs[0]).and_then(|bytes| {
            make_result(
                "pdf-garage-structure.json",
                "application/json",
                bytes,
            )
            .map_err(|e| format!("{e:?}"))
        }),

        other => Err(format!("Unknown tool: {other}")),
    };

    outcome.map_err(fail)
}
/// Inspect a PDF and return `"pages|width|height|encrypted"`.
#[wasm_bindgen]
pub fn inspect_pdf(bytes: &[u8]) -> Result<String, JsValue> {
    engine::inspect(bytes).map_err(fail)
}

/// Version string surfaced in the UI.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}


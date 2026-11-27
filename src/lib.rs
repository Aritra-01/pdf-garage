//! PDF Garage â€” WebAssembly entry point.
//!
//! The entire PDF toolkit lives in `engine`, written in pure Rust. This module
//! exposes a single `run` function to JavaScript; the browser does all the work
//! locally, so files never leave the user's machine.

mod engine;
mod security;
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


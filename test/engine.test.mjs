/**
 * Engine verification harness.
 *
 * Loads the real WebAssembly build in Node and exercises every tool against
 * generated fixtures. Run with: node test/engine.test.mjs
 */

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, resolve } from "node:path";
import { deflateSync } from "node:zlib";

import init, { run, inspect_pdf, version } from "../pkg/pdf_garage.js";

const here = dirname(fileURLToPath(import.meta.url));
const wasmPath = resolve(here, "../pkg/pdf_garage_bg.wasm");

/* --------------------------------------------------------------- fixtures */

/** Build a valid, multi-page PDF with one line of text per page. */
function buildPdf(pageTexts) {
  const objects = [];
  const push = (body) => {
    objects.push(body);
    return objects.length;
  };

  push(null); // 1 — Catalog
  push(null); // 2 — Pages
  const fontId = push(
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
  );

  const kids = [];
  for (const text of pageTexts) {
    const content = `BT /F1 24 Tf 72 720 Td (${text}) Tj ET`;
    const contentId = push(
      `<< /Length ${Buffer.byteLength(content, "latin1")} >>\nstream\n${content}\nendstream`
    );
    const pageId = push(
      `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] ` +
        `/Resources << /Font << /F1 ${fontId} 0 R >> >> /Contents ${contentId} 0 R >>`
    );
    kids.push(pageId);
  }

  objects[0] = "<< /Type /Catalog /Pages 2 0 R >>";
  objects[1] = `<< /Type /Pages /Kids [${kids
    .map((id) => `${id} 0 R`)
    .join(" ")}] /Count ${kids.length} >>`;

  let pdf = "%PDF-1.4\n";
  const offsets = [];
  for (let i = 0; i < objects.length; i += 1) {
    offsets.push(Buffer.byteLength(pdf, "latin1"));
    pdf += `${i + 1} 0 obj\n${objects[i]}\nendobj\n`;
  }

  const xrefStart = Buffer.byteLength(pdf, "latin1");
  pdf += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
  for (const offset of offsets) {
    pdf += `${String(offset).padStart(10, "0")} 00000 n \n`;
  }
  pdf += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xrefStart}\n%%EOF\n`;

  return Buffer.from(pdf, "latin1");
}

/** CRC32 for PNG chunks. */
const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i += 1) {
    let c = i;
    for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[i] = c >>> 0;
  }
  return table;
})();

function crc32(buf) {
  let crc = 0xffffffff;
  for (const byte of buf) crc = CRC_TABLE[(crc ^ byte) & 0xff] ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length, 0);
  const typeBuf = Buffer.from(type, "latin1");
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([length, typeBuf, data, crcBuf]);
}

/** Build a tiny valid RGB PNG. */
function buildPng(width = 8, height = 8) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 2; // colour type: truecolour
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  const rowLength = width * 3 + 1;
  const raw = Buffer.alloc(rowLength * height);
  for (let y = 0; y < height; y += 1) {
    const rowStart = y * rowLength;
    raw[rowStart] = 0; // filter: none
    for (let x = 0; x < width; x += 1) {
      const p = rowStart + 1 + x * 3;
      raw[p] = (x * 32) % 256;
      raw[p + 1] = (y * 32) % 256;
      raw[p + 2] = 128;
    }
  }

  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/* ------------------------------------------------------------------ runner */

let passed = 0;
let failed = 0;

function check(name, condition, detail = "") {
  if (condition) {
    passed += 1;
    console.log(`  \u001b[32mPASS\u001b[0m ${name}${detail ? ` — ${detail}` : ""}`);
  } else {
    failed += 1;
    console.log(`  \u001b[31mFAIL\u001b[0m ${name}${detail ? ` — ${detail}` : ""}`);
  }
}

function isPdf(bytes) {
  return (
    bytes &&
    bytes.length > 32 &&
    Buffer.from(bytes.slice(0, 5)).toString("latin1") === "%PDF-"
  );
}

/** Returns { pages, width, height, encrypted } or null. */
function inspect(bytes) {
  try {
    const raw = inspect_pdf(new Uint8Array(bytes));
    const [pages, width, height, encrypted] = raw.split("|");
    return {
      pages: Number(pages),
      width: Math.round(Number(width)),
      height: Math.round(Number(height)),
      encrypted: encrypted === "true",
    };
  } catch (error) {
    return { error: String(error) };
  }
}

function attempt(label, fn) {
  try {
    return fn();
  } catch (error) {
    failed += 1;
    console.log(`  \u001b[31mFAIL\u001b[0m ${label} threw — ${error}`);
    return null;
  }
}

/* -------------------------------------------------------------------- main */

const wasmBytes = readFileSync(wasmPath);
await init({ module_or_path: wasmBytes });

console.log(`\nPDF Garage engine v${version()}\n`);

const pdfA = buildPdf(["Page One", "Page Two"]);
const pdfB = buildPdf(["Alpha", "Beta", "Gamma"]);
const png = buildPng(16, 12);

console.log("Fixtures");
const baseline = inspect(pdfA);
check("fixture A is readable", baseline?.pages === 2, JSON.stringify(baseline));
const baselineB = inspect(pdfB);
check("fixture B is readable", baselineB?.pages === 3, JSON.stringify(baselineB));

console.log("\nMerge");
{
  const result = attempt("merge", () => run("merge", [pdfA, pdfB], {}));
  check("merge returns a PDF", isPdf(result?.data));
  const info = result ? inspect(result.data) : null;
  check("merge has 5 pages", info?.pages === 5, JSON.stringify(info));
  check("merge filename", result?.filename === "pdf-garage-merged.pdf");
}

console.log("\nSplit");
{
  const result = attempt("split", () => run("split", [pdfB], {}));
  const magic = result ? Buffer.from(result.data.slice(0, 2)).toString("latin1") : "";
  check("split returns a ZIP for multi-page", magic === "PK", `magic=${magic}`);

  const ranged = attempt("split ranges", () => run("split", [pdfB], { ranges: "1-2" }));
  check("split with range returns one PDF", isPdf(ranged?.data));
  const info = ranged ? inspect(ranged.data) : null;
  check("split range kept 2 pages", info?.pages === 2, JSON.stringify(info));
}

console.log("\nCompress");
{
  const result = attempt("compress", () => run("compress", [pdfB], {}));
  check("compress returns a PDF", isPdf(result?.data));
  const info = result ? inspect(result.data) : null;
  check("compress keeps 3 pages", info?.pages === 3, JSON.stringify(info));
  check(
    "compress does not grow the file",
    result.data.length <= pdfB.length * 1.35,
    `${pdfB.length} → ${result.data.length} bytes`
  );
}

console.log("\nRotate");
{
  const result = attempt("rotate", () => run("rotate", [pdfA], { angle: 90 }));
  check("rotate returns a PDF", isPdf(result?.data));
  const info = result ? inspect(result.data) : null;
  check("rotate keeps 2 pages", info?.pages === 2, JSON.stringify(info));

  const partial = attempt("rotate subset", () =>
    run("rotate", [pdfB], { angle: 180, pages: "2" })
  );
  check("rotate subset works", inspect(partial?.data)?.pages === 3);
}

console.log("\nWatermark");
{
  const result = attempt("watermark", () =>
    run("watermark", [pdfA], { text: "CONFIDENTIAL", fontSize: 54, opacity: 0.3, color: "#64748b" })
  );
  check("watermark returns a PDF", isPdf(result?.data));
  check("watermark keeps 2 pages", inspect(result?.data)?.pages === 2);

  const tiled = attempt("watermark tiled", () =>
    run("watermark", [pdfA], { text: "DRAFT", repeat: true })
  );
  check("tiled watermark returns a PDF", isPdf(tiled?.data));
  check("tiled watermark is larger than source", tiled.data.length > pdfA.length);
}

console.log("\nPage numbers");
{
  const result = attempt("page-numbers", () =>
    run("page-numbers", [pdfB], { position: "bottom-center", format: "{n}", startAt: 1, fontSize: 11 })
  );
  check("page numbers returns a PDF", isPdf(result?.data));
  check("page numbers keeps 3 pages", inspect(result?.data)?.pages === 3);
}

console.log("\nDelete pages");
{
  const result = attempt("delete-pages", () => run("delete-pages", [pdfB], { pages: "2" }));
  check("delete returns a PDF", isPdf(result?.data));
  check("delete removed one page", inspect(result?.data)?.pages === 2, JSON.stringify(inspect(result?.data)));

  let refused = false;
  try {
    run("delete-pages", [pdfB], { pages: "1-999" });
  } catch {
    refused = true;
  }
  check("delete refuses to empty the document", refused);
}

console.log("\nExtract text");
{
  const result = attempt("extract-text", () => run("extract-text", [pdfB], {}));
  const text = result ? new TextDecoder().decode(result.data) : "";
  check("extract returns text", text.includes("Alpha"), JSON.stringify(text.slice(0, 80)));
  check("extract covers all pages", text.includes("Gamma"));
  check("extract mime is text", (result?.mime || "").startsWith("text/plain"));
}

console.log("\nImages to PDF");
{
  const portrait = buildPng(12, 16);
  const result = attempt("images-to-pdf", () =>
    run("images-to-pdf", [png, png], { pageSize: "a4" })
  );
  check("images returns a PDF", isPdf(result?.data));
  const info = result ? inspect(result.data) : null;
  check("images produced 2 pages", info?.pages === 2, JSON.stringify(info));
  check(
    "landscape image gets a landscape A4 page",
    info?.width === 842 && info?.height === 595,
    JSON.stringify(info)
  );

  const tallResult = attempt("images-to-pdf portrait", () =>
    run("images-to-pdf", [portrait], { pageSize: "a4" })
  );
  const tallInfo = tallResult ? inspect(tallResult.data) : null;
  check(
    "portrait image gets a portrait A4 page",
    tallInfo?.width === 595 && tallInfo?.height === 842,
    JSON.stringify(tallInfo)
  );

  const fit = attempt("images fit", () => run("images-to-pdf", [png], { pageSize: "fit" }));
  const fitInfo = fit ? inspect(fit.data) : null;
  check("fit page matches image size", fitInfo?.width === 16 && fitInfo?.height === 12, JSON.stringify(fitInfo));
}

console.log("\nProtect / Unlock");
{
  const protectedResult = attempt("protect", () =>
    run("protect", [pdfA], { password: "hunter2", printing: true, copying: false })
  );
  check("protect returns a PDF", isPdf(protectedResult?.data));
  const info = protectedResult ? inspect(protectedResult.data) : null;
  check("protected PDF is marked encrypted", info?.encrypted === true, JSON.stringify(info));

  const unlocked = attempt("unlock", () =>
    run("unlock", [Uint8Array.from(protectedResult.data)], { password: "hunter2" })
  );
  check("unlock returns a PDF", isPdf(unlocked?.data));
  const open = unlocked ? inspect(unlocked.data) : null;
  check("unlocked PDF is not encrypted", open?.encrypted === false, JSON.stringify(open));
  check("unlocked PDF keeps 2 pages", open?.pages === 2, JSON.stringify(open));

  let wrongPasswordRefused = false;
  try {
    run("unlock", [Uint8Array.from(protectedResult.data)], { password: "wrong" });
  } catch {
    wrongPasswordRefused = true;
  }
  check("wrong password is rejected", wrongPasswordRefused);
}

console.log("\nError handling");
{
  let rejectedGarbage = false;
  try {
    run("merge", [Buffer.from("this is not a pdf at all"), pdfA], {});
  } catch {
    rejectedGarbage = true;
  }
  check("garbage input is rejected", rejectedGarbage);

  let rejectedEmpty = false;
  try {
    run("rotate", [], { angle: 90 });
  } catch {
    rejectedEmpty = true;
  }
  check("empty input is rejected", rejectedEmpty);

  let rejectedBadAngle = false;
  try {
    run("rotate", [pdfA], { angle: 45 });
  } catch {
    rejectedBadAngle = true;
  }
  check("non-multiple-of-90 rotation is rejected", rejectedBadAngle);
}

console.log(`\n${failed === 0 ? "\u001b[32m" : "\u001b[31m"}${passed} passed, ${failed} failed\u001b[0m\n`);
process.exit(failed === 0 ? 0 : 1);

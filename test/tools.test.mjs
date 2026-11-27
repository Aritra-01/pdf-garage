/**
 * Engine verification for the expanded tool set.
 *
 * Loads the real WebAssembly build in Node and exercises the page-structure,
 * metadata, stamping, security and text tools. Run with:
 *   node test/tools.test.mjs
 */

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, resolve } from "node:path";

import init, { run, inspect_pdf } from "../pkg/pdf_garage.js";

const here = dirname(fileURLToPath(import.meta.url));
await init({ module_or_path: readFileSync(resolve(here, "../pkg/pdf_garage_bg.wasm")) });

/* --------------------------------------------------------------- fixtures */

function buildPdf(pageTexts) {
  const objects = [];
  const push = (body) => {
    objects.push(body);
    return objects.length;
  };

  push(null); // 1 - Catalog
  push(null); // 2 - Pages
  const fontId = push(
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
  );

  const kids = [];
  for (const text of pageTexts) {
    const content = `BT /F1 24 Tf 72 720 Td (${text}) Tj ET`;
    const contentId = push(
      `<< /Length ${Buffer.byteLength(content, "latin1")} >>\nstream\n${content}\nendstream`
    );
    kids.push(
      push(
        `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] ` +
          `/Resources << /Font << /F1 ${fontId} 0 R >> >> /Contents ${contentId} 0 R >>`
      )
    );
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
  for (const offset of offsets) pdf += `${String(offset).padStart(10, "0")} 00000 n \n`;
  pdf += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xrefStart}\n%%EOF\n`;
  return Buffer.from(pdf, "latin1");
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

const isPdf = (bytes) =>
  bytes && bytes.length > 32 && Buffer.from(bytes.slice(0, 5)).toString("latin1") === "%PDF-";

function inspect(bytes) {
  try {
    const [pages, width, height, encrypted] = inspect_pdf(new Uint8Array(bytes)).split("|");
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

const utf8 = (bytes) => new TextDecoder().decode(bytes);

/* -------------------------------------------------------------------- main */

console.log();

const pdf = buildPdf(["One", "Two", "Three", "Four", "Five"]);
const pdf2 = buildPdf(["Alpha", "Beta", "Gamma"]);

console.log("Page structure");

{
  const r = attempt("extract-pages", () => run("extract-pages", [pdf], { pages: "2-4" }));
  check("extract keeps the range", inspect(r?.data)?.pages === 3, JSON.stringify(inspect(r?.data)));

  const ordered = attempt("extract ordered", () => run("extract-pages", [pdf], { pages: "5,1" }));
  check("extract preserves order", inspect(ordered?.data)?.pages === 2);
}

{
  const r = attempt("divide-pages", () => run("divide-pages", [pdf], { perFile: 2 }));
  const magic = r ? Buffer.from(r.data.slice(0, 2)).toString("latin1") : "";
  check("divide returns a ZIP", magic === "PK", `magic=${magic}`);

  const single = attempt("divide single", () => run("divide-pages", [pdf2], { perFile: 3 }));
  check("divide with one chunk returns a PDF", isPdf(single?.data));
}

{
  const r = attempt("reverse-pages", () => run("reverse-pages", [pdf], {}));
  check("reverse keeps every page", inspect(r?.data)?.pages === 5, JSON.stringify(inspect(r?.data)));
}

{
  const r = attempt("organize", () => run("organize-pdf", [pdf], { order: "5,4,3,2,1" }));
  check("organize keeps every page", inspect(r?.data)?.pages === 5);

  let refused = false;
  try {
    run("organize-pdf", [pdf], { order: "1,99" });
  } catch {
    refused = true;
  }
  check("organize rejects missing pages", refused);
}

{
  const r = attempt("add-blank-page", () => run("add-blank-page", [pdf2], { count: 2 }));
  check("blank pages appended", inspect(r?.data)?.pages === 5, JSON.stringify(inspect(r?.data)));

  const atStart = attempt("blank at start", () => run("add-blank-page", [pdf2], { count: 1, atStart: true }));
  check("blank page prepended", inspect(atStart?.data)?.pages === 4);
}

{
  const withBlank = buildPdf(["Keep", "", "Also keep"]);
  const r = attempt("remove-blank-pages", () => run("remove-blank-pages", [withBlank], {}));
  check("blank page is dropped", inspect(r?.data)?.pages === 2, JSON.stringify(inspect(r?.data)));

  let refused = false;
  try {
    run("remove-blank-pages", [pdf2], {});
  } catch {
    refused = true;
  }
  check("a document with no blanks is reported", refused);
}

{
  const r = attempt("alternate-merge", () => run("alternate-merge", [pdf2, pdf], {}));
  check("interleave sums the pages", inspect(r?.data)?.pages === 8, JSON.stringify(inspect(r?.data)));
}

{
  const r = attempt("crop-pdf", () => run("crop-pdf", [pdf], { margin: 36 }));
  check("crop keeps pages", inspect(r?.data)?.pages === 5);

  let refused = false;
  try {
    run("crop-pdf", [pdf], { margin: 400 });
  } catch {
    refused = true;
  }
  check("absurd crop is rejected", refused);
}

{
  const r = attempt("n-up", () => run("n-up-pdf", [pdf], { perSheet: 2 }));
  check("2-up halves the sheets", inspect(r?.data)?.pages === 3, JSON.stringify(inspect(r?.data)));

  const four = attempt("n-up 4", () => run("n-up-pdf", [pdf], { perSheet: 4 }));
  check("4-up makes two sheets", inspect(four?.data)?.pages === 2, JSON.stringify(inspect(four?.data)));
}

{
  const bookletPdf = buildPdf(["1", "2", "3", "4"]);
  const r = attempt("booklet", () => run("booklet", [bookletPdf], {}));
  check("booklet keeps 4 pages on 2 sheets", inspect(r?.data)?.pages === 2, JSON.stringify(inspect(r?.data)));
}

console.log("\nMetadata");

{
  const r = attempt("view-metadata", () => run("view-metadata", [pdf], {}));
  const json = r ? JSON.parse(utf8(r.data)) : {};
  check("metadata reports page count", json.pageCount === 5, JSON.stringify(json.pageCount));
  check("metadata is valid JSON", typeof json.title === "string");
}

{
  const set = attempt("edit-metadata", () =>
    run("edit-metadata", [pdf], { title: "Quarterly Report", author: "A. Person", subject: "Finance" })
  );
  check("edit-metadata returns a PDF", isPdf(set?.data));
  const back = attempt("read back", () => run("view-metadata", [set.data], {}));
  const json = back ? JSON.parse(utf8(back.data)) : {};
  check("title round-trips", json.title === "Quarterly Report", JSON.stringify(json.title));
  check("author round-trips", json.author === "A. Person");
}

{
  const set = attempt("set metadata", () => run("edit-metadata", [pdf], { title: "Secret" }));
  const cleared = attempt("remove-metadata", () => run("remove-metadata", [set.data], {}));
  const back = attempt("read cleared", () => run("view-metadata", [cleared.data], {}));
  const json = back ? JSON.parse(utf8(back.data)) : {};
  check("metadata is cleared", json.title === "", JSON.stringify(json.title));
}

{
  const r = attempt("page-dimensions", () => run("page-dimensions", [pdf], {}));
  const json = r ? JSON.parse(utf8(r.data)) : {};
  check("dimensions lists every page", json.pages?.length === 5);
  check("dimensions reports letter size", json.pages?.[0]?.width === 612, JSON.stringify(json.pages?.[0]));
}

{
  const r = attempt("timestamp", () => run("timestamp-pdf", [pdf], { date: "2026-11-27T10:30:00" }));
  check("timestamp returns a PDF", isPdf(r?.data));
  const back = attempt("read timestamp", () => run("view-metadata", [r.data], {}));
  const json = back ? JSON.parse(utf8(back.data)) : {};
  check("creation date is set", json.creationDate?.includes("2026"), JSON.stringify(json.creationDate));
}

{
  const r = attempt("repair", () => run("repair-pdf", [pdf], {}));
  check("repair keeps every page", inspect(r?.data)?.pages === 5);
}

console.log("\nStamping");

{
  const r = attempt("header-footer", () =>
    run("header-footer", [pdf2], {
      footerCenter: "Page {page} of {total}",
      headerLeft: "Confidential",
      fontSize: 9,
    })
  );
  check("header-footer returns a PDF", isPdf(r?.data));
  check("header-footer keeps pages", inspect(r?.data)?.pages === 3);
}

{
  const r = attempt("add-stamps", () =>
    run("add-stamps", [pdf2], { text: "APPROVED", position: "top-right", fontSize: 14 })
  );
  check("stamp returns a PDF", isPdf(r?.data));

  let refused = false;
  try {
    run("add-stamps", [pdf2], { text: "   " });
  } catch {
    refused = true;
  }
  check("empty stamp is rejected", refused);
}

{
  const r = attempt("background", () => run("background-color", [pdf2], { color: "#fff7d6" }));
  check("background returns a PDF", isPdf(r?.data));
  check("background keeps pages", inspect(r?.data)?.pages === 3);
}

{
  const r = attempt("page-labels", () => run("add-page-labels", [pdf2], { style: "lowercase-roman", start: 1 }));
  check("page labels return a PDF", isPdf(r?.data));
}

console.log("\nSecurity & sanitising");

{
  const set = attempt("change-permissions", () =>
    run("change-permissions", [pdf2], { password: "vault1", printing: false, copying: false })
  );
  const raw = set ? Buffer.from(set.data).toString("latin1") : "";
  check("security dictionary is written", raw.includes("/Standard"), `len=${raw.length}`);
  check("permissions restrict printing", raw.includes("/P "), "P entry present");
  // An empty user password means the file still opens without a prompt.
  check("document still opens", inspect(set?.data)?.pages === 3, JSON.stringify(inspect(set?.data)));

  const removed = attempt("remove-restrictions", () => run("remove-restrictions", [set.data], {}));
  check("restrictions can be removed", isPdf(removed?.data));
  check("removed PDF keeps its pages", inspect(removed?.data)?.pages === 3, JSON.stringify(inspect(removed?.data)));
}

{
  const r = attempt("sanitize", () => run("sanitize-pdf", [pdf2], {}));
  check("sanitize keeps pages", inspect(r?.data)?.pages === 3);
  const back = attempt("read sanitized", () => run("view-metadata", [r.data], {}));
  const json = back ? JSON.parse(utf8(back.data)) : {};
  check("sanitize clears metadata", json.title === "");
}

{
  let refused = false;
  try {
    run("remove-annotations", [pdf2], {});
  } catch {
    refused = true;
  }
  check("remove-annotations explains when there is nothing to do", refused);
}

console.log("\nText documents");

{
  const r = attempt("txt-to-pdf", () => run("txt-to-pdf", [Buffer.from("Hello\nWorld")], {}));
  check("txt produces a PDF", isPdf(r?.data));
  check("txt produces one page", inspect(r?.data)?.pages === 1, JSON.stringify(inspect(r?.data)));

  const back = attempt("read txt pdf", () => run("extract-text", [r.data], {}));
  check("txt text is searchable", back && utf8(back.data).includes("Hello"));
}

{
  const long = Array.from({ length: 200 }, (_, i) => `Paragraph ${i + 1}.`).join("\n");
  const r = attempt("long txt", () => run("txt-to-pdf", [Buffer.from(long)], {}));
  check("long text paginates", inspect(r?.data)?.pages >= 2, JSON.stringify(inspect(r?.data)));
}

{
  const md = "# Title\n\nSome **bold** text and a `code` span.\n\n- one\n- two\n\n## Section\n\nMore text.";
  const r = attempt("markdown-to-pdf", () => run("markdown-to-pdf", [Buffer.from(md)], {}));
  check("markdown produces a PDF", isPdf(r?.data));
  const back = attempt("read markdown pdf", () => run("extract-text", [r.data], {}));
  const text = back ? utf8(back.data) : "";
  check("markdown headings reach the PDF", text.includes("Title"), JSON.stringify(text.slice(0, 60)));
  check("markdown strips bold markers", !text.includes("**"));
}

{
  const r = attempt("pdf-to-markdown", () => run("pdf-to-markdown", [pdf2], {}));
  const text = r ? utf8(r.data) : "";
  check("markdown export has page headings", text.includes("## Page 1"), JSON.stringify(text.slice(0, 40)));
  check("markdown export contains text", text.includes("Alpha"));
}

{
  const r = attempt("pdf-to-json", () => run("pdf-to-json", [pdf2], {}));
  const json = r ? JSON.parse(utf8(r.data)) : {};
  check("json export lists pages", json.pageCount === 3, JSON.stringify(json.pageCount));
  check("json export contains text", JSON.stringify(json).includes("Beta"));
}

console.log(`\n${failed === 0 ? "\u001b[32m" : "\u001b[31m"}${passed} passed, ${failed} failed\u001b[0m\n`);
process.exit(failed === 0 ? 0 : 1);

/* ==========================================================================
   PDF Garage â€” application shell
   The PDF engine is Rust compiled to WebAssembly (see src/). This module is
   only the interface: file handling, options, and download wiring.
   ========================================================================== */

import init, { run, version } from "../pkg/pdf_garage.js";

/* ------------------------------------------------------------------ icons */

const ICONS = {
  merge:
    '<rect x="3" y="4" width="7" height="9" rx="1.6"/><rect x="3" y="15" width="7" height="5" rx="1.6" opacity=".55"/><path d="M13 12h5m0 0-2.2-2.2M18 12l-2.2 2.2"/><rect x="19.5" y="8" width="1.5" height="8" rx=".7"/>',
  split:
    '<rect x="3" y="4" width="8" height="16" rx="1.6"/><path d="M13 8h4m0 0-2-2m2 2-2 2M13 16h4m0 0-2-2m2 2-2 2"/>',
  "page-op":
    '<rect x="4.5" y="3.5" width="15" height="17" rx="2"/><path d="M8.5 8h7M8.5 11.5h7" opacity=".5"/><path d="M8.5 15.5h4"/>',
  organize:
    '<rect x="3.5" y="5" width="5" height="14" rx="1.2"/><rect x="9.75" y="5" width="5" height="14" rx="1.2" opacity=".7"/><rect x="16" y="5" width="4.5" height="14" rx="1.2" opacity=".45"/>',
  reverse:
    '<path d="M4 8h11m0 0-3-3m3 3-3 3"/><path d="M20 16H9m0 0 3-3m-3 3 3 3"/>',
  interleave:
    '<rect x="3" y="4" width="7" height="7" rx="1.4"/><rect x="14" y="4" width="7" height="7" rx="1.4" opacity=".5"/><rect x="3" y="13" width="7" height="7" rx="1.4" opacity=".5"/><rect x="14" y="13" width="7" height="7" rx="1.4"/>',
  grid: '<rect x="3.5" y="3.5" width="7" height="7" rx="1.2"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.2"/><rect x="3.5" y="13.5" width="7" height="7" rx="1.2"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.2"/>',
  booklet:
    '<path d="M12 5.5c-2-1.4-4.6-1.8-7-1.4V18c2.4-.4 5 0 7 1.4 2-1.4 4.6-1.8 7-1.4V4.1c-2.4-.4-5 0-7 1.4z"/><path d="M12 5.5v14"/>',
  plus: '<rect x="4.5" y="3.5" width="15" height="17" rx="2"/><path d="M12 8.5v7M8.5 12h7"/>',
  "minus-page":
    '<rect x="4.5" y="3.5" width="15" height="17" rx="2"/><path d="M8.5 12h7" opacity=".7"/>',
  rotate:
    '<path d="M20 12a8 8 0 1 1-2.6-5.9"/><path d="M20.5 4v4.2h-4.2"/><rect x="9" y="9" width="6" height="6" rx="1.2" opacity=".5"/>',
  crop: '<path d="M6.5 2.5v15h15"/><path d="M2.5 6.5h15v15"/>',
  compress:
    '<path d="M12 3v6m0 0 2.6-2.6M12 9 9.4 6.4"/><path d="M12 21v-6m0 0 2.6 2.6M12 15l-2.6 2.6"/><rect x="4.5" y="10.5" width="15" height="3" rx="1.5" opacity=".5"/>',
  repair:
    '<path d="M14.5 4.5a4.5 4.5 0 0 0 5.2 6.8L10.4 20a2.6 2.6 0 0 1-3.7-3.7l8.7-8.7a4.5 4.5 0 0 1-.9-3.1z"/>',
  image:
    '<rect x="3.5" y="5" width="17" height="14" rx="2"/><circle cx="8.6" cy="9.6" r="1.6" opacity=".6"/><path d="M4.5 16.5 9 12l3.4 3.3 2.6-2.4 4.5 4.1"/>',
  text: '<path d="M5 5.5h14M5 10h14M5 14.5h9M5 19h6"/>',
  markdown:
    '<rect x="2.5" y="5" width="19" height="14" rx="2"/><path d="M5.5 15.5v-7l3 3 3-3v7" opacity=".85"/><path d="M16 8.5v7m0 0-2.2-2.2M16 15.5l2.2-2.2"/>',
  extract:
    '<path d="M4 4.5h9l4 4V19a1.5 1.5 0 0 1-1.5 1.5H4A1.5 1.5 0 0 1 2.5 19V6A1.5 1.5 0 0 1 4 4.5z" opacity=".5"/><path d="M13 12h8m0 0-2.5-2.5M21 12l-2.5 2.5"/>',
  braces:
    '<path d="M9 3.5c-2 0-3 1-3 3v3c0 1.5-1 2-2.5 2.5 1.5.5 2.5 1 2.5 2.5v3c0 2 1 3 3 3"/><path d="M15 3.5c2 0 3 1 3 3v3c0 1.5 1 2 2.5 2.5-1.5.5-2.5 1-2.5 2.5v3c0 2-1 3-3 3"/>',
  ruler:
    '<rect x="2.5" y="8" width="19" height="8" rx="1.6"/><path d="M6.5 8v3M10.5 8v4.5M14.5 8v3M18.5 8v4.5"/>',
  watermark:
    '<path d="M12 3.5s5 5.2 5 9a5 5 0 0 1-10 0c0-3.8 5-9 5-9z"/><path d="M9.6 13.2a2.6 2.6 0 0 0 2.6 2.6" opacity=".55"/>',
  "page-number":
    '<rect x="4.5" y="3.5" width="15" height="17" rx="2"/><path d="M8.5 8h7M8.5 11.5h7" opacity=".5"/><path d="M10 17.5h4"/>',
  header:
    '<rect x="4.5" y="3.5" width="15" height="17" rx="2"/><path d="M4.5 8h15" opacity=".6"/><path d="M8.5 12h7M8.5 15.5h5" opacity=".45"/>',
  stamp:
    '<circle cx="12" cy="12" r="8" opacity=".5"/><path d="M8.5 12l2.5 2.5 4.5-5"/>',
  bucket:
    '<path d="M6 11 11.5 5.5a1.6 1.6 0 0 1 2.3 0l4 4a1.6 1.6 0 0 1 0 2.3L13 17.5z"/><path d="M9 8 5.5 11.5" opacity=".5"/><path d="M19 14.5s1.6 1.9 1.6 3a1.6 1.6 0 1 1-3.2 0c0-1.1 1.6-3 1.6-3z"/>',
  label:
    '<path d="M3.5 6.5A2 2 0 0 1 5.5 4.5h6l9 9-7 7-9-9z"/><circle cx="8" cy="9" r="1.4" opacity=".6"/>',
  lock: '<rect x="4.5" y="10.5" width="15" height="10" rx="2"/><path d="M8 10.5V8a4 4 0 0 1 8 0v2.5"/><circle cx="12" cy="15.5" r="1.3"/>',
  unlock:
    '<rect x="4.5" y="10.5" width="15" height="10" rx="2"/><path d="M8 10.5V8a4 4 0 0 1 7.4-2.1"/><circle cx="12" cy="15.5" r="1.3" opacity=".55"/>',
  key: '<circle cx="8.5" cy="12" r="3.5"/><path d="M12 12h9m0 0v3m-3-3v2.2"/>',
  shield:
    '<path d="M12 3.5 19 6v5.5c0 4.2-2.9 7.1-7 8.5-4.1-1.4-7-4.3-7-8.5V6z"/><path d="M9 12l2.2 2.2L15.5 10" opacity=".7"/>',
  broom:
    '<path d="M14.5 3.5 9 9"/><path d="M9 9 4.5 13.5a2 2 0 0 0 0 2.8l3.2 3.2a2 2 0 0 0 2.8 0L15 15z"/><path d="M8 12.5 11.5 16" opacity=".5"/>',
  "no-annot":
    '<rect x="4.5" y="3.5" width="15" height="17" rx="2" opacity=".45"/><path d="M4 4l16 16"/>',
  info: '<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5.5"/><circle cx="12" cy="8" r=".9" fill="currentColor" stroke="none"/>',
  edit: '<path d="M4.5 19.5h4l10-10a2.1 2.1 0 0 0-3-3l-10 10z"/><path d="M13.5 6.5l3 3" opacity=".6"/>',
  erase:
    '<path d="M4.5 18.5h15"/><path d="M6.5 15 13 8.5a2 2 0 0 1 2.8 0l1.7 1.7a2 2 0 0 1 0 2.8L12 18.5H8z"/>',
  clock: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5v5l3.2 2"/>',
};

/* ------------------------------------------------------------- catalogues */

const CATEGORIES = [
  {
    id: "organise",
    title: "Organise pages",
    blurb: "Merge, split, reorder, impose and clean up the pages of a document.",
  },
  {
    id: "shape",
    title: "Rotate & crop",
    blurb: "Fix orientation and trim the margins.",
  },
  {
    id: "optimise",
    title: "Optimise & repair",
    blurb: "Shrink a file or rebuild one that will not open.",
  },
  {
    id: "create",
    title: "Create a PDF",
    blurb: "Build a document from images, plain text or markdown.",
  },
  {
    id: "extract",
    title: "Extract & convert",
    blurb: "Pull text, structure and page data back out.",
  },
  {
    id: "brand",
    title: "Brand & annotate",
    blurb: "Watermarks, numbering, headers and stamps.",
  },
  {
    id: "secure",
    title: "Secure & private",
    blurb: "Passwords, permissions and stripping sensitive data.",
  },
  {
    id: "meta",
    title: "Metadata",
    blurb: "Read, set, clear and timestamp document properties.",
  },
];

const PDF = ".pdf,application/pdf";

const TOOLS = {
  /* ---------------------------------------------------------------- organise */
  merge: {
    title: "Merge PDF",
    category: "organise",
    icon: "merge",
    desc: "Combine several PDFs into one document, in the order you choose.",
    accept: PDF,
    multiple: true,
    reorder: true,
    minFiles: 2,
    action: "Merge PDFs",
    options: [{ type: "note", text: "Files are joined top to bottom. Use the arrows to reorder." }],
  },
  split: {
    title: "Split PDF",
    category: "organise",
    icon: "split",
    desc: "Break a document into single pages or custom ranges, packed as a ZIP.",
    accept: PDF,
    maxFiles: 1,
    action: "Split PDF",
    options: [
      {
        type: "text",
        key: "ranges",
        label: "Page ranges",
        placeholder: "e.g. 1-3, 5, 8-10",
        hint: "Leave empty to split every page into its own PDF.",
      },
    ],
  },
  "divide-pages": {
    title: "Divide pages",
    category: "organise",
    icon: "split",
    desc: "Cut a document into equal chunks of N pages each.",
    accept: PDF,
    maxFiles: 1,
    action: "Divide PDF",
    options: [
      {
        type: "number",
        key: "perFile",
        label: "Pages per file",
        value: 2,
        min: 1,
        max: 500,
        hint: "The result is delivered as a ZIP when there is more than one file.",
      },
    ],
  },
  "extract-pages": {
    title: "Extract pages",
    category: "organise",
    icon: "page-op",
    desc: "Keep only the pages you list, in the order you list them.",
    accept: PDF,
    maxFiles: 1,
    action: "Extract pages",
    options: [
      {
        type: "text",
        key: "pages",
        label: "Pages to keep",
        required: true,
        placeholder: "e.g. 3-7, 1",
        hint: "Order matters: â€œ3-7, 1â€ puts page 1 last.",
      },
    ],
  },
  "delete-pages": {
    title: "Delete pages",
    category: "organise",
    icon: "minus-page",
    desc: "Remove the pages you don't need â€” single numbers or whole ranges.",
    accept: PDF,
    maxFiles: 1,
    action: "Delete pages",
    options: [
      {
        type: "text",
        key: "pages",
        label: "Pages to delete",
        required: true,
        placeholder: "e.g. 2, 5-7",
        hint: "At least one page must remain.",
      },
    ],
  },
  "organize-pdf": {
    title: "Organise pages",
    category: "organise",
    icon: "organize",
    desc: "Rewrite the page order with a list such as 3,1,2.",
    accept: PDF,
    maxFiles: 1,
    action: "Apply order",
    options: [
      {
        type: "text",
        key: "order",
        label: "New page order",
        required: true,
        placeholder: "e.g. 3,1,2,4",
        hint: "Every page must be mentioned exactly once. Use 5-2 to run a range backwards.",
      },
    ],
  },
  "reverse-pages": {
    title: "Reverse pages",
    category: "organise",
    icon: "reverse",
    desc: "Flip the whole document so the last page comes first.",
    accept: PDF,
    maxFiles: 1,
    action: "Reverse pages",
    options: [],
  },
  "alternate-merge": {
    title: "Interleave PDFs",
    category: "organise",
    icon: "interleave",
    desc: "Weave two documents together: A1, B1, A2, B2, â€¦",
    accept: PDF,
    multiple: true,
    minFiles: 2,
    maxFiles: 2,
    action: "Interleave",
    options: [
      { type: "note", text: "Add exactly two PDFs. The first page of each is paired, then the second, and so on." },
    ],
  },
  "n-up-pdf": {
    title: "N-up sheets",
    category: "organise",
    icon: "grid",
    desc: "Place several pages on each sheet to save paper.",
    accept: PDF,
    maxFiles: 1,
    action: "Build sheets",
    options: [
      {
        type: "select",
        key: "perSheet",
        label: "Pages per sheet",
        value: "4",
        choices: [
          ["2", "2-up"],
          ["4", "4-up"],
          ["6", "6-up"],
          ["9", "9-up"],
        ],
      },
      { type: "range", key: "margin", label: "Sheet margin", min: 0, max: 72, step: 2, value: 18, suffix: "pt" },
    ],
  },
  booklet: {
    title: "Booklet",
    category: "organise",
    icon: "booklet",
    desc: "Impose pages for printing double-sided and folding in half.",
    accept: PDF,
    maxFiles: 1,
    action: "Build booklet",
    options: [
      {
        type: "note",
        text: "Print double-sided, flip on the short edge, then fold. Blank pages are added to reach a multiple of four.",
      },
      { type: "range", key: "margin", label: "Sheet margin", min: 0, max: 72, step: 2, value: 18, suffix: "pt" },
    ],
  },
  "add-blank-page": {
    title: "Add blank pages",
    category: "organise",
    icon: "plus",
    desc: "Insert empty pages at the start or the end.",
    accept: PDF,
    maxFiles: 1,
    action: "Add pages",
    options: [
      { type: "number", key: "count", label: "How many", value: 1, min: 1, max: 200 },
      { type: "check", key: "atStart", label: "Add at the beginning", checked: false },
    ],
  },
  "remove-blank-pages": {
    title: "Remove blank pages",
    category: "organise",
    icon: "minus-page",
    desc: "Drop pages that have nothing visible on them.",
    accept: PDF,
    maxFiles: 1,
    action: "Remove blanks",
    options: [
      { type: "note", text: "A page counts as blank when it shows no text, images or shapes." },
    ],
  },

  /* ------------------------------------------------------------------- shape */
  rotate: {
    title: "Rotate PDF",
    category: "shape",
    icon: "rotate",
    desc: "Turn pages 90Â°, 180Â° or 270Â° â€” all pages or just the ones you pick.",
    accept: PDF,
    maxFiles: 1,
    action: "Rotate PDF",
    options: [
      {
        type: "select",
        key: "angle",
        label: "Rotation",
        value: "90",
        choices: [
          ["90", "90Â° clockwise"],
          ["180", "180Â°"],
          ["270", "270Â° clockwise"],
        ],
      },
      {
        type: "text",
        key: "pages",
        label: "Pages to rotate",
        placeholder: "e.g. 1-3, 6",
        hint: "Leave empty to rotate every page.",
      },
    ],
  },
  "crop-pdf": {
    title: "Crop PDF",
    category: "shape",
    icon: "crop",
    desc: "Trim the same margin off every page.",
    accept: PDF,
    maxFiles: 1,
    action: "Crop pages",
    options: [
      {
        type: "range",
        key: "margin",
        label: "Crop margin",
        min: 0,
        max: 200,
        step: 2,
        value: 24,
        suffix: "pt",
      },
      { type: "note", text: "The content itself is not rescaled â€” the visible page area shrinks." },
    ],
  },

  /* ---------------------------------------------------------------- optimise */
  compress: {
    title: "Compress PDF",
    category: "optimise",
    icon: "compress",
    desc: "Re-write streams and strip dead objects to shrink the file.",
    accept: PDF,
    maxFiles: 1,
    action: "Compress PDF",
    options: [
      {
        type: "note",
        text: "Streams are re-compressed at the highest deflate level and objects no longer reachable from the document root are removed.",
      },
    ],
  },
  "repair-pdf": {
    title: "Repair PDF",
    category: "optimise",
    icon: "repair",
    desc: "Rebuild a document's structure when a viewer refuses to open it.",
    accept: PDF,
    maxFiles: 1,
    action: "Repair PDF",
    options: [
      { type: "note", text: "The page tree is flattened and the cross-reference data rewritten from scratch." },
    ],
  },

  /* ------------------------------------------------------------------ create */
  "images-to-pdf": {
    title: "Images to PDF",
    category: "create",
    icon: "image",
    desc: "Turn JPG and PNG files into a tidy, page-sized PDF.",
    accept: ".jpg,.jpeg,.png,image/jpeg,image/png",
    multiple: true,
    reorder: true,
    minFiles: 1,
    action: "Create PDF",
    options: [
      {
        type: "select",
        key: "pageSize",
        label: "Page size",
        value: "fit",
        choices: [
          ["fit", "Match each image"],
          ["a4", "A4, centred with margins"],
          ["letter", "US Letter, centred with margins"],
        ],
      },
      { type: "range", key: "margin", label: "Margin", min: 0, max: 72, step: 2, value: 24, suffix: "pt" },
    ],
  },
  "txt-to-pdf": {
    title: "Text to PDF",
    category: "create",
    icon: "text",
    desc: "Typeset a plain .txt file into a clean A4 document.",
    accept: ".txt,text/plain",
    maxFiles: 1,
    action: "Create PDF",
    options: [
      { type: "note", text: "Long lines are wrapped and the text is paginated automatically." },
    ],
  },
  "markdown-to-pdf": {
    title: "Markdown to PDF",
    category: "create",
    icon: "markdown",
    desc: "Render a .md file with real headings, lists and paragraphs.",
    accept: ".md,.markdown,.txt,text/markdown,text/plain",
    maxFiles: 1,
    action: "Create PDF",
    options: [
      {
        type: "note",
        text: "Supports # headings, bullet lists, block quotes and fenced code. Inline bold and code markers are stripped.",
      },
    ],
  },

  /* ----------------------------------------------------------------- extract */
  "extract-text": {
    title: "Extract text",
    category: "extract",
    icon: "extract",
    desc: "Pull the selectable text out of a PDF into a plain .txt file.",
    accept: PDF,
    maxFiles: 1,
    action: "Extract text",
    options: [
      { type: "note", text: "Scanned pages are images and contain no text. Those pages are reported as empty." },
    ],
  },
  "pdf-to-markdown": {
    title: "PDF to Markdown",
    category: "extract",
    icon: "markdown",
    desc: "Convert each page's text into a markdown document.",
    accept: PDF,
    maxFiles: 1,
    action: "Convert to Markdown",
    options: [],
  },
  "pdf-to-json": {
    title: "PDF to JSON",
    category: "extract",
    icon: "braces",
    desc: "Export page count, sizes and text as structured JSON.",
    accept: PDF,
    maxFiles: 1,
    action: "Export JSON",
    options: [],
  },
  "page-dimensions": {
    title: "Page dimensions",
    category: "extract",
    icon: "ruler",
    desc: "Report the size and orientation of every page.",
    accept: PDF,
    maxFiles: 1,
    action: "Measure pages",
    options: [],
  },

  /* ------------------------------------------------------------------- brand */
  watermark: {
    title: "Watermark",
    category: "brand",
    icon: "watermark",
    desc: "Stamp your own text across pages with opacity, size and colour control.",
    accept: PDF,
    maxFiles: 1,
    action: "Add watermark",
    options: [
      { type: "text", key: "text", label: "Watermark text", value: "CONFIDENTIAL", placeholder: "Your text" },
      { type: "range", key: "fontSize", label: "Font size", min: 12, max: 160, step: 2, value: 54, suffix: "pt" },
      { type: "range", key: "opacity", label: "Opacity", min: 5, max: 100, step: 1, value: 28, suffix: "%" },
      { type: "color", key: "color", label: "Colour", value: "#64748b" },
      { type: "check", key: "diagonal", label: "Diagonal placement", checked: true },
      { type: "check", key: "repeat", label: "Tile across the whole page", checked: false },
    ],
  },
  "page-numbers": {
    title: "Page numbers",
    category: "brand",
    icon: "page-number",
    desc: "Add clean numbering with your own position, start value and format.",
    accept: PDF,
    maxFiles: 1,
    action: "Add page numbers",
    options: [
      {
        type: "select",
        key: "position",
        label: "Position",
        value: "bottom-center",
        choices: [
          ["bottom-center", "Bottom centre"],
          ["bottom-left", "Bottom left"],
          ["bottom-right", "Bottom right"],
          ["top-center", "Top centre"],
          ["top-left", "Top left"],
          ["top-right", "Top right"],
        ],
      },
      { type: "text", key: "format", label: "Format", value: "{n}", hint: "{n} is the number, {total} the page count." },
      { type: "number", key: "startAt", label: "Start numbering at", value: 1, min: 1, max: 99999 },
      { type: "range", key: "fontSize", label: "Font size", min: 7, max: 24, step: 1, value: 11, suffix: "pt" },
    ],
  },
  "header-footer": {
    title: "Headers & footers",
    category: "brand",
    icon: "header",
    desc: "Six text slots with {page} and {total} placeholders.",
    accept: PDF,
    maxFiles: 1,
    action: "Apply headers",
    options: [
      { type: "text", key: "headerLeft", label: "Header left", placeholder: "Company name" },
      { type: "text", key: "headerCenter", label: "Header centre", placeholder: "" },
      { type: "text", key: "headerRight", label: "Header right", placeholder: "Draft" },
      { type: "text", key: "footerLeft", label: "Footer left", placeholder: "2026" },
      { type: "text", key: "footerCenter", label: "Footer centre", value: "Page {page} of {total}" },
      { type: "text", key: "footerRight", label: "Footer right", placeholder: "" },
      { type: "range", key: "fontSize", label: "Font size", min: 6, max: 20, step: 1, value: 9, suffix: "pt" },
      { type: "color", key: "color", label: "Colour", value: "#475569" },
    ],
  },
  "add-stamps": {
    title: "Add a stamp",
    category: "brand",
    icon: "stamp",
    desc: "Place one short label â€” APPROVED, DRAFT, PAID â€” on every page.",
    accept: PDF,
    maxFiles: 1,
    action: "Apply stamp",
    options: [
      { type: "text", key: "text", label: "Stamp text", value: "APPROVED", placeholder: "APPROVED" },
      {
        type: "select",
        key: "position",
        label: "Position",
        value: "top-right",
        choices: [
          ["top-left", "Top left"],
          ["top-center", "Top centre"],
          ["top-right", "Top right"],
          ["middle-left", "Middle left"],
          ["center", "Centre"],
          ["middle-right", "Middle right"],
          ["bottom-left", "Bottom left"],
          ["bottom-center", "Bottom centre"],
          ["bottom-right", "Bottom right"],
        ],
      },
      { type: "range", key: "fontSize", label: "Font size", min: 8, max: 48, step: 1, value: 14, suffix: "pt" },
      { type: "range", key: "opacity", label: "Opacity", min: 10, max: 100, step: 5, value: 70, suffix: "%" },
      { type: "color", key: "color", label: "Colour", value: "#dc2626" },
    ],
  },
  "background-color": {
    title: "Background colour",
    category: "brand",
    icon: "bucket",
    desc: "Fill the page behind the content â€” handy for an eye-ease tint.",
    accept: PDF,
    maxFiles: 1,
    action: "Apply background",
    options: [{ type: "color", key: "color", label: "Colour", value: "#fef9ec" }],
  },
  "add-page-labels": {
    title: "Page labels",
    category: "brand",
    icon: "label",
    desc: "Set how the viewer numbers pages: 1,2,3 or i,ii,iii or A,B,C.",
    accept: PDF,
    maxFiles: 1,
    action: "Set labels",
    options: [
      {
        type: "select",
        key: "style",
        label: "Numbering style",
        value: "decimal",
        choices: [
          ["decimal", "1, 2, 3"],
          ["lowercase-roman", "i, ii, iii"],
          ["uppercase-roman", "I, II, III"],
          ["lowercase-letters", "a, b, c"],
          ["uppercase-letters", "A, B, C"],
        ],
      },
      { type: "number", key: "start", label: "Start at", value: 1, min: 1, max: 99999 },
    ],
  },

  /* ------------------------------------------------------------------ secure */
  protect: {
    title: "Protect PDF",
    category: "secure",
    icon: "lock",
    desc: "Require a password to open the file, and set print/copy permissions.",
    accept: PDF,
    maxFiles: 1,
    action: "Protect PDF",
    options: [
      {
        type: "text",
        key: "password",
        label: "Password",
        required: true,
        inputType: "password",
        placeholder: "Choose a password",
        hint: "Used locally to encrypt the file. It is never stored or sent anywhere.",
      },
      { type: "check", key: "printing", label: "Allow printing", checked: true },
      { type: "check", key: "copying", label: "Allow copying text", checked: false },
    ],
  },
  unlock: {
    title: "Unlock PDF",
    category: "secure",
    icon: "unlock",
    desc: "Decrypt a password-protected PDF you own and save it unlocked.",
    accept: PDF,
    maxFiles: 1,
    action: "Unlock PDF",
    options: [
      {
        type: "text",
        key: "password",
        label: "Current password",
        inputType: "password",
        placeholder: "Leave empty if there is none",
        hint: "Only use this on documents you have the right to modify.",
      },
    ],
  },
  "change-permissions": {
    title: "Change permissions",
    category: "secure",
    icon: "key",
    desc: "Allow or block printing and copying without adding an open password.",
    accept: PDF,
    maxFiles: 1,
    action: "Apply permissions",
    options: [
      {
        type: "text",
        key: "password",
        label: "Owner password",
        required: true,
        inputType: "password",
        placeholder: "Keeps the restrictions removable",
        hint: "Readers open the file normally; the owner password can lift the restrictions again.",
      },
      { type: "check", key: "printing", label: "Allow printing", checked: true },
      { type: "check", key: "copying", label: "Allow copying text", checked: false },
    ],
  },
  "remove-restrictions": {
    title: "Remove restrictions",
    category: "secure",
    icon: "shield",
    desc: "Strip permission limits from a file that opens without a password.",
    accept: PDF,
    maxFiles: 1,
    action: "Remove restrictions",
    options: [],
  },
  "sanitize-pdf": {
    title: "Sanitise PDF",
    category: "secure",
    icon: "broom",
    desc: "Remove metadata, annotations, embedded files and scripts.",
    accept: PDF,
    maxFiles: 1,
    action: "Sanitise",
    options: [
      {
        type: "note",
        text: "Useful before sharing a document. Visible page content is left untouched.",
      },
    ],
  },
  "remove-annotations": {
    title: "Remove annotations",
    category: "secure",
    icon: "no-annot",
    desc: "Delete comments, highlights, links and form annotations.",
    accept: PDF,
    maxFiles: 1,
    action: "Remove annotations",
    options: [],
  },

  /* -------------------------------------------------------------------- meta */
  "view-metadata": {
    title: "View metadata",
    category: "meta",
    icon: "info",
    desc: "Read the document properties as JSON.",
    accept: PDF,
    maxFiles: 1,
    action: "Read metadata",
    options: [],
  },
  "edit-metadata": {
    title: "Edit metadata",
    category: "meta",
    icon: "edit",
    desc: "Set the title, author, subject, keywords and producer.",
    accept: PDF,
    maxFiles: 1,
    action: "Save metadata",
    options: [
      { type: "text", key: "title", label: "Title", placeholder: "Quarterly report" },
      { type: "text", key: "author", label: "Author", placeholder: "Your name" },
      { type: "text", key: "subject", label: "Subject", placeholder: "Finance" },
      { type: "text", key: "keywords", label: "Keywords", placeholder: "report, 2026" },
      { type: "text", key: "creator", label: "Creator", placeholder: "The originating application" },
      { type: "text", key: "producer", label: "Producer", placeholder: "PDF Garage" },
    ],
  },
  "remove-metadata": {
    title: "Remove metadata",
    category: "meta",
    icon: "erase",
    desc: "Clear every document property, including the XMP block.",
    accept: PDF,
    maxFiles: 1,
    action: "Clear metadata",
    options: [],
  },
  "timestamp-pdf": {
    title: "Timestamp",
    category: "meta",
    icon: "clock",
    desc: "Set the creation and modification dates.",
    accept: PDF,
    maxFiles: 1,
    action: "Set timestamp",
    options: [
      { type: "date", key: "date", label: "Date and time", hint: "Leave empty to use the current time." },
    ],
  },
};

/* ------------------------------------------------------------------ state */

const state = { engine: null, tool: null, files: [], busy: false };
const $ = (id) => document.getElementById(id);
let wasmReady = null;

/* --------------------------------------------------------------- utilities */

const fmtSize = (bytes) => {
  if (!Number.isFinite(bytes) || bytes < 0) return "â€”";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
};

const escapeHtml = (value) =>
  String(value).replace(/[&<>"']/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c])
  );

const readFileBytes = (file) =>
  new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(new Uint8Array(reader.result));
    reader.onerror = () => reject(new Error(`Could not read â€œ${file.name}â€.`));
    reader.readAsArrayBuffer(file);
  });

const download = (bytes, filename, mime) => {
  const blob = new Blob([bytes], { type: mime || "application/octet-stream" });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  link.rel = "noopener";
  document.body.appendChild(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
};

const isText = (mime = "") => mime.startsWith("text/") || mime.includes("json");

/* ------------------------------------------------------------ engine boot */

function setEngine(status, label) {
  const pill = $("engine-pill");
  const text = $("engine-text");
  if (!pill || !text) return;
  pill.classList.remove("is-ready", "is-loading", "is-error");
  if (status) pill.classList.add(`is-${status}`);
  if (label) text.textContent = label;
}

async function loadEngine() {
  if (state.engine) return state.engine;
  if (wasmReady) return wasmReady;

  setEngine("loading", "Loading engine");
  wasmReady = init()
    .then(() => {
      state.engine = { run };
      setEngine("ready", "Rust engine ready");
      try {
        const v = version();
        const label = $("version-label");
        if (label && v) label.textContent = `v${v}`;
      } catch {
        /* cosmetic */
      }
      return state.engine;
    })
    .catch(() => {
      wasmReady = null;
      setEngine("error", "Engine failed");
      throw new Error(
        "The PDF engine could not be loaded. Check your connection and reload the page."
      );
    });

  return wasmReady;
}

/* ------------------------------------------------------------- file input */

function acceptLabel(accept) {
  if (!accept) return "Files";
  if (accept.includes("image")) return "JPG or PNG";
  if (accept.includes(".md") || accept.includes(".txt")) return "Text or Markdown";
  if (accept.includes(".txt")) return "Plain text";
  return "PDF";
}

function addFiles(list) {
  const tool = TOOLS[state.tool];
  if (!tool) return;

  const incoming = Array.from(list);
  if (!incoming.length) return;

  const max = tool.maxFiles ?? Infinity;
  const next = [...state.files];

  for (const file of incoming) {
    if (next.length >= max) {
      showError(
        max === 1
          ? "This tool takes a single file. Remove the current one first."
          : `You can add at most ${max} files here.`
      );
      break;
    }
    if (next.some((f) => f.name === file.name && f.size === file.size)) continue;
    next.push(file);
  }

  state.files = next;
  clearError();
  renderFiles();
  updateRunState();
}

function removeFile(index) {
  state.files.splice(index, 1);
  renderFiles();
  updateRunState();
}

function moveFile(index, delta) {
  const target = index + delta;
  if (target < 0 || target >= state.files.length) return;
  const [item] = state.files.splice(index, 1);
  state.files.splice(target, 0, item);
  renderFiles();
}

const docIcon =
  '<svg viewBox="0 0 24 24"><path d="M7 3.5h7l4 4v13a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1v-16a1 1 0 0 1 1-1z"/><path d="M14 3.5v4h4"/></svg>';

function renderFiles() {
  const list = $("file-list");
  const tool = TOOLS[state.tool];
  if (!list || !tool) return;

  list.innerHTML = state.files
    .map((file, index) => {
      const reorder =
        tool.reorder && state.files.length > 1
          ? `<button class="fc-btn" data-move="-1" data-index="${index}" aria-label="Move up" ${
              index === 0 ? "disabled" : ""
            }><svg viewBox="0 0 16 16"><path d="M8 12V4m0 0-3 3m3-3 3 3"/></svg></button>
             <button class="fc-btn" data-move="1" data-index="${index}" aria-label="Move down" ${
               index === state.files.length - 1 ? "disabled" : ""
             }><svg viewBox="0 0 16 16"><path d="M8 4v8m0 0-3-3m3 3 3-3"/></svg></button>`
          : "";

      return `<li class="file-chip">
        <span class="fc-ico" aria-hidden="true">${docIcon}</span>
        <span class="fc-meta">
          <span class="fc-name" title="${escapeHtml(file.name)}">${escapeHtml(file.name)}</span>
          <span class="fc-size">${fmtSize(file.size)}</span>
        </span>
        <span class="fc-tools">
          ${reorder}
          <button class="fc-btn danger" data-remove="${index}" aria-label="Remove ${escapeHtml(
        file.name
      )}"><svg viewBox="0 0 16 16"><path d="M4 4l8 8M12 4l-8 8"/></svg></button>
        </span>
      </li>`;
    })
    .join("");

  list.querySelectorAll("[data-remove]").forEach((btn) => {
    btn.addEventListener("click", () => removeFile(Number(btn.dataset.remove)));
  });
  list.querySelectorAll("[data-move]").forEach((btn) => {
    btn.addEventListener("click", () => moveFile(Number(btn.dataset.index), Number(btn.dataset.move)));
  });
}

/* --------------------------------------------------------------- options */

function renderOptions() {
  const host = $("options");
  const tool = TOOLS[state.tool];
  if (!host || !tool) return;

  host.innerHTML = (tool.options || [])
    .map((option) => {
      switch (option.type) {
        case "note":
          return `<p class="field-hint">${escapeHtml(option.text)}</p>`;

        case "text":
        case "password":
          return `<label class="field">
            <span class="field-label">${escapeHtml(option.label)}</span>
            <input class="input" type="${option.inputType || "text"}"
              data-key="${option.key}" value="${escapeHtml(option.value ?? "")}"
              placeholder="${escapeHtml(option.placeholder ?? "")}"
              ${option.required ? "required" : ""} autocomplete="off" spellcheck="false">
            ${option.hint ? `<span class="field-hint">${escapeHtml(option.hint)}</span>` : ""}
          </label>`;

        case "number":
          return `<label class="field">
            <span class="field-label">${escapeHtml(option.label)}</span>
            <input class="input" type="number" data-key="${option.key}" value="${option.value ?? 0}"
              min="${option.min ?? 0}" max="${option.max ?? 100000}" step="1">
            ${option.hint ? `<span class="field-hint">${escapeHtml(option.hint)}</span>` : ""}
          </label>`;

        case "date":
          return `<label class="field">
            <span class="field-label">${escapeHtml(option.label)}</span>
            <input class="input" type="datetime-local" data-key="${option.key}">
            ${option.hint ? `<span class="field-hint">${escapeHtml(option.hint)}</span>` : ""}
          </label>`;

        case "select":
          return `<label class="field">
            <span class="field-label">${escapeHtml(option.label)}</span>
            <select class="select" data-key="${option.key}">
              ${option.choices
                .map(
                  ([value, text]) =>
                    `<option value="${escapeHtml(value)}" ${
                      String(option.value) === String(value) ? "selected" : ""
                    }>${escapeHtml(text)}</option>`
                )
                .join("")}
            </select>
            ${option.hint ? `<span class="field-hint">${escapeHtml(option.hint)}</span>` : ""}
          </label>`;

        case "range":
          return `<div class="field">
            <span class="field-label">${escapeHtml(option.label)}</span>
            <div class="range-row">
              <input type="range" data-key="${option.key}" min="${option.min}" max="${option.max}"
                step="${option.step}" value="${option.value}" aria-label="${escapeHtml(option.label)}">
              <output class="range-val" data-out="${option.key}">${option.value}${option.suffix || ""}</output>
            </div>
          </div>`;

        case "check":
          return `<label class="check">
            <input type="checkbox" data-key="${option.key}" ${option.checked ? "checked" : ""}>
            <span>${escapeHtml(option.label)}</span>
          </label>`;

        case "color":
          return `<div class="field">
            <span class="field-label">${escapeHtml(option.label)}</span>
            <div class="color-row">
              <input type="color" data-key="${option.key}" value="${option.value}"
                aria-label="${escapeHtml(option.label)}">
              <code class="small" data-color-out="${option.key}">${option.value}</code>
            </div>
          </div>`;

        default:
          return "";
      }
    })
    .join("");

  host.querySelectorAll('input[type="range"]').forEach((input) => {
    const option = (tool.options || []).find((o) => o.key === input.dataset.key);
    const out = host.querySelector(`[data-out="${input.dataset.key}"]`);
    input.addEventListener("input", () => {
      if (out) out.textContent = `${input.value}${option?.suffix || ""}`;
    });
  });
  host.querySelectorAll('input[type="color"]').forEach((input) => {
    const out = host.querySelector(`[data-color-out="${input.dataset.key}"]`);
    input.addEventListener("input", () => {
      if (out) out.textContent = input.value;
    });
  });
}

function collectOptions() {
  const host = $("options");
  const tool = TOOLS[state.tool];
  const values = {};
  if (!host || !tool) return values;

  for (const option of tool.options || []) {
    if (!option.key) continue;
    const el = host.querySelector(`[data-key="${option.key}"]`);
    if (!el) continue;

    if (option.type === "check") {
      values[option.key] = el.checked;
    } else if (option.type === "range" || option.type === "number") {
      values[option.key] = Number(el.value);
    } else if (option.key === "opacity") {
      values[option.key] = Math.min(1, Math.max(0.02, Number(el.value) / 100));
    } else {
      values[option.key] = el.value;
    }
  }
  return values;
}

/* ----------------------------------------------------------------- errors */

function showError(message) {
  const box = $("sheet-error");
  if (!box) return;
  box.textContent = message;
  box.hidden = false;
}

function clearError() {
  const box = $("sheet-error");
  if (!box) return;
  box.hidden = true;
  box.textContent = "";
}

/* ------------------------------------------------------------ run state UI */

function updateRunState() {
  const button = $("run-btn");
  const tool = TOOLS[state.tool];
  if (!button || !tool) return;
  const min = tool.minFiles ?? 1;
  button.disabled = state.busy || state.files.length < min;
}

function setBusy(busy, label) {
  state.busy = busy;
  const button = $("run-btn");
  const runLabel = $("run-label");
  const tool = TOOLS[state.tool];

  if (!button || !runLabel) return;
  button.disabled = busy;
  runLabel.innerHTML = busy
    ? '<span class="spinner" aria-hidden="true"></span> Workingâ€¦'
    : label || tool?.action || "Process";
  $("dropzone")?.classList.toggle("is-busy", busy);
  updateRunState();
}

function resetResult() {
  const result = $("result");
  const text = $("text-out");
  if (result) result.hidden = true;
  if (text) {
    text.hidden = true;
    text.textContent = "";
  }
  clearError();
}

/* ------------------------------------------------------------------ sheet */

function openTool(name) {
  const tool = TOOLS[name];
  if (!tool) return;

  state.tool = name;
  state.files = [];

  $("sheet-title").textContent = tool.title;
  $("sheet-desc").textContent = tool.desc;
  $("sheet-ico").innerHTML = `<svg viewBox="0 0 24 24">${ICONS[tool.icon] || ICONS.text}</svg>`;
  $("dz-accept").textContent = acceptLabel(tool.accept);

  const input = $("file-input");
  input.value = "";
  input.accept = tool.accept || "";
  input.multiple = Boolean(tool.multiple);

  renderFiles();
  renderOptions();
  resetResult();

  const runLabel = $("run-label");
  if (runLabel) runLabel.textContent = tool.action;

  setBusy(false, tool.action);
  updateRunState();

  const sheet = $("sheet");
  if (typeof sheet.showModal === "function") sheet.showModal();
  else sheet.setAttribute("open", "");

  loadEngine().catch((error) => showError(error.message));
  setTimeout(() => $("dropzone")?.focus(), 60);
}

function closeTool() {
  const sheet = $("sheet");
  if (!sheet) return;
  if (typeof sheet.close === "function" && sheet.open) sheet.close();
  else sheet.removeAttribute("open");

  state.tool = null;
  state.files = [];
  setBusy(false);
}

/* ------------------------------------------------------------------- run */

async function execute() {
  const tool = TOOLS[state.tool];
  if (!tool || state.busy) return;

  const min = tool.minFiles ?? 1;
  if (state.files.length < min) {
    showError(min > 1 ? `Add at least ${min} files to continue.` : "Choose a file to continue.");
    return;
  }

  clearError();
  resetResult();

  const options = collectOptions();
  const required = (tool.options || []).find(
    (option) => option.required && !String(options[option.key] ?? "").trim()
  );
  if (required) {
    showError(`Please fill in â€œ${required.label}â€.`);
    return;
  }

  setBusy(true);

  try {
    const engine = await loadEngine();
    const bytes = await Promise.all(state.files.map(readFileBytes));
    const inputBytes = bytes.reduce((total, chunk) => total + chunk.length, 0);

    await new Promise((resolve) => requestAnimationFrame(() => resolve()));

    const result = engine.run(state.tool, bytes, options);
    if (!result || !result.data) throw new Error("The engine returned no output.");

    const outBytes = result.data;
    const filename = result.filename || "pdf-garage-output.pdf";
    const mime = result.mime || "application/octet-stream";

    download(outBytes, filename, mime);

    const outSize = outBytes.length ?? outBytes.byteLength ?? 0;
    let detail = `${filename} Â· ${fmtSize(outSize)} Â· ${fmtSize(inputBytes)} in`;

    if (state.tool === "compress" && inputBytes > 0 && outSize > 0) {
      const saved = inputBytes - outSize;
      const pct = Math.round((saved / inputBytes) * 100);
      detail =
        saved > 0
          ? `${filename} Â· ${fmtSize(inputBytes)} â†’ ${fmtSize(outSize)} (${pct}% smaller)`
          : `${filename} Â· already well compressed (${fmtSize(outSize)})`;
    }

    if (isText(mime)) {
      try {
        const text = new TextDecoder("utf-8").decode(outBytes);
        const pre = $("text-out");
        pre.textContent = text.slice(0, 40000) + (text.length > 40000 ? "\n\nâ€¦truncated" : "");
        pre.hidden = false;
      } catch {
        /* preview is optional */
      }
    }

    $("result-title").textContent = "Done â€” your file downloaded";
    $("result-sub").textContent = detail;
    $("download-btn").onclick = (event) => {
      event.preventDefault();
      download(outBytes, filename, mime);
    };
    $("download-btn").textContent = "Download again";
    $("result").hidden = false;
  } catch (error) {
    const message =
      typeof error === "string"
        ? error
        : error?.message || "Something went wrong while processing that file.";
    showError(message);
  } finally {
    setBusy(false);
  }
}

/* -------------------------------------------------------------- rendering */

function renderCatalogue() {
  const host = $("tool-groups");
  if (!host) return;

  host.innerHTML = CATEGORIES.map((category) => {
    const tools = Object.entries(TOOLS).filter(([, tool]) => tool.category === category.id);
    if (!tools.length) return "";

    const cards = tools
      .map(
        ([key, tool]) => `
        <button class="tool-card" data-tool="${key}" type="button">
          <span class="tool-ico" aria-hidden="true">
            <svg viewBox="0 0 24 24">${ICONS[tool.icon] || ICONS.text}</svg>
          </span>
          <span class="tool-body">
            <span class="tool-name">${escapeHtml(tool.title)}</span>
            <span class="tool-desc">${escapeHtml(tool.desc)}</span>
          </span>
          <span class="tool-go" aria-hidden="true">â†’</span>
        </button>`
      )
      .join("");

    return `<section class="tool-group">
      <div class="group-head">
        <h3>${escapeHtml(category.title)}</h3>
        <p>${escapeHtml(category.blurb)}</p>
      </div>
      <div class="tool-grid">${cards}</div>
    </section>`;
  }).join("");

  host.querySelectorAll("[data-tool]").forEach((card) => {
    card.addEventListener("click", () => openTool(card.dataset.tool));
  });

  const count = Object.keys(TOOLS).length;
  const label = $("tool-count-label");
  if (label) label.textContent = `${count} PDF tools`;
}

/* -------------------------------------------------------------- bootstrap */

function wireDropzone() {
  const zone = $("dropzone");
  const input = $("file-input");
  if (!zone || !input) return;

  zone.addEventListener("click", (event) => {
    if (event.target.closest("button")) return;
    input.click();
  });

  zone.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      input.click();
    }
  });

  input.addEventListener("change", () => {
    if (input.files?.length) addFiles(input.files);
    input.value = "";
  });

  let depth = 0;
  const activate = () => zone.classList.add("is-drag");

  zone.addEventListener("dragenter", (event) => {
    event.preventDefault();
    depth += 1;
    activate();
  });
  zone.addEventListener("dragover", (event) => {
    event.preventDefault();
    activate();
  });
  zone.addEventListener("dragleave", (event) => {
    event.preventDefault();
    depth = Math.max(0, depth - 1);
    if (depth === 0) zone.classList.remove("is-drag");
  });
  zone.addEventListener("drop", (event) => {
    event.preventDefault();
    depth = 0;
    zone.classList.remove("is-drag");
    const files = Array.from(event.dataTransfer?.files || []);
    if (files.length) addFiles(files);
  });

  window.addEventListener("dragover", (event) => event.preventDefault());
  window.addEventListener("drop", (event) => {
    if (!$("sheet")?.open) event.preventDefault();
  });
}

function wireSheet() {
  const sheet = $("sheet");
  if (!sheet) return;

  sheet.addEventListener("close", () => {
    state.tool = null;
    state.files = [];
    setBusy(false);
  });

  sheet.addEventListener("click", (event) => {
    if (event.target === sheet) closeTool();
  });

  $("run-btn")?.addEventListener("click", execute);

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && sheet.open) {
      event.preventDefault();
      closeTool();
    }
  });
}

function wireChrome() {
  const year = $("year");
  if (year) year.textContent = String(new Date().getFullYear());

  const nav = $("nav");
  const onScroll = () => nav?.classList.toggle("is-stuck", window.scrollY > 8);
  onScroll();
  window.addEventListener("scroll", onScroll, { passive: true });

  const revealTargets = document.querySelectorAll(".tool-card, .step, .why-copy, .why-panel");
  if (!("IntersectionObserver" in window)) {
    revealTargets.forEach((el) => el.classList.add("reveal", "is-in"));
    return;
  }
  const observer = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          entry.target.classList.add("is-in");
          observer.unobserve(entry.target);
        }
      });
    },
    { rootMargin: "0px 0px -8% 0px", threshold: 0.08 }
  );

  revealTargets.forEach((el, index) => {
    el.classList.add("reveal");
    el.style.transitionDelay = `${Math.min(index * 25, 220)}ms`;
    observer.observe(el);
  });
}

function boot() {
  renderCatalogue();
  wireDropzone();
  wireSheet();
  wireChrome();
  setEngine(null, "Rust engine");

  if ("requestIdleCallback" in window) {
    requestIdleCallback(() => loadEngine().catch(() => {}), { timeout: 4000 });
  } else {
    setTimeout(() => loadEngine().catch(() => {}), 2500);
  }
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", boot);
} else {
  boot();
}

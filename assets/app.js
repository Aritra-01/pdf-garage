/* ==========================================================================
   PDF Garage — application shell
   The PDF engine is Rust compiled to WebAssembly (see src/). This module is
   only the interface: file handling, options, and download wiring.
   ========================================================================== */

import init, { run, version } from "../pkg/pdf_garage.js";

/* ------------------------------------------------------------------ icons */

const ICONS = {
  merge: '<rect x="3" y="4" width="7" height="9" rx="1.6"/><rect x="3" y="15" width="7" height="5" rx="1.6" opacity=".55"/><path d="M13 12h5m0 0-2.2-2.2M18 12l-2.2 2.2"/><rect x="19.5" y="8" width="1.5" height="8" rx=".7"/>',
  split: '<rect x="3" y="4" width="8" height="16" rx="1.6"/><path d="M13 8h4m0 0-2-2m2 2-2 2M13 16h4m0 0-2-2m2 2-2 2"/><rect x="19.5" y="6.5" width="1.5" height="3" rx=".7"/><rect x="19.5" y="14.5" width="1.5" height="3" rx=".7"/>',
  compress: '<path d="M12 3v6m0 0 2.6-2.6M12 9 9.4 6.4"/><path d="M12 21v-6m0 0 2.6 2.6M12 15l-2.6 2.6"/><rect x="4.5" y="10.5" width="15" height="3" rx="1.5" opacity=".5"/>',
  rotate: '<path d="M20 12a8 8 0 1 1-2.6-5.9"/><path d="M20.5 4v4.2h-4.2"/><rect x="9" y="9" width="6" height="6" rx="1.2" opacity=".5"/>',
  watermark: '<path d="M12 3.5s5 5.2 5 9a5 5 0 0 1-10 0c0-3.8 5-9 5-9z"/><path d="M9.6 13.2a2.6 2.6 0 0 0 2.6 2.6" opacity=".55"/>',
  "page-numbers": '<rect x="4.5" y="3.5" width="15" height="17" rx="2"/><path d="M8.5 8h7M8.5 11.5h7" opacity=".5"/><path d="M10 17.5h4"/>',
  "delete-pages": '<path d="M5 7.5h14"/><path d="M9.5 7.5V5.4c0-.8.6-1.4 1.4-1.4h2.2c.8 0 1.4.6 1.4 1.4v2.1"/><path d="M6.8 7.5 7.7 19c.1.8.7 1.4 1.5 1.4h5.6c.8 0 1.4-.6 1.5-1.4l.9-11.5"/><path d="M10.6 11v5.6M13.4 11v5.6" opacity=".5"/>',
  "extract-text": '<path d="M9 4.5h6l4 4V19a1.5 1.5 0 0 1-1.5 1.5H9A1.5 1.5 0 0 1 7.5 19V6A1.5 1.5 0 0 1 9 4.5z" opacity=".55"/><path d="M11 12h6M11 15.5h6M11 8.5h2.5"/>',
  "images-to-pdf": '<rect x="3.5" y="5" width="17" height="14" rx="2"/><circle cx="8.6" cy="9.6" r="1.6" opacity=".6"/><path d="M4.5 16.5 9 12l3.4 3.3 2.6-2.4 4.5 4.1"/>',
  protect: '<rect x="4.5" y="10.5" width="15" height="10" rx="2"/><path d="M8 10.5V8a4 4 0 0 1 8 0v2.5"/><circle cx="12" cy="15.5" r="1.3"/>',
  unlock: '<rect x="4.5" y="10.5" width="15" height="10" rx="2"/><path d="M8 10.5V8a4 4 0 0 1 7.4-2.1"/><circle cx="12" cy="15.5" r="1.3" opacity=".55"/>',
};

/* ------------------------------------------------------------- tool schema */

const TOOLS = {
  merge: {
    title: "Merge PDF",
    desc: "Combine several PDFs into one document, in the order you choose.",
    accept: ".pdf,application/pdf",
    multiple: true,
    reorder: true,
    minFiles: 2,
    action: "Merge PDFs",
    options: [
      { type: "note", text: "Files are joined top to bottom. Use the arrows to reorder." },
    ],
  },

  split: {
    title: "Split PDF",
    desc: "Break a document into single pages or custom ranges, packed as a ZIP.",
    accept: ".pdf,application/pdf",
    minFiles: 1,
    maxFiles: 1,
    action: "Split PDF",
    options: [
      {
        type: "text",
        key: "ranges",
        label: "Page ranges",
        placeholder: "e.g. 1-3, 5, 8-10",
        hint: "Leave empty to split every page into its own PDF. Ranges become separate files.",
      },
    ],
  },

  compress: {
    title: "Compress PDF",
    desc: "Re-write streams and strip dead objects to shrink the file.",
    accept: ".pdf,application/pdf",
    minFiles: 1,
    maxFiles: 1,
    action: "Compress PDF",
    options: [
      {
        type: "note",
        text: "Streams are decompressed and re-compressed at the highest deflate level, and objects no longer reachable from the document root are removed.",
      },
    ],
  },

  rotate: {
    title: "Rotate PDF",
    desc: "Turn pages 90°, 180° or 270° — all pages or just the ones you pick.",
    accept: ".pdf,application/pdf",
    minFiles: 1,
    maxFiles: 1,
    action: "Rotate PDF",
    options: [
      {
        type: "select",
        key: "angle",
        label: "Rotation",
        value: "90",
        choices: [
          ["90", "90° clockwise"],
          ["180", "180°"],
          ["270", "270° clockwise"],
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

  watermark: {
    title: "Watermark",
    desc: "Stamp your own text across pages with opacity, size and colour control.",
    accept: ".pdf,application/pdf",
    minFiles: 1,
    maxFiles: 1,
    action: "Add watermark",
    options: [
      { type: "text", key: "text", label: "Watermark text", value: "CONFIDENTIAL", placeholder: "Your text" },
      {
        type: "range", key: "fontSize", label: "Font size", min: 12, max: 160, step: 2,
        value: 54, suffix: "pt",
      },
      {
        type: "range", key: "opacity", label: "Opacity", min: 5, max: 100, step: 1,
        value: 28, suffix: "%",
      },
      { type: "color", key: "color", label: "Colour", value: "#64748b" },
      { type: "check", key: "diagonal", label: "Diagonal placement", checked: true },
      { type: "check", key: "repeat", label: "Tile across the whole page", checked: false },
    ],
  },

  "page-numbers": {
    title: "Page numbers",
    desc: "Add clean numbering with your own position, start value and format.",
    accept: ".pdf,application/pdf",
    minFiles: 1,
    maxFiles: 1,
    action: "Add page numbers",
    options: [
      {
        type: "select", key: "position", label: "Position", value: "bottom-center",
        choices: [
          ["bottom-center", "Bottom centre"],
          ["bottom-left", "Bottom left"],
          ["bottom-right", "Bottom right"],
          ["top-center", "Top centre"],
          ["top-left", "Top left"],
          ["top-right", "Top right"],
        ],
      },
      {
        type: "text", key: "format", label: "Format", value: "{n}",
        hint: "{n} is the page number, {total} the page count.",
      },
      { type: "text", key: "startAt", label: "Start numbering at", value: "1" },
      {
        type: "range", key: "fontSize", label: "Font size", min: 7, max: 24, step: 1,
        value: 11, suffix: "pt",
      },
    ],
  },

  "delete-pages": {
    title: "Delete pages",
    desc: "Remove the pages you don't need — single numbers or whole ranges.",
    accept: ".pdf,application/pdf",
    minFiles: 1,
    maxFiles: 1,
    action: "Delete pages",
    options: [
      {
        type: "text", key: "pages", label: "Pages to delete", required: true,
        placeholder: "e.g. 2, 5-7",
        hint: "1-based page numbers. At least one page must remain.",
      },
    ],
  },

  "extract-text": {
    title: "Extract text",
    desc: "Pull the selectable text out of a PDF into a plain .txt file.",
    accept: ".pdf,application/pdf",
    minFiles: 1,
    maxFiles: 1,
    action: "Extract text",
    options: [
      { type: "note", text: "Scanned pages are images and contain no text. Those pages are reported as empty." },
    ],
  },

  "images-to-pdf": {
    title: "Images to PDF",
    desc: "Turn JPG and PNG photos into a tidy, page-sized PDF.",
    accept: ".jpg,.jpeg,.png,image/jpeg,image/png",
    multiple: true,
    reorder: true,
    minFiles: 1,
    action: "Create PDF",
    options: [
      {
        type: "select", key: "pageSize", label: "Page size", value: "fit",
        choices: [
          ["fit", "Match each image"],
          ["a4", "A4, centred with margins"],
          ["letter", "US Letter, centred with margins"],
        ],
      },
      {
        type: "range", key: "margin", label: "Margin", min: 0, max: 72, step: 2,
        value: 24, suffix: "pt",
      },
    ],
  },

  protect: {
    title: "Protect PDF",
    desc: "Lock the file with a password and control printing and copying.",
    accept: ".pdf,application/pdf",
    minFiles: 1,
    maxFiles: 1,
    action: "Protect PDF",
    options: [
      {
        type: "text", key: "password", label: "Password", required: true,
        inputType: "password", placeholder: "Choose a password",
        hint: "Used locally to encrypt the file. It is never stored or sent anywhere.",
      },
      { type: "check", key: "printing", label: "Allow printing", checked: true },
      { type: "check", key: "copying", label: "Allow copying text", checked: false },
    ],
  },

  unlock: {
    title: "Unlock PDF",
    desc: "Decrypt a password-protected PDF you own and save it unlocked.",
    accept: ".pdf,application/pdf",
    minFiles: 1,
    maxFiles: 1,
    action: "Unlock PDF",
    options: [
      {
        type: "text", key: "password", label: "Current password",
        inputType: "password", placeholder: "Leave empty if there is none",
        hint: "Only use this on documents you have the right to modify.",
      },
    ],
  },
};

/* ------------------------------------------------------------------ state */

const state = {
  engine: null,
  tool: null,
  files: [],
  busy: false,
};

const $ = (id) => document.getElementById(id);
let wasmReady = null;

/* --------------------------------------------------------------- utilities */

const fmtSize = (bytes) => {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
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
    reader.onerror = () => reject(new Error(`Could not read “${file.name}”.`));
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
        /* version is cosmetic */
      }
      return state.engine;
    })
    .catch((error) => {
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
          ? `<button class="fc-btn" data-move="-1" data-index="${index}" aria-label="Move ${escapeHtml(file.name)} up" ${
              index === 0 ? "disabled" : ""
            }><svg viewBox="0 0 16 16"><path d="M8 12V4m0 0-3 3m3-3 3 3"/></svg></button>
             <button class="fc-btn" data-move="1" data-index="${index}" aria-label="Move ${escapeHtml(file.name)} down" ${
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
    btn.addEventListener("click", () =>
      moveFile(Number(btn.dataset.index), Number(btn.dataset.move))
    );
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
                step="${option.step}" value="${option.value}"
                aria-label="${escapeHtml(option.label)}">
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

  // Live readouts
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
    } else if (option.type === "range") {
      values[option.key] = Number(el.value);
    } else if (option.key === "startAt") {
      values[option.key] = Number(el.value) || 1;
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
  button.classList.toggle("is-busy", busy);
  runLabel.innerHTML = busy
    ? '<span class="spinner" aria-hidden="true"></span> Working…'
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

  if (!ICONS[name]) return;

  $("sheet-title").textContent = tool.title;
  $("sheet-desc").textContent = tool.desc;
  $("sheet-ico").innerHTML = `<svg viewBox="0 0 24 24">${ICONS[name]}</svg>`;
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
  if (!sheet) return;
  if (typeof sheet.showModal === "function") sheet.showModal();
  else sheet.setAttribute("open", "");

  loadEngine().catch((error) => showError(error.message));

  // Focus the dropzone for keyboard users once the dialog settles.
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
    showError(
      min > 1 ? `Add at least ${min} files to continue.` : "Choose a file to continue."
    );
    return;
  }

  clearError();
  resetResult();

  const options = collectOptions();
  const required = (tool.options || []).find(
    (option) => option.required && !String(options[option.key] ?? "").trim()
  );
  if (required) {
    showError(`Please fill in “${required.label}”.`);
    return;
  }

  setBusy(true);

  try {
    const engine = await loadEngine();
    const bytes = await Promise.all(state.files.map(readFileBytes));
    const inputBytes = bytes.reduce((total, chunk) => total + chunk.length, 0);

    // Yield once so the spinner paints before the synchronous engine runs.
    await new Promise((resolve) => requestAnimationFrame(() => resolve()));

    const result = engine.run(state.tool, bytes, options);
    if (!result || !result.data) throw new Error("The engine returned no output.");

    const outBytes = result.data;
    const filename = result.filename || "pdf-garage-output.pdf";

    download(outBytes, filename, result.mime);

    const outSize = outBytes.length ?? outBytes.byteLength ?? 0;
    let detail = `${filename} · ${fmtSize(outSize)} · ${fmtSize(inputBytes)} in`;

    if (state.tool === "compress" && inputBytes > 0 && outSize > 0) {
      const saved = inputBytes - outSize;
      const pct = Math.round((saved / inputBytes) * 100);
      detail =
        saved > 0
          ? `${filename} · ${fmtSize(inputBytes)} → ${fmtSize(outSize)} (${pct}% smaller)`
          : `${filename} · already well compressed (${fmtSize(outSize)})`;
    }

    if (state.tool === "extract-text") {
      try {
        const text = new TextDecoder("utf-8").decode(outBytes);
        const pre = $("text-out");
        pre.textContent = text.slice(0, 20000) + (text.length > 20000 ? "\n\n…truncated" : "");
        pre.hidden = false;
      } catch {
        /* preview is optional */
      }
    }

    $("result-title").textContent = "Done — your file downloaded";
    $("result-sub").textContent = detail;
    $("download-btn").onclick = (event) => {
      event.preventDefault();
      download(outBytes, filename, result.mime);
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

/* -------------------------------------------------------------- bootstrap */

function wireToolCards() {
  document.querySelectorAll("[data-tool]").forEach((card) => {
    card.addEventListener("click", () => openTool(card.dataset.tool));
  });
}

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

  // Prevent the browser from navigating on stray drops.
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

  const count = $("tool-count-label");
  if (count) count.textContent = `${Object.keys(TOOLS).length} PDF tools`;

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
    el.style.transitionDelay = `${Math.min(index * 35, 260)}ms`;
    observer.observe(el);
  });
}

function boot() {
  wireToolCards();
  wireDropzone();
  wireSheet();
  wireChrome();
  setEngine(null, "Rust engine");

  // Warm the engine when the browser is idle so the first tool opens instantly.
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

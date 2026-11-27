/**
 * Static integrity check for the tool registry in assets/app.js.
 * Verifies every tool has a category, an icon that exists, and a title/action.
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, resolve } from "node:path";

const here = dirname(fileURLToPath(import.meta.url));
const source = readFileSync(resolve(here, "../assets/app.js"), "utf8");

const start = source.indexOf("const ICONS = {");
const endMarker = "/* ------------------------------------------------------------------ state */";
const end = source.indexOf(endMarker);
if (start < 0 || end < 0) {
  console.error("Could not locate the catalogue in app.js");
  process.exit(1);
}

const slice = source.slice(start, end);
const factory = new Function(`${slice}\nreturn { ICONS, TOOLS, CATEGORIES };`);
const { ICONS, TOOLS, CATEGORIES } = factory();

const problems = [];
const categoryIds = new Set(CATEGORIES.map((c) => c.id));
const keys = Object.keys(TOOLS);

for (const [key, tool] of Object.entries(TOOLS)) {
  if (!tool.title) problems.push(`${key}: missing title`);
  if (!tool.action) problems.push(`${key}: missing action label`);
  if (!tool.desc) problems.push(`${key}: missing description`);
  if (!categoryIds.has(tool.category)) problems.push(`${key}: unknown category "${tool.category}"`);
  if (!ICONS[tool.icon]) problems.push(`${key}: icon "${tool.icon}" is not defined`);
  for (const option of tool.options || []) {
    if (option.type !== "note" && !option.key) problems.push(`${key}: option without a key`);
  }
}

// Every category must own at least one tool.
for (const category of CATEGORIES) {
  const owned = keys.filter((k) => TOOLS[k].category === category.id);
  if (!owned.length) problems.push(`category "${category.id}" has no tools`);
}

const unusedIcons = Object.keys(ICONS).filter(
  (name) => !Object.values(TOOLS).some((t) => t.icon === name)
);

// Cross-check the Rust dispatch: every UI tool must have an engine arm and
// every engine arm must be reachable from the UI.
const rust = readFileSync(resolve(here, "../src/lib.rs"), "utf8");
const arms = new Set(
  [...rust.matchAll(/^\s+"([a-z0-9-]+)"\s*=>/gm)].map((match) => match[1])
);
const missingInRust = keys.filter((key) => !arms.has(key));
const unusedInRust = [...arms].filter((name) => !keys.includes(name));

console.log(`Tools:      ${keys.length}`);
console.log(`Categories: ${CATEGORIES.length}`);
console.log(`Icons:      ${Object.keys(ICONS).length} defined, ${unusedIcons.length} unused`);
console.log(`Rust arms:  ${arms.size}`);
if (unusedIcons.length) console.log(`  unused icons: ${unusedIcons.join(", ")}`);
if (missingInRust.length) problems.push(`no engine arm for: ${missingInRust.join(", ")}`);
if (unusedInRust.length) problems.push(`engine arm unreachable from UI: ${unusedInRust.join(", ")}`);

if (problems.length) {
  console.log(`\n\u001b[31m${problems.length} problem(s)\u001b[0m`);
  for (const problem of problems) console.log(`  - ${problem}`);
  process.exit(1);
}

console.log(`\n\u001b[32mCatalogue OK — ${keys.length} tools, all wired in Rust and JS.\u001b[0m`);

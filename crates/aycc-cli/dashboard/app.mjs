import { crawl, CrawlError } from "/aycc.mjs";

const $ = (id) => document.getElementById(id);
const sources = document.querySelectorAll("[data-source]");
const tabs = document.querySelectorAll("[data-view]");
const filter = $("filter").querySelector("input");
const pageSize = 8;
const compact = matchMedia("(max-width: 600px)");
const sampleUrl = "https://store.example/menu/";
const sample = JSON.stringify([
  { name: "Kopi Susu", category: "Coffee", price: 18000, stock: 12, available: true },
  { name: "Teh Melati", category: "Tea", price: 12000, stock: 7, available: true },
  { name: "Pandan Latte", category: "Coffee", price: 24000, stock: 0, available: false },
  { name: "Matcha Milk", category: "Tea", price: 22000, stock: 18, available: true },
  { name: "Kopi Tubruk", category: "Coffee", price: 15000, stock: 6, available: true },
  { name: "Kue Lapis", category: "Pastry", price: 10000, stock: 0, available: false },
  { name: "Es Cokelat", category: "Chocolate", price: 21000, stock: 9, available: true },
  { name: "Roti Bakar", category: "Pastry", price: 16000, stock: 5, available: true },
]);
const methods = {
  auto: ["Find repeated records and identify their fields."],
  fields: ["Separate required names with commas.", "Fields", "name, price, stock"],
  prompt: ["Use common product or article fields in English or Indonesian.", "Instructions", "Ambil nama produk dan harga"],
  css: ["One name=selector per line. Each field must match once per row.", "CSS fields", "name=.name\nprice=.price", ".product"],
  xpath: ["One name=expression per line. Use paths relative to each row.", "XPath fields", "name=.//h2\nprice=.//span", "//article"],
  overview: ["Read the full page, text, tables and metadata without inferring rows."],
};

let source = "sample";
let view = "table";
let engine;
let current;
let rows = [];
let fields = [];
let offset = 0;
const history = [];

// Source data is always text. Never insert markup or load a URL from a record.
function node(tag, text, className) {
  const el = document.createElement(tag);
  if (text !== undefined) el.textContent = text;
  if (className) el.className = className;
  return el;
}

function size(bytes) {
  if (bytes < 1024) return [String(bytes), "B"];
  if (bytes < 1048576) return [(bytes / 1024).toFixed(1), "KiB"];
  return [(bytes / 1048576).toFixed(1), "MiB"];
}

function configure() {
  const [hint, label, placeholder, row] = methods[$("method").value];
  $("hint").textContent = hint;
  $("query-control").hidden = !label;
  $("row-control").hidden = !row;
  $("query-label").textContent = label || "";
  $("query").placeholder = placeholder || "";
  $("query").required = Boolean(label);
  $("row").placeholder = row || "";
  $("query").value = "";
  $("row").value = "";
}

function selectSource(next) {
  source = next;
  for (const button of sources) button.setAttribute("aria-pressed", button.dataset.source === next);
  $("sample").hidden = next !== "sample";
  $("upload").hidden = next !== "file";
  $("address").hidden = next === "sample";
  $("file-input").disabled = next !== "file";
  $("file-input").required = next === "file";
  $("url").disabled = next === "sample";
  $("url").required = next === "live";
  $("url-label").textContent = next === "file" ? "Base URL (optional)" : "Target URL";
  $("url-hint").textContent = next === "file" ? "For relative links only. Nothing will be fetched."
    : engine?.offline ? "Live access is off. Restart aycc serve without --offline to use a URL."
    : "Only crawl public HTTPS pages you have permission to access.";
  $("max-pages").readOnly = next !== "live";
  $("max-depth").readOnly = next !== "live";
  if (next !== "live") $("max-pages").value = 1;
  $("run").disabled = next === "live" && engine?.offline;
}

async function buildJob() {
  const options = {
    max_pages: $("max-pages").valueAsNumber,
    max_depth: $("max-depth").valueAsNumber,
    max_bytes: $("max-mib").valueAsNumber * 1048576,
    timeout: $("timeout").valueAsNumber,
    infer: $("method").value !== "overview",
  };
  if (source === "sample") {
    options.document = { media_type: "application/json", body: sample };
  } else if (source === "file") {
    const file = $("file-input").files[0];
    if (!file || file.size > Math.min(4194304, options.max_bytes)) {
      throw new Error("Select a file within the body limit and no larger than 4 MiB.");
    }
    const types = new Map([["html", "text/html"], ["htm", "text/html"], ["txt", "text/plain"], ["json", "application/json"]]);
    const media_type = types.get(file.name.split(".").pop().toLowerCase());
    if (!media_type) throw new Error("Choose an HTML, JSON or plain text file.");
    const body = new TextDecoder("utf-8", { fatal: true }).decode(await file.arrayBuffer());
    options.document = { media_type, body };
  }
  const method = $("method").value;
  const query = $("query").value.trim();
  if (methods[method][1] && !query) throw new Error("Enter the fields you want to extract.");
  if (method === "prompt") options.prompt = query;
  if (method === "fields") options.fields = query.split(",").map(s => s.trim());
  if (method === "css" || method === "xpath") {
    options[method] = query.split("\n").map(s => s.trim()).filter(Boolean);
    if ($("row").value.trim()) options[method === "css" ? "row" : "row_xpath"] = $("row").value.trim();
  }
  if ($("items").value.trim()) options.items = $("items").value.trim();
  const url = source === "sample" ? sampleUrl : $("url").value.trim() || "https://import.example/";
  return { url, options };
}

function dialog(title, ...content) {
  $("dialog-title").textContent = title;
  $("dialog-content").replaceChildren(...content);
  $("detail").showModal();
}

function inspect({ page, record, index }) {
  const origin = node("p", page.url);
  const time = page.captured_at ? `Captured ${page.captured_at}` : "Imported document";
  const detail = page.revalidated_at ? `${time} / Revalidated ${page.revalidated_at}` : time;
  dialog(`Record ${index}`, origin, node("p", detail, "hint"), node("pre", JSON.stringify(record, null, 2)));
}

function table(headers) {
  const el = node("table");
  const head = el.createTHead().insertRow();
  for (const label of headers) {
    const th = node("th", label);
    th.scope = "col";
    head.append(th);
  }
  $("content").replaceChildren(el);
  return el.createTBody();
}

function cell(td, value) {
  if (typeof value === "boolean") {
    td.append(node("span", String(value), value ? "bool" : "bool no"));
  } else if (value == null) {
    td.append(node("span", value === null ? "null" : "missing", "null"));
  } else {
    const text = typeof value === "object" ? JSON.stringify(value) : String(value);
    td.textContent = text.length > 240 ? `${text.slice(0, 240)}...` : text;
  }
}

function showTable() {
  const term = filter.value.trim().toLowerCase();
  const matches = term ? rows.filter(({ record }) =>
    Object.values(record).some(value => JSON.stringify(value).toLowerCase().includes(term))) : rows;
  const batch = matches.slice(offset, offset + pageSize);
  const visible = compact.matches && current.source === "sample" && fields.length === 5
    ? ["name", "price", "available"] : fields.slice(0, compact.matches ? 3 : 30);
  const body = table(["#", ...visible, ""]);
  body.parentElement.classList.toggle("compact", compact.matches && visible.length === 3);
  for (const item of batch) {
    const tr = body.insertRow();
    tr.className = "record";
    tr.insertCell().textContent = item.index;
    for (const key of visible) cell(tr.insertCell(), Object.hasOwn(item.record, key) ? item.record[key] : undefined);
    const button = node("button");
    button.setAttribute("aria-label", `Inspect record ${item.index}`);
    button.append(document.querySelector("#next svg").cloneNode(true));
    tr.insertCell().append(button);
    tr.addEventListener("click", () => inspect(item));
  }
  if (!batch.length) $("content").replaceChildren(node("p", "No matching records.", "empty"));
  $("prev").disabled = offset === 0;
  $("next").disabled = offset + pageSize >= matches.length;
  $("count").textContent = `${batch.length ? offset + 1 : 0}-${offset + batch.length} of ${matches.length} records`
    + (visible.length < fields.length ? ` / ${visible.length} of ${fields.length} fields` : "");
}

function showView(name) {
  view = name;
  for (const tab of tabs) tab.setAttribute("aria-pressed", tab.dataset.view === name);
  $("filter").hidden = $("pager").hidden = name !== "table";
  $("content").scrollTo(0, 0);
  const report = current.report;
  if (name === "table") {
    showTable();
  } else if (name === "schema") {
    const body = table(["Field", "Type", "Present", "Missing", "Null"]);
    for (const [key, info] of Object.entries(report.schema.fields)) {
      const tr = body.insertRow();
      for (const value of [key, info.types.join(", ") || "null", info.present, info.missing, info.nulls]) {
        tr.insertCell().textContent = value;
      }
    }
    $("count").textContent = `${fields.length} fields across ${rows.length} records`;
  } else {
    const text = JSON.stringify(report, null, 2);
    $("content").replaceChildren(node("pre", text.slice(0, 100000)));
    $("count").textContent = text.length > 100000 ? "Preview limited to 100,000 characters. Download the full JSON." : "Full JSON report";
  }
}

function showReport(entry) {
  current = entry;
  const { report } = entry;
  rows = [];
  const keys = new Set();
  for (const page of report.pages) {
    for (const record of page.records) {
      for (const key of Object.keys(record)) keys.add(key);
      rows.push({ page, record, index: rows.length + 1 });
    }
  }
  fields = Array.from(keys);
  if (entry.source === "sample") {
    const order = ["name", "category", "price", "stock", "available"];
    fields.sort((a, b) => order.indexOf(a) - order.indexOf(b));
  }
  $("state").classList.remove("failed");
  $("state").textContent = "Complete";
  $("mode").textContent = entry.source === "sample" ? "Example data" : report.source_mode === "live"
    ? `Live / ${report.elapsed_ms} ms` : "Imported file";
  $("origin").textContent = report.pages[0].url.replace(/^https:\/\//, "");
  $("records").textContent = rows.length;
  $("pages").textContent = report.pages.length;
  $("requests").textContent = report.requests;
  const [amount, unit] = size(report.bytes);
  $("size").replaceChildren(amount, node("small", ` ${unit}`));
  $("limit").hidden = !report.discovery_limited;
  $("views").hidden = false;
  $("message").hidden = true;
  $("download").disabled = false;
  document.querySelector("[data-view=schema]").disabled = !report.schema;
  offset = 0;
  filter.value = "";
  showView("table");
}

async function run(preview = false) {
  $("settings").disabled = true;
  $("results").setAttribute("aria-busy", "true");
  $("history").disabled = $("download").disabled = true;
  $("views").hidden = $("limit").hidden = true;
  $("message").hidden = false;
  $("message").textContent = "Extracting and checking records...";
  $("state").classList.remove("failed");
  $("state").textContent = "Running";
  $("origin").textContent = "Crawl results";
  $("mode").textContent = "";
  for (const key of ["records", "pages", "requests", "size"]) $(key).textContent = "-";
  try {
    const { url, options } = await buildJob();
    const report = await crawl(url, options, Number(location.port || 80));
    const entry = { source, report };
    showReport(entry);
    if (!preview && report.bytes <= 4194304 && rows.length <= 10000) {
      history.unshift(entry);
      history.splice(5);
      $("run-count").textContent = history.length;
      $("run-count").hidden = false;
    }
  } catch (error) {
    $("state").classList.add("failed");
    $("state").textContent = "Failed";
    current = null;
    $("message").replaceChildren(node("strong", "No records returned"), node("p", error.message));
    if (error instanceof CrawlError) {
      $("requests").textContent = error.requests;
      $("size").textContent = size(error.bytes).join(" ");
    }
  } finally {
    $("settings").disabled = $("history").disabled = false;
    $("results").setAttribute("aria-busy", "false");
    if (!preview && matchMedia("(max-width: 900px)").matches) $("results").scrollIntoView({ block: "start" });
  }
}

for (const button of sources) button.addEventListener("click", () => selectSource(button.dataset.source));
for (const tab of tabs) tab.addEventListener("click", () => showView(tab.dataset.view));
$("method").addEventListener("change", configure);
$("job").addEventListener("submit", event => {
  event.preventDefault();
  if (!$("settings").disabled && !$("run").disabled) run();
});
$("job").addEventListener("reset", () => queueMicrotask(() => {
  $("advanced").open = false;
  selectSource("sample");
  configure();
}));
document.addEventListener("keydown", event => {
  if (event.ctrlKey && event.key === "Enter" && !$("detail").open) $("job").requestSubmit();
});
filter.addEventListener("input", () => { offset = 0; showTable(); });
compact.addEventListener("change", () => { if (current && view === "table") showTable(); });
$("prev").addEventListener("click", () => { offset -= pageSize; showView("table"); });
$("next").addEventListener("click", () => { offset += pageSize; showView("table"); });
$("close").addEventListener("click", () => $("detail").close());
$("guide").addEventListener("click", () => dialog("Local API",
  node("p", "Send JSON to this local endpoint. Omit document only for a permitted live crawl."),
  node("pre", `POST ${location.origin}/v1/crawl\nContent-Type: application/json\n\n` + JSON.stringify({
    url: sampleUrl, document: { media_type: "text/html", body: "<h1>Menu</h1>" }, css: ["name=h1"],
  }, null, 2)),
  node("p", `GET /health checks availability. AYCC ${engine?.version ?? ""} accepts one job at a time.`)));
$("history").addEventListener("click", () => {
  const items = history.map(({ report }, i) => {
    const button = node("button", report.pages[0].url, "history-row");
    const count = report.pages.reduce((sum, page) => sum + page.records.length, 0);
    button.append(node("small", `${count} records`));
    button.addEventListener("click", () => { showReport(history[i]); $("detail").close(); });
    return button;
  });
  dialog("Run history", node("p", "This tab keeps up to five successful runs under 4 MiB and 10,000 records. Reload to clear."),
    ...(items.length ? items : [node("p", "Run a crawl to add it here. The initial example is a preview.", "hint")]));
});
$("download").addEventListener("click", () => {
  const link = node("a");
  link.download = "aycc-results.json";
  link.href = URL.createObjectURL(new Blob([JSON.stringify(current.report), "\n"], { type: "application/json" }));
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
});

// A tilted wire globe, drawn locally rather than loading decorative assets.
function drawGlobe() {
  const shape = (type, attributes) => {
    const part = document.createElementNS("http://www.w3.org/2000/svg", type);
    for (const [key, value] of Object.entries(attributes)) part.setAttribute(key, value);
    $("mesh").append(part);
  };
  const lines = { fill: "none", stroke: "#a0dfbf", "stroke-width": .7, opacity: .28, transform: "rotate(-24 202 118)" };
  for (let i = -5; i <= 5; i++) {
    const y = i * 17;
    const radius = Math.sqrt(106 ** 2 - y ** 2);
    shape("ellipse", { ...lines, cx: 202, cy: 118 + y, rx: radius, ry: radius * .13 });
    if (i >= 0) shape("ellipse", { ...lines, cx: 202, cy: 118, rx: Math.max(0.5, i * 21.2), ry: 106 });
  }
  shape("path", { d: "M18 184 Q100 64 228 130 T340 58 M35 188 Q124 180 149 82 T336 117", stroke: "#b1f6cf", fill: "none", opacity: .62 });
  for (const [cx, cy] of [[107,111],[141,105],[216,124],[287,135],[67,180]]) {
    shape("circle", { cx, cy, r: 8, fill: "#ff976c", opacity: .15 });
    shape("circle", { cx, cy, r: 3, fill: "#ffa17b" });
  }
}

drawGlobe();
configure();
selectSource("sample");
try {
  const health = await fetch("/health");
  if (!health.ok) throw new Error("Cannot connect to the local API.");
  engine = await health.json();
  $("engine").classList.add("online");
  $("engine").textContent = engine.offline ? "Offline mode" : "Local engine";
  $("engine").title = $("engine").textContent;
  await run(true);
} catch {
  $("engine").textContent = "Disconnected";
  $("state").textContent = "Unavailable";
  $("message").hidden = false;
  $("message").textContent = "Restart aycc serve and reload this page.";
}

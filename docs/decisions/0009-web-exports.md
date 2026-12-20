# 0009: Preserve record provenance in alternate web exports

Use `--format json` (the default) for the entire validated crawl, including usage, optional schema and refresh details. Other formats are record views. Export a single pass in page and row order, with one-based indices and a query-free source URL. A limited discovery scope is explicit on every row. `--output` publishes a completed temporary file in the destination directory without replacing an existing path. Standard output supports all text formats with UTF-8 and a final LF. Diagnostics stay on stderr.

- JSONL stores one object per line with `record`, `source_mode`, `url`, `page_index`, `record_index`, `captured_at`, `revalidated_at` and `discovery_limited`.
- SQLite requires `--output`. The `records` table holds the same metadata and `record_json` as validated JSON text. The composite key orders pages and records. Use bound parameters, not source data as SQL identifiers. For example: `SELECT json_extract(record_json, '$.name'), url FROM records ORDER BY page_index, record_index;`.
- CSV and Markdown use the sorted union of field names followed by `aycc_` provenance columns. Names beginning `aycc_` or `field.` gain a `field.` prefix. Missing and null cells are empty. Arrays and objects use compact JSON. To bound sparse expansions, reject more than 1024 data columns or two million cells including provenance.
- CSV prefixes formula-like string values and headings with an apostrophe; numeric values, including negatives, retain their numeric spelling. Markdown escapes markup, pipes and raw HTML, displaying newlines as line breaks. Treat table views as display formats, not round-trip serialization.

Live captures can change between runs. Compare deterministic imported text bytes or the ordered SQLite rows, not physical SQLite files across different library versions. The forecast export contract is unchanged.

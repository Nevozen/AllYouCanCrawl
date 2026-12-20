# Web records

`aycc crawl URL` processes a permitted HTTPS page. `--input FILE` uses only a local file; it does not fetch the URL, images, styles or scripts. Both paths use the same extractor. Results are in `pages[].records`. The example inputs in `tests/fixtures/web` are synthetic.

HTML returns a title, description, language, normalized body text, HTTPS image references with alt text and table grids in document order. Missing metadata is null. Query strings are removed from page and image URLs. Plain text returns one `text` field. UTF-8 only. Tables retain cell order, not visual rowspan or colspan expansion. The static parser skips scripts, styles, templates, noscript and explicitly hidden elements. It does not calculate CSS visibility. No response can enable rendering or change the [access policy](decisions/0007-web-access.md).

The 4 MiB per-input limit applies to imported files too. More than 100000 HTML nodes, unsupported media and invalid UTF-8 are errors, not empty successes.

## HTML selectors

```sh
aycc crawl https://store.example/menu/ --input tests/fixtures/web/shop.html --row .product --css name=.name --xpath 'price=number(.//span)' --css 'link=a::attr(href)'
```

`--row` (CSS) or `--row-xpath` selects elements in document order. Without either, fields run once from the document root. Without fields each selected row becomes a text record. Repeat `--css name=selector` or `--xpath name=expression` for required columns. Use relative XPath such as `.//h2` or `@data-id` inside a row. `href` and `src` attribute selections resolve to public HTTPS URLs stripped of query and fragment. XPath scalars preserve numbers and booleans.

The CLI parses selectors before fetching. Empty row sets, multiple nodes for a single field, missing required values, over 32 fields, over 10000 rows per page or more than 16 MiB of selected values per page are errors. Diagnostics count rows and columns starting at one, CSS columns first, then XPath.

## Optional inline JavaScript

Use `--render` only for a trusted, authorized document that needs inline DOM updates. Install Python 3.11+ (`python` on Windows, `python3` elsewhere) and the optional sandboxed Chromium runtime separately:

```sh
python -m pip install playwright==1.59.0
python -m playwright install chromium
aycc crawl https://store.example/ --input tests/fixtures/web/dynamic.html --render --wait-for .ready --css status=main
cargo test --frozen -p aycc-cli --test crawl browser_executes -- --ignored
```

The example changes from `Pending` to `Ready offline`. Without `--input`, the normal HTTPS client fetches one page after checking robots. Chromium receives the HTML over a pipe, not the seed URL. It runs in a fresh offline context on a synthetic origin with the browser sandbox enabled, `sandbox allow-scripts` CSP, blocked subrequests and no session import. This is not support for applications requiring remote scripts, additional API calls, frames or login. Use a documented JSON source for those data flows instead.

`--wait-for` waits for a CSS match; otherwise the snapshot is taken after DOMContentLoaded. The remaining job deadline includes browser startup and shutdown. `rendered_bytes` is the DOM size, separately capped at the smaller of 4 MiB or `--max-bytes`. HTTP usage counts the original bodies. An unavailable sandbox, script error, external script tag, timeout or oversized snapshot fails the job; there is no static fallback. Browser CPU and RAM are not hard-capped. Browser-dependent checks are optional; static extraction never launches Python.

## JSON and fields

```sh
aycc crawl https://store.example/ --input tests/fixtures/web/menu.json --items /data/items --fields name,price=/offer/price,stock,available
```

In Git Bash on Windows, prefix commands containing JSON Pointers or XPath with `MSYS2_ARG_CONV_EXCL='*'` to prevent automatic path conversion. PowerShell and native Unix shells need no prefix.

For an authorized documented GET endpoint, omit `--input` and supply the actual HTTPS URL. A JSON or `+json` response must contain an object or a nonempty array of up to 10000 objects, optionally at `--items` (a JSON Pointer). By default the complete selected objects are returned; request only public fields you need. `--fields` projects columns from each record, including HTML records. `alias=/path` selects a nested value relative to the row. Missing or null required values fail the batch; zero and false retain their types. Query strings are omitted from provenance, not from arbitrary extracted data.

## Infer a schema

```sh
aycc crawl https://store.example/menu/ --input tests/fixtures/web/shop.html --infer
aycc crawl https://store.example/menu/ --input tests/fixtures/web/shop.html --fields name,price
```

`--infer` reports the observed top-level field types and present, missing and null counts across **all** returned rows. Present includes null. It does not infer mandatory fields, coerce price strings to numbers or fill gaps. In the example, one of two products lacks an image. Explicit `--fields` makes those fields required.

For JSON, a single nested array of objects can be inferred; multiple candidate arrays require `--items`. For HTML, inference recognizes product, `data-record` or article containers, `data-field`, simple `itemprop` names, common class hints and image references. Field names outside the overview also request row detection. This is a heuristic, not a universal page model. Use explicit row and field selectors to override it. Schema reports are limited to 1024 distinct field names.

## Local language requests

```sh
aycc crawl https://store.example/ --input tests/fixtures/web/menu.json --prompt "Ambil semua nama produk, harga dan ketersediaan stok"
aycc crawl https://store.example/ --input tests/fixtures/web/shop.html --prompt "Extract product names and prices"
```

`--prompt` is a small Indonesian/English field grammar, not a general chatbot. It enables inference, requires each requested column and only selects observed values. It recognizes name, price, stock, available, image, URL, title, author, date, description, content, text, language, ID and SKU. `ketersediaan stok` selects the reported stock value; `available` selects a reported availability field, not a conversion from quantity. An exact key takes priority over a unique nested or translated key. No model, account or prompt transmission is needed.

Unknown vocabulary, missing required values and ambiguous nested keys fail. Use `--items` to select a collection, or replace the prompt with explicit fields or selectors. Text from the source never becomes a prompt or changes crawl options.

## Export web records

```sh
aycc crawl https://store.example/ --input tests/fixtures/web/shop.html --fields name,price --format csv --output menu.csv
aycc crawl https://store.example/ --input tests/fixtures/web/menu.json --infer --format jsonl
aycc crawl https://store.example/ --input tests/fixtures/web/menu.json --infer --format markdown
aycc crawl https://store.example/ --input tests/fixtures/web/menu.json --infer --format sqlite --output menu.sqlite
```

Default JSON retains the complete report. All formats preserve the ordering and origin of each row. A named output must be new and its parent directory must exist. Use JSON, JSONL or SQLite for exact types. See [the export contract](decisions/0009-web-exports.md) for table escaping, metadata and SQL.

## Conditional refresh

```sh
aycc crawl https://example.org/ --incremental --cache-dir .aycc/cache
```

Run again in the same private directory to revalidate eligible pages. Use only when you are allowed to retain the original public response. This opt-in stores full response bodies locally, not just the selected fields. The default directory is `.aycc/cache`. It is not an offline data source and does not apply to `--input`, rendering or forecasts.

The report includes `refresh.written` (new or replaced entries), `updated` (previously cached pages returned as 200), `revalidated` (confirmed 304) and `reused_bytes`. `bytes` includes robots and reused bodies; subtract `reused_bytes` for downloaded body bytes, not wire bytes. `captured_at` remains the original capture time on a hit, with a separate `revalidated_at`. A server that does not explicitly permit retention still works but its page is fetched in full each time. See [snapshot rules](decisions/0008-web-snapshots.md).

## Link discovery

```sh
aycc crawl https://example.org/ --max-pages 10 --max-depth 2 --timeout 60
```

The default is one page. A larger `--max-pages` enables breadth-first discovery for live jobs only. Choose an origin where you have permission to follow links. The page cap includes the seed (1 to 1000); the request cap adds one for robots. All pages share the body and time budgets. The seed is depth 0; default depth is 4.

Resolve links against the document base, drop fragments, keep distinct queries and ignore downloads, off-origin destinations, non-HTTPS schemes and `nofollow` links or pages. Each scheduled URL is checked against robots before fetching. `discovery_limited` indicates that eligible links lay beyond the requested page or depth scope. A transport, robots, HTTP or extraction error fails the job instead of exporting a prefix.

## Pagination

Use `--next` with at least two live pages to follow just one continuation per page, not every link. The same limits and `discovery_limited` apply. Each step costs one level of depth. These are example URL shapes, not working endpoints:

```sh
aycc crawl https://store.example/list --next 'a[rel=next]' --max-pages 5
aycc crawl https://store.example/api --items /items --next /next_url --max-pages 5
aycc crawl https://store.example/api --items /items --next /next_cursor --cursor-param after --max-pages 5
```

A CSS selector must match one link with an href or none (the last page). A JSON Pointer reads a relative or absolute HTTPS continuation, or an opaque string when `--cursor-param` is supplied. A null or empty string ends JSON pagination. A missing pointer, duplicate page, disallowed destination or ambiguous link fails the job. The cursor replaces a single query parameter and never changes the destination. Select only the record array if the envelope contains private state.

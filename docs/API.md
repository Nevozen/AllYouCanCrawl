# Local API and clients

From the repository root start `cargo run --quiet --frozen -- serve --offline`. The default endpoint is `http://127.0.0.1:8787`. `--port 0` picks a free port and prints the address on stderr. Keep the terminal running; Ctrl+C stops the service.

`GET /health` returns `status`, `offline` and `version`. `POST /v1/crawl` accepts one JSON object with `Content-Type: application/json`. This offline example returns two typed product records and zero requests:

```json
{
  "url": "https://store.example/",
  "document": {
    "media_type": "application/json",
    "body": "[{\"name\":\"Kopi Susu\",\"price\":18000},{\"name\":\"Teh Melati\",\"price\":12000}]"
  },
  "fields": ["name", "price"],
  "infer": true
}
```

`document.body` is a UTF-8 string, not a path. HTML and plain text use `text/html` and `text/plain`. Only omit `document` for a live job on a server started **without** `--offline`. Null, invalid and unknown options fail. The URL is always required and must be a public HTTPS seed without credentials. Only use sources you have permission to access.

Use the [CLI web options](WEB.md) with snake_case keys: `fields`, `css` and `xpath` are arrays of strings; `row`, `row_xpath`, `prompt`, `items`, `next` and `cursor_param` are strings. `infer` is a boolean. `max_pages` defaults to 1 (up to 1000), `max_depth` to 4 (0 to 1000), `max_bytes` to 4194304 (up to 67108864), and `timeout` to 30 seconds (up to 300). A single inline document cannot start traversal. The server has no options for file access, rendering, cache directories or local command execution.

Status 200 returns the same JSON report as the CLI. Errors have `error` and, for failed extractions, `requests` and `bytes` without partial records. Expect 400/422 for invalid jobs or extraction failures, 403 for offline or origin restrictions, 408/413/415 for upload timeout, size or media errors, and 429 when busy. Do not retry denied requests. See the [loopback boundary](decisions/0010-local-api.md).

## Python

Use Python 3.10+ from the repository root:

```python
from pathlib import Path
from sdk.aycc import crawl

html = Path("tests/fixtures/web/shop.html").read_text(encoding="utf-8")
report = crawl("https://store.example/", document={"media_type": "text/html", "body": html},
               fields=["name", "price"])
print(report["pages"][0]["records"])
```

## JavaScript

Node 18+ with ES modules, from the repository root:

```js
import { readFile } from "node:fs/promises";
import { crawl } from "./sdk/aycc.mjs";

const body = await readFile("tests/fixtures/web/shop.html", "utf8");
const report = await crawl("https://store.example/", {
  document: { media_type: "text/html", body }, fields: ["name", "price"]
});
console.log(report.pages[0].records);
```

Both SDKs expose `CrawlError` with `status`, `requests` and `bytes` on API errors. Select a different local port with the Python `port` keyword or the third JavaScript argument. After `cargo build --frozen -p aycc-cli`, check both clients against a temporary offline instance via `python sdk/check.py target/debug/aycc` (append `.exe` on Windows). Node is not required for Rust or CLI verification.

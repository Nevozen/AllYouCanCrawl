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

## JSON and fields

```sh
aycc crawl https://store.example/ --input tests/fixtures/web/menu.json --items /data/items --fields name,price=/offer/price,stock,available
```

In Git Bash on Windows, prefix commands containing JSON Pointers or XPath with `MSYS2_ARG_CONV_EXCL='*'` to prevent automatic path conversion. PowerShell and native Unix shells need no prefix.

For an authorized documented GET endpoint, omit `--input` and supply the actual HTTPS URL. A JSON or `+json` response must contain an object or a nonempty array of up to 10000 objects, optionally at `--items` (a JSON Pointer). By default the complete selected objects are returned; request only public fields you need. `--fields` projects columns from each record, including HTML records. `alias=/path` selects a nested value relative to the row. Missing or null required values fail the batch; zero and false retain their types. Query strings are omitted from provenance, not from arbitrary extracted data.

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

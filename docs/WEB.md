# Web records

`aycc crawl URL` processes a permitted HTTPS page. `--input FILE` uses only a local file; it does not fetch the URL, images, styles or scripts. Both paths use the same extractor. Results are in `pages[].records`. The example inputs in `tests/fixtures/web` are synthetic.

HTML returns a title, description, language, normalized body text, HTTPS image references with alt text and table grids in document order. Missing metadata is null. Query strings are removed from page and image URLs. Plain text returns one `text` field. UTF-8 only. Tables retain cell order, not visual rowspan or colspan expansion. The static parser skips scripts, styles, templates, noscript and explicitly hidden elements. It does not calculate CSS visibility. No response can enable rendering or change the [access policy](decisions/0007-web-access.md).

The 4 MiB per-input limit applies to imported files too. More than 100000 HTML nodes, unsupported media and invalid UTF-8 are errors, not empty successes.

# 0003: Make the forecast source explicit in the command and the data

`aycc forecast --source fixture --format json` and `aycc forecast --source fixture --format csv` replay the [bundled example](../JEDDAH.md). Require the source and format once each, in either order. Reject unsupported modes before loading the fixture. Neither the local clock nor a network service participates.

The adapter validates the complete batch before the CLI writes output. Export UTF-8 with a final LF. Use Serde for JSON and the csv crate for quoting and escaping. Both formats carry `source`, `source_mode`, `location_id`, `location`, `time_zone` and `captured_at`. The capture instant is RFC 3339 UTC (`2026-12-19T21:00:00Z`), which is local midnight on 2026-12-20 in Asia/Riyadh.

- JSON stores provenance once at the top level alongside `records`. Each day contains `date`, `high_c`, `low_c` and `predictability_icons`. Omit `predictability_percent` when unknown.
- CSV starts with the four daily columns in oracle order. Include a fifth `predictability_percent` column only when at least one day has a reported percentage. Leave missing cells empty, not zero. Append the six provenance columns to each row so filtered rows retain their origin.

Preserve local date order and unrounded numerical values. Do not interpret four icons as a percentage. Keep diagnostics off stdout so both formats can be piped to other tools.

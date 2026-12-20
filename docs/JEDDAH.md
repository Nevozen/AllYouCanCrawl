# Acceptance case 001 · Jeddah airport

Use the [meteoblue seven-day view](https://www.meteoblue.com/en/weather/week/jeddah-king-abdul-aziz-international-airport_saudi-arabia_6300018). Location ID 6300018 identifies Jeddah King Abdul Aziz International Airport, approximately 21.67 N, 39.15 E, 14 m. Use Asia/Riyadh, UTC+03. Include the local start date and the following six calendar days.

## Screenshot oracle

[Expected rows](../tests/fixtures/jeddah/expected.csv) are transcribed from the supplied screenshot dated 2026-12-20. Preserve the file as a historical oracle. It is not a live reading or a captured API response. Do not read it as production input or generate both sides of a test from it.

| Local date | High °C | Low °C | Active targets out of 4 |
| --- | ---: | ---: | ---: |
| 2026-12-20 | 31 | 24 | 4 |
| 2026-12-21 | 31 | 25 | 4 |
| 2026-12-22 | 33 | 24 | 4 |
| 2026-12-23 | 32 | 23 | 4 |
| 2026-12-24 | 32 | 21 | 4 |
| 2026-12-25 | 31 | 21 | 4 |
| 2026-12-26 | 30 | 21 | 3 |

Count the bright target-and-arrow symbols below sunshine hours. Grey icons are inactive. Zero active icons is a valid very-low forecast. Missing indicators are unknown and fail a complete extraction. The five labels are very low, low, medium, high and very high. A 4/4 symbol does not imply 100% certainty.

## Offline replay

`aycc_sources::jeddah::fixture()` uses a [hand-authored basic-day example](../tests/fixtures/jeddah/basic-day.json), not the CSV. Its dates and temperatures reflect the screenshot table. The input is synthetic: it is not an API capture. For this fixture only, classes 1 through 5 encode zero through four active icons. There is no reported percentage in the bundled sample.

The synthetic capture instant is 2026-12-20T00:00:00+03:00. The replay clock is fixed at 2026-12-19T21:15:00Z (00:15 in Riyadh), independent of the sample and the machine clock. Neither timestamp claims to be the original screenshot time. `parse_fixture` takes an explicit RFC 3339 reference instant and rejects future captures, captures from an earlier local day and forecasts that do not start on that local day.

After `cargo fetch --locked`, run `cargo test --frozen -p aycc-sources --test jeddah`. The tests compare the normalized days against the unchanged CSV and mutate only the JSON input in memory. See [the fixture decision](decisions/0002-jeddah-replay.md) for the validation boundary.

## Authorized live input

Use `aycc forecast --source live --format json` or `--format csv` only with [authorized access](https://docs.meteoblue.com/en/weather-apis/forecast-api/overview). Supply `METEOBLUE_API_KEY` via the process environment. The command consumes quota and never retries or falls back to a fixture. It requires a public IPv4 route and the system TLS trust store.

`captured_at` is the retrieval instant and `model_updated_at` is the provider update in UTC. Dates start today in Asia/Riyadh. Live records contain `predictability_class` (integer 0 through 5), **not** `predictability_icons`, plus `predictability_percent` only where reported. This distinction is also represented by the Rust `Predictability` enum. See [the basic-day decision](decisions/0004-basic-day.md).

**Pending:** no authorized, time-matched live response and seven-day view were available for comparison. Compare the same station, local dates and model issuance before asserting icon mapping or rounding. Keep raw responses and keys out of reports. CI uses a loopback mock only.

## Contract and tests

- Normalize records to date, high_c, low_c and predictability_icons. Include optional predictability_percent only when actually reported. Add source, source mode, location, zone and capture time as metadata where known.
- For a permitted basic-day response validate metadata, units, dates and array alignment before reading data_day.time, temperature_max, temperature_min and predictability_class. Confirm the provider's 1–5 class scale against a paired authorized response before treating class minus one as verified live equivalence.
- Preserve raw precision until presentation. Test the rounding rule against a paired sample. Check seven unique consecutive dates, high ≥ low, and integral icons in 0–4. Reject gaps, invalid location, mismatched units, invalid indicators, timeouts and stale live data.
- Test local midnight, month and year boundaries. Run a mutation case with a changed temperature and changed icon count. Confirm the output changes. Never load cached examples on a live error.
- Use local fixtures for CI and repeated benchmarks. A live smoke test needs authorized access. Compare against a same-time reference and report differing issuance times. Do not run performance load tests on meteoblue.

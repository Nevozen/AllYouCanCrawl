# Product

## Goal

A developer supplies an authorized source, a schema and a budget. AYCC returns validated records with provenance and explains missing data. It should be possible to rerun the same extraction offline on a permitted fixture.

## First user story

For Jeddah King Abdul Aziz International Airport, return seven consecutive local dates including today, daily high and low in Celsius and forecast predictability on a zero-to-four icon scale. Export JSON and CSV. Preserve the source percentage only if provided.

## Milestone boundaries

- First demonstrate a repeatable offline result with an independent oracle. Then test a documented live provider with permission.
- Prove reuse on a second, unrelated source before expanding the interface. Reject a dependency on Jeddah-specific logic inside the engine.
- Add explicit limits for requests, bytes, concurrency and duration. Record consumed resources alongside errors.
- Treat browser rendering, SDKs, scheduling, a desktop UI and hosted services as later decisions. Measure demand and cost first.

## Acceptance

Users can distinguish a recorded example, an imported response and a fresh result, verify the location and time, and identify records discarded by validation. Offline tests must work without a model, browser, account or network connection.

# 0002: Keep basic-day replay separate from live input

The [Jeddah example](../JEDDAH.md) needs a repeatable input independent of the expected CSV. Use a small synthetic JSON document with station metadata, units and daily columns. Embed it in `aycc-sources`, not the core. The adapter sets `SourceMode::Fixture` itself. A caller cannot relabel this replay as live data.

Use Serde and serde_json for strict decoding, with seven-element arrays so truncating a zip cannot hide misalignment. Reject payloads over 16 KiB before decoding. The usage snapshot counts the input bytes; there are no requests, concurrent transfers or network wait. Use Chrono without the system clock to compare a supplied instant to the local calendar at the validated UTC+03 offset. This fixed offset applies only to this case.

Validate each day through the core job, without rounding the temperatures or deriving missing percentages. The synthetic class mapping and clock are fixture conventions, not evidence of provider behavior. A live adapter needs separate authorization and a paired sample before asserting class or rounding equivalence.

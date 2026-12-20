# 0001: Validate typed batches at the adapter boundary

Use a Rust `Schema` with distinct `Input` and `Record` types instead of a shared map of strings. An adapter can accept missing or unparsed values without making them valid output states. `required` distinguishes absence from values such as zero. Each schema owns its field names, conversions and domain rules. The core does not depend on an adapter, a serialization format or a network library.

`Job::validate` checks reported resource usage before validating a finite batch in input order. Limits are inclusive; specify zero requests and zero concurrency for offline jobs. A caller must bound its input and enforce limits while doing work. The final check does not schedule requests or interrupt running work.

Successful records share one provenance and usage snapshot. `SourceMode` distinguishes fixtures, imports and live results. Unknown capture time stays absent; replay time is not capture time. A failure carries usage and identifies the exhausted resource or the first invalid one-based row and schema field, without including rejected values. No partial batch is returned.

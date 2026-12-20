# 0006: Revalidate every retained page

Use an opt-in [in-memory cache](../../crates/aycc-store/src/lib.rs) around a `Conditional` origin. An adapter must be bound to one authorization scope and representation and explicitly permit retention by returning a cacheable validator. The loopback test adapter declines any `Cache-Control` or `Vary` header. No weather data is cached.

Keep only strong, quoted ASCII entity tags up to 256 bytes. Send the validator for the exact page in `If-None-Match`. A 304 requires an existing entry, the identical strong tag and an empty body. A 200 supersedes the old entry, even if the new response cannot be retained. Always decode and validate every resulting body, including reused bytes. Never use a cached copy to recover from transport, status, schema or budget errors.

Changing source or mode clears the store. A failed traversal discards all entries, including any unvalidated updates. Use `clear` or drop the cache to discard retained data. The capacity covers body and tag bytes; allocator and index overhead contribute to measured process memory. If an entry cannot fit, skip retention, not validation. The job byte limit still counts all bytes supplied to the decoder. The server independently counts actual transferred payload and HTTP message bytes.

This is not a general-purpose HTTP cache. Weak validators, heuristic freshness, range requests, shared or persistent storage and offline reuse are out of scope. A server that returns 304 for a changed representation with the same validator violates the premise; only use validators from a reliable, authorized origin.

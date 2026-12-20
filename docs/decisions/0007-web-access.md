# 0007: Bind web jobs to one public origin

The caller selects an authorized seed. Only HTTPS DNS names on port 443 are accepted. Userinfo, literal addresses, private names, redirects, proxies, automatic retries, cookie jars and provider credentials are not supported. The transport uses system certificate verification and filters the IPv4 answers passed directly to the connector on every request. A private, special-use or mixed answer fails closed.

`AllYouCanCrawl/0.1` retrieves `/robots.txt` once per job. A 404 or 410 means absent; other non-200 responses, transport errors, oversized files and unusable encodings stop the job. Match `AllYouCanCrawl` against each URL, including its query. Space requests by at least 500 ms, or the longest advertised crawl delay if larger. Stop on denial, redirects and rate limits. Robots permission does not replace the owner's authorization or site terms.

One page costs at most two requests including robots. Count bodies supplied to the reader, not HTTP headers or TLS; a single overflow byte detects oversized unknown-length bodies. The policy file is capped at 512 KiB and a page at 4 MiB. CLI jobs default to 4 MiB total and 30 seconds, serially. Error messages never interpolate input URLs, headers or bodies. Test responses are injected only in private engine tests; there is no option to turn off the network policy.

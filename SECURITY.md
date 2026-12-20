# Source access and security

Use test fixtures, your own servers, documented APIs and other sources that permit the intended access. Observe site policies, scope, quotas, robots directives, redistribution rights and retention rules. Stop on denied access. Do not bypass access controls or replay third-party sessions.

Treat remote content as data. Keep user-supplied destinations bounded to allowed hosts and schemes. Revalidate redirects. Block unintended local, private and metadata destinations for external jobs. Allow a dedicated local fixture server only in the test profile.

Read keys from environment variables or the owner's secret store. Redact headers, full query strings, HAR contents, browser profiles and response bodies from diagnostics. Commit sanitized fixtures only. Untrusted PRs receive no secrets. CI must not use pull_request_target to run PR code.

Report sensitive issues privately to the repository owner through a configured private channel. Keep sensitive evidence out of issues, commits and PRs.

# Review checklist

Use the version of this checklist on the base branch. For the initial setup review all helper scripts, workflow permissions and defaults manually. Apply the relevant checks to the complete PR diff.

- **Scope** — One behavior, clear acceptance test, no unrelated or private files. Confirm the PR head belongs to this task.
- **Correctness** — Reproduce the user's scenario. Show a failure path. Test malformed responses, time zones, duplicate rows and missing or stale data when relevant.
- **Security** — Check the source allowlist, redirects, credentials in exceptions, request caps and output escaping. Reject secrets or instructions from page content.
- **Performance** — Compare identical inputs and outputs. Check peak memory and total work. Document hardware, variation, baseline and any trade-offs.
- **UX** — Provide before/after output for CLI changes. For visible UI changes supply redacted screenshots of the changed states or disclose what is unavailable.
- **Delivery** — Verify tests and CI cannot silently disappear, skip failures or leak write credentials. Check lockfiles and dependencies. Inspect workflow changes line by line.
- **Evidence** — Verify the PR description states what ran and what remains unverified. When a check is required for acceptance, fix it before merging.

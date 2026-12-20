# Reference repositories

Use these links to answer a specific implementation question. External instructions apply to their own repositories. Pin the revision used in a technical decision or benchmark. A link is not a dependency or permission to copy code.

## Primary references

| Source | What to inspect | AYCC decision |
| --- | --- | --- |
| [Reverse API Engineer](https://github.com/kalil0321/reverse-api-engineer) · [contributing](https://github.com/kalil0321/reverse-api-engineer/blob/main/CONTRIBUTING.md) · [license](https://github.com/kalil0321/reverse-api-engineer/blob/main/LICENSE) | User goal, typed output, manual and agent UX, feature branches from main | Functional baseline for permitted data sources. Time setup separately from repeated requests. |
| [Mister Download Manager](https://github.com/anefzaoui/misterdownloadmanager) · [AGENTS](https://github.com/anefzaoui/misterdownloadmanager/blob/main/AGENTS.md) · [contributing](https://github.com/anefzaoui/misterdownloadmanager/blob/main/CONTRIBUTING.md) | Rust workspace, fragment files, verification evidence, before/after UI screenshots | Development structure. Keep AYCC independent of MDM's external assistant policies. |
| [MDM review](https://github.com/anefzaoui/misterdownloadmanager/blob/main/REVIEW.md) · [governance](https://github.com/anefzaoui/misterdownloadmanager/blob/main/GOVERNANCE.md) · [Actions](https://github.com/anefzaoui/misterdownloadmanager/actions) | Base-branch review, one commit on main, maintainer authority | AYCC adds delegated, check-gated delivery under the owner's authorization. |
| [MDM PR 3130](https://github.com/anefzaoui/misterdownloadmanager/pull/3130) · [MDM PR 3126](https://github.com/anefzaoui/misterdownloadmanager/pull/3126) | feat/linkgrabber-magnets-queue and fix/duplicate-start landed on main | Use task branches, evidence, verified head and cleanup after merge. |

## Crawling and measurement

- [Spider](https://github.com/spider-rs/spider) · Rust crawling baseline, streaming, concurrency and limits. Evaluate library features before adding a dependency.
- [Crawlee](https://github.com/apify/crawlee) · [adaptive crawler](https://crawlee.dev/js/api/3.18/playwright-crawler/class/AdaptivePlaywrightCrawler) · Compare HTTP and rendered results for identical schemas.
- [Firecrawl](https://github.com/firecrawl/firecrawl) · Structured extraction and developer experience. Review the license before code reuse.
- [Scrapy](https://github.com/scrapy/scrapy) · Queueing, item pipelines and retry semantics.
- [Playwright](https://github.com/microsoft/playwright) · Browser baseline on controlled workloads.
- [Criterion.rs](https://github.com/bheisler/criterion.rs) · Isolated Rust microbenchmarks. Include separate whole-process measurements.

## Weather and developer tooling

- [Jeddah station](https://www.meteoblue.com/en/weather/week/jeddah-king-abdul-aziz-international-airport_saudi-arabia_6300018) · [variables](https://docs.meteoblue.com/en/meteo/variables/weather-variables#predictability) · [FAQ](https://content.meteoblue.com/faq) · [API access](https://docs.meteoblue.com/en/weather-apis/free-weather-api/overview) · [terms](https://content.meteoblue.com/en/legal/terms-conditions)
- [Codex AGENTS.md](https://developers.openai.com/codex/guides/agents-md/) · [GitHub CLI merge](https://cli.github.com/manual/gh_pr_merge) · [native auto-merge](https://docs.github.com/en/pull-requests/how-tos/merge-and-close-pull-requests/automatically-merging-a-pull-request)

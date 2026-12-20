# Contributing

Start from a clean clone of the owner's AYCC repository. Read [AGENTS.md](AGENTS.md), [REVIEW.md](REVIEW.md) and [GitHub setup](docs/GITHUB.md). A roadmap ID or an existing issue provides the acceptance criteria. For an unrelated proposal describe the need before adding a new dependency.

## Contributor loop

1. Run `python tools/dev/flow.py start feat/typed-records` for P02, or use the matching branch from the roadmap. One owner per active branch.
2. Write a failing test or define the observable behavior. Implement the change, reproduce the original scenario and verify related error paths. Update the roadmap and any user-facing documentation.
3. Run `python tools/dev/verify.py`. Review `git diff origin/main` and check untracked files with `git status --short`. Compare changed review rules to origin/main.
4. Copy .github/PULL_REQUEST_TEMPLATE.md to .aycc/pr.md and fill each section. Use actual test results. Link the issue when one exists. Never commit .aycc/pr.md.
5. Stage the intended files by name. Inspect the staged diff for unrelated edits, secrets and public evidence. Run `python tools/dev/flow.py ship "feat(core): define typed records"` for this example. Use a title matching the real work.
6. Fix review or CI findings on the same branch. Keep the PR body current. After a verified merge, start the next branch from the updated base.

For a review-only request use a draft or report locally as requested. Outside contributors can push their own fork and open a PR manually. The delivery helper is for the owner's same-repository branches.

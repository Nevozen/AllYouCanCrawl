# Branch and delivery workflow

## One-time setup

Use a trusted local clone with one GitHub.com origin for both fetch and push. Start with an existing main branch and Git identity. Install Git, GitHub CLI, Python 3.10+ and Rust stable with rustfmt and Clippy. Authenticate gh through the normal login flow. Verify `git remote -v`, `gh auth status` and `gh repo view` privately. Never paste credentials into a prompt.

CI prepares the toolchain and runs `cargo fetch --locked` before offline verification. Run the same fetch locally after cloning or changing dependencies. Clippy and tests use `--frozen`: missing dependencies or a stale lockfile fail the check instead of fetching or rewriting the lockfile.

The helper accepts an origin named AllYouCanCrawl (case insensitive). For a different owner-approved repo name set `git config --local aycc.repository OWNER/REPO` after checking the destination. To pin the owner explicitly use this setting even for the default name. Never point it to a reference project.

On GitHub enable Actions and squash merging. After the first successful run, protect main with a pull request requirement, the required **aycc-verify** job from GitHub Actions and up-to-date branches when available. Block force pushes and branch deletion on main. Choose the actual reviewer policy. A solo workflow can use zero required approvals if the owner permits it. Preserve existing requirements. Enable automatic deletion of merged head branches for cleanup.

## Who does what

Codex starts a branch, implements the task, reviews and stages explicit paths and runs the helper. GitHub Actions performs read-only checks on PRs and main. The local helper waits for a successful exact-head check and a clean merge state, then calls `gh pr merge --squash --match-head-commit`. This keeps the write credential on the developer machine. GitHub's native auto-merge switch is optional for this synchronous flow.

The helper runs from the root, uses the authenticated account's own same-repo PR and waits up to 30 minutes. It never grants approval, uses --admin, deletes branches or pushes main. It refreshes local main by fast-forward after verifying the merge SHA on origin/main. An active session is needed. A stopped session can resume. Custom merge queues may require a repository-specific integration. If GitHub queues the commit, wait for the queue and verify the final SHA.

`start` creates a local `.aycc/pr.md` from the PR template and archives any previous body in the same ignored directory. Fill all four sections, then include the `Verified:` and `Not verified:` lines. The helper rejects placeholders, empty sections and missing evidence before it commits.

## Example

```sh
python tools/dev/flow.py start feat/typed-records
# Implement P02. Update the roadmap. Fill the generated template in .aycc/pr.md.
python tools/dev/verify.py
git status --short
# Stage the reviewed files explicitly using git add -- followed by the file paths.
git diff --cached --check
git diff --cached
python tools/dev/flow.py ship "feat(core): define typed records"
```

## Recovery

- Red check or test failure — fix the cause, update evidence, stage only the fix and rerun ship on the same branch. Keep the original PR title as the final squash subject. A clean retry can reuse an existing commit.
- Pending review or timeout — after approval run `python tools/dev/flow.py finish` on the same local feature branch. If the original PR is already merged it verifies the SHA without another push.
- Behind main — fetch and inspect the changes. Merge origin/main into the task branch without rewriting history, resolve conflicts and retest. Repeat ship after reviewing the result. Do not resolve an ambiguous conflict by discarding either side.
- Unexpected head, draft, unrelated branch, closed PR, required changes or missing check — inspect the PR and fix the actual cause. If GitHub accepted a merge while the network failed, check the PR state before retrying.
- No GitHub authentication or access — local checks remain available. Report what remains unpushed. Do not create a replacement repository or request extra privileges silently.
- For a new clone with no local main, create a local tracking branch for origin/main. A worktree that owns main elsewhere may need its own fast-forward.

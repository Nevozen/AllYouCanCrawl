"""Developer-side GitHub delivery for owner-authorized AYCC tasks."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
KINDS = r"(feat|fix|perf|test|docs|refactor|chore|ci)"
FIELDS = ("number,url,state,isDraft,author,isCrossRepository,baseRefName,headRefName,"
          "headRefOid,mergeStateStatus,reviewDecision,statusCheckRollup,mergeCommit")
CHECK = "aycc-verify"


def require(ok, reason):
    if not ok:
        raise SystemExit(reason)


def run(*args, read=True):
    p = subprocess.run(args, text=True, encoding="utf-8", check=True,
                       stdout=subprocess.PIPE if read else None)
    return p.stdout.strip() if read else ""


def git(*args):
    return run("git", *args)


def branch_ok(name):
    return bool(re.fullmatch(KINDS + r"/[a-z0-9]+(?:-[a-z0-9]+)*", name))


def repository(url, pin):
    match = re.fullmatch(r"(?:https://github\.com/|git@github\.com:|ssh://git@github\.com/)"
                         r"([A-Za-z0-9-]+/[A-Za-z0-9_.-]+?)(?:\.git)?", url)
    require(match, "Expected one GitHub.com origin without embedded credentials.")
    name = match.group(1)
    require(name.lower() == pin.lower() if pin else
            name.split("/")[1].lower() == "allyoucancrawl",
            "Unexpected repository. Check docs/GITHUB.md and origin.")
    return name


def pr_ready(info, branch, sha, login):
    require(info["baseRefName"] == "main" and info["headRefName"] == branch
            and not info["isCrossRepository"] and info["headRefOid"] == sha
            and info["author"]["login"].lower() == login.lower(),
            "Wrong PR owner, repository, branch, base or head SHA.")
    if info["state"] == "MERGED":
        return "merged"
    require(info["state"] == "OPEN" and not info["isDraft"], "PR is closed or draft.")
    decision = info.get("reviewDecision")
    require(decision != "CHANGES_REQUESTED", "Changes requested. Review the feedback.")
    state = info["mergeStateStatus"]
    require(state not in ("DIRTY", "BEHIND"), "Resolve conflicts or update from main.")
    ok = False
    for check in info.get("statusCheckRollup") or []:
        name = check.get("name") or check.get("context")
        if check.get("status") and check["status"] != "COMPLETED":
            return "wait"
        result = check.get("conclusion") or check.get("state")
        if result in ("PENDING", "EXPECTED", None):
            return "wait"
        require(result in ("SUCCESS", "NEUTRAL", "SKIPPED"), f"Unsuccessful check: {name}")
        if name == CHECK:
            require(result == "SUCCESS" and check.get("workflowName") == "AYCC CI",
                    "Expected success from the AYCC CI verification job.")
            ok = True
    return "ready" if ok and state == "CLEAN" and decision in (None, "", "APPROVED") else "wait"


def validate_body(body):
    content = re.sub(r"^(?:Verified|Not verified):.*$", "", body, flags=re.M)
    sections = re.split(r"^## (.+)$", content, flags=re.M)
    fields = dict(zip(sections[1::2], sections[2::2]))
    for part in ("Summary", "Scope", "Evidence", "Risks and rollback"):
        require(fields.get(part, "").strip(), f"Missing or empty ## {part}")
    for tag in ("Verified", "Not verified"):
        require(re.search(r"^" + tag + r":[ \t]*\S.+$", body, re.M), f"Missing {tag} evidence")
    require(not re.search(r"<[^>\n]+>", body), "Fill the PR template before publishing.")


def clean():
    require(not git("status", "--porcelain"), "Worktree must be clean. Preserve other edits.")


def deliver(args):
    os.chdir(ROOT)
    require(Path(git("rev-parse", "--show-toplevel")).resolve() == ROOT, "Use the repo root.")
    pin = git("config", "--local", "--get", "aycc.repository") \
        if "aycc.repository" in git("config", "--local", "--name-only", "--list").splitlines() else ""
    repo = repository(git("remote", "get-url", "--all", "origin"), pin)
    require(repository(git("remote", "get-url", "--push", "--all", "origin"), pin) == repo,
            "Fetch and push targets differ.")
    git("fetch", "origin", "refs/heads/main:refs/remotes/origin/main")
    if args.cmd == "start":
        clean()
        require(branch_ok(args.branch), "Use a task branch such as feat/typed-records.")
        require(not git("ls-remote", "--heads", "origin", "refs/heads/" + args.branch),
                "Remote branch exists. Inspect it or use a new slug.")
        git("switch", "--no-track", "-c", args.branch, "origin/main")
        Path(".aycc").mkdir(exist_ok=True)
        body = Path(".aycc/pr.md")
        if body.exists():
            body.rename(body.with_name(f"pr-{time.time_ns()}.md"))
        body.write_bytes(Path(".github/PULL_REQUEST_TEMPLATE.md").read_bytes())
        print("Started", args.branch, "from", git("rev-parse", "origin/main"))
        return

    branch = git("branch", "--show-current")
    require(branch_ok(branch), "Refusing to publish a non-task branch.")
    login = run("gh", "api", "--hostname", "github.com", "user", "--jq", ".login")
    def pr(*parts):
        return run("gh", "pr", *parts, "--repo", "github.com/" + repo)

    if args.cmd == "ship":
        title = args.title
        require(re.fullmatch(KINDS + r"(\([a-z0-9-]+\))?: [^\r\n]{4,100}", title),
                "Use a conventional commit title.")
        body = Path(".aycc/pr.md")
        validate_body(body.read_text(encoding="utf-8-sig"))
        require(not git("diff", "--name-only") and
                not git("ls-files", "--others", "--exclude-standard"),
                "Review unstaged or untracked files separately.")
        git("merge-base", "--is-ancestor", "origin/main", "HEAD")
        git("diff", "--cached", "--check")
        staged = git("diff", "--cached", "--name-only")
        run(sys.executable, "tools/dev/verify.py", read=False)
        if staged:
            run("git", "commit", "-m", title, read=False)
        clean()
        require(git("diff", "--name-only", "origin/main...HEAD"), "No task changes.")
        paths = git("diff", "--name-only", "--diff-filter=ACMRT", "origin/main...HEAD")
        for path in paths.splitlines():
            require(not re.search(r"(^|/)(\.aycc/|\.env($|\.)|[^/]+\.(har|pem|key)$)", path, re.I)
                    or path.endswith(".env.example"), "Sensitive file in branch.")
        git("diff", "--check", "origin/main...HEAD")
    clean()
    sha = git("rev-parse", "HEAD")
    found = json.loads(pr("list", "--head", branch, "--base", "main", "--state", "all",
                          "--limit", "20", "--json", FIELDS))
    matches = [p for p in found if not p["isCrossRepository"] and p["headRefName"] == branch]
    require(len(matches) <= 1, "Ambiguous branch history. Inspect the PRs.")
    if matches:
        old = matches[0]
        require(old["author"]["login"].lower() == login.lower(), "PR belongs to another author.")
        if args.cmd == "ship":
            require(old["state"] == "OPEN" and not old["isDraft"], "Use finish or a new branch.")
            git("merge-base", "--is-ancestor", old["headRefOid"], sha)
        number = str(old["number"])
    if args.cmd == "ship":
        remote = git("ls-remote", "--heads", "origin", "refs/heads/" + branch)
        if remote:
            require(matches or remote.split()[0] == sha,
                    "Unexpected existing remote branch. Inspect before publishing.")
            git("merge-base", "--is-ancestor", remote.split()[0], sha)
        run("git", "push", "--set-upstream", "origin", "HEAD:refs/heads/" + branch, read=False)
        if matches:
            pr("edit", number, "--body-file", str(body))
        else:
            url = pr("create", "--base", "main", "--head", branch, "--title", title,
                     "--body-file", str(body))
            number = url.strip().splitlines()[-1].rstrip("/").split("/")[-1]
    else:
        require(matches, "No existing same-repo PR found.")
    require(number.isdigit(), "Inspect the PR URL and rerun finish.")
    print(f"https://github.com/{repo}/pull/{number}  head {sha}", flush=True)
    requested = False
    deadline = time.monotonic() + 1800
    while time.monotonic() < deadline:
        info = json.loads(pr("view", number, "--json", FIELDS))
        if requested and info["state"] == "OPEN":
            require(info["headRefOid"] == sha, "Head changed while waiting for merge.")
            time.sleep(15)
            continue
        result = pr_ready(info, branch, sha, login)
        if result == "merged":
            merge = info["mergeCommit"]["oid"]
            git("fetch", "origin", "refs/heads/main:refs/remotes/origin/main")
            git("merge-base", "--is-ancestor", merge, "origin/main")
            print("Verified on origin/main:", merge, flush=True)
            clean()
            require(git("branch", "--show-current") == branch and git("rev-parse", "HEAD") == sha,
                    "Local checkout changed. Sync main separately.")
            git("switch", "main")
            git("merge", "--ff-only", "origin/main")
            return
        if result == "ready":
            clean()
            require(git("rev-parse", "HEAD") == sha and git("branch", "--show-current") == branch,
                    "Local checkout changed. Review it again.")
            pr("merge", number, "--squash", "--match-head-commit", sha)
            requested = True
            print("Merge requested. Waiting for confirmation.", flush=True)
        time.sleep(15)
    raise SystemExit("Merge unconfirmed. Check CI, required reviews and queue, then rerun finish.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="cmd", required=True)
    commands.add_parser("start").add_argument("branch")
    commands.add_parser("ship").add_argument("title")
    commands.add_parser("finish")
    try:
        deliver(parser.parse_args())
    except (OSError, subprocess.CalledProcessError, ValueError, KeyError) as error:
        sys.exit(f"Delivery interrupted. Inspect repository and PR state. {error}")

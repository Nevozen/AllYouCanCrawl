"""Offline project checks, with Cargo gates once the workspace exists."""
import csv
import os
from pathlib import Path
import re
import subprocess
import unittest

ROOT = Path(__file__).resolve().parents[2]


def check(condition, message):
    if not condition:
        raise SystemExit(message)


def main():
    os.chdir(ROOT)
    for name in ("AGENTS.md", "README.md", "CONTRIBUTING.md", "CONVENTIONS.md",
                 "PRODUCT.md", "DESIGN.md", "ROADMAP.md", "REVIEW.md", "SECURITY.md",
                 "GOVERNANCE.md", "RELEASING.md", "CHANGELOG.md", "ATTRIBUTION.md",
                 "START-HERE.md", "changes/README.md", "docs/GITHUB.md", "docs/JEDDAH.md",
                 "docs/BENCHMARKS.md", "docs/REFERENCES.md", ".gitattributes", ".gitignore",
                 ".github/workflows/ci.yml", ".github/PULL_REQUEST_TEMPLATE.md",
                 ".github/ISSUE_TEMPLATE/bug.md", ".github/ISSUE_TEMPLATE/feature.md",
                 "tools/dev/flow.py", "tools/ci/test_delivery.py"):
        check(Path(name).is_file() and Path(name).stat().st_size, f"Missing or empty {name}")
    docs = list(Path(".").glob("*.md"))
    for sub in ("docs", "changes", ".github"):
        docs.extend(Path(sub).rglob("*.md"))
    for path in docs:
        for target in re.findall(r"\]\(([^)\s]+)\)", path.read_text(encoding="utf-8")):
            if target.startswith(("https://", "http://", "#", "mailto:")):
                continue
            dest = (path.parent / target.split("#")[0]).resolve()
            check(dest.is_relative_to(ROOT) and dest.exists(), f"{path} broken link {target}")
    with open("tests/fixtures/jeddah/expected.csv", encoding="utf-8", newline="") as f:
        reader = csv.reader(f)
        check(next(reader, []) == ["date", "high_c", "low_c", "predictability_icons"],
              "Unexpected fixture columns")
        rows = list(reader)
    expected = [(31,24,4),(31,25,4),(33,24,4),(32,23,4),(32,21,4),(31,21,4),(30,21,3)]
    check(rows == [[f"2026-12-{20+i}", *map(str, values)]
                   for i, values in enumerate(expected)], "Jeddah oracle changed")
    suite = unittest.defaultTestLoader.discover("tools/ci")
    check(suite.countTestCases(), "No repository tests discovered")
    check(unittest.TextTestRunner().run(suite).wasSuccessful(), "Repository tests failed")
    print(f"Checked {len(docs)} documents and 7 historical records.", flush=True)
    if not Path("Cargo.toml").is_file():
        check(not Path("Cargo.lock").exists() and not list(Path("crates").rglob("*.rs"))
              and not list(Path("src").rglob("*.rs")), "Root Cargo.toml is missing")
        print("Documentation bootstrap only. No Rust workspace to test.")
        return
    check(Path("Cargo.lock").is_file(), "Generate and commit Cargo.lock first")
    for args in (["fmt", "--all", "--", "--check"],
                 ["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"],
                 ["test", "--workspace", "--locked"]):
        subprocess.run(["cargo", *args], check=True)


if __name__ == "__main__":
    main()

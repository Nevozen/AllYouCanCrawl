"""Exercise a built AYCC dashboard with optional local Playwright, never a live source."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[2]


def check(browser, base, screenshots):
    errors = []
    requests = []
    page = browser.new_page(viewport={"width": 1440, "height": 960})
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda req: requests.append(req.url))
    page.goto(base)
    expect(page.locator("#state")).to_have_text("Complete")
    expect(page.locator("#records")).to_have_text("8")
    expect(page.locator("#requests")).to_have_text("0")
    page.evaluate("document.fonts.ready")
    for width, height in [(1440, 960), (960, 850), (390, 844), (320, 740)]:
        page.set_viewport_size({"width": width, "height": height})
        assert page.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
        if screenshots and width in (1440, 390):
            page.screenshot(path=screenshots / f"workspace-{width}.png", full_page=True)
    page.locator('[data-source="live"]').click()
    expect(page.locator("#run")).to_be_disabled()
    page.locator('[data-source="file"]').click()
    page.locator("#file-input").set_input_files(ROOT / "tests/fixtures/web/shop.html")
    page.select_option("#method", "fields")
    page.fill("#query", "name,price")
    page.click("#run")
    expect(page.locator("#records")).to_have_text("2")
    expect(page.locator("#content")).to_contain_text("Kopi Susu")
    page.set_viewport_size({"width": 1280, "height": 840})
    page.fill("#filter input", "melati")
    expect(page.locator("tr.record")).to_have_count(1)
    page.click("tr.record")
    expect(page.locator("dialog")).to_contain_text("Teh Melati")
    page.keyboard.press("Escape")
    page.click('[data-view="schema"]')
    expect(page.locator("#content")).to_contain_text("Missing")
    page.click('[data-view="json"]')
    expect(page.locator("#content")).to_contain_text('"source_mode": "imported"')
    with page.expect_download() as download:
        page.click("#download")
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "report.json"
        download.value.save_as(path)
        data = json.loads(path.read_text(encoding="utf-8"))
        assert data["pages"][0]["records"][1] == {"name": "Teh Melati", "price": "12000"}
    page.fill("#query", "name,missing_field")
    page.click("#run")
    expect(page.locator("#state")).to_have_text("Failed")
    expect(page.locator("#views")).to_be_hidden()
    expect(page.locator("#download")).to_be_disabled()
    if screenshots:
        page.screenshot(path=screenshots / "missing-field.png", full_page=True)
    page.click("#history")
    page.click(".history-row")
    expect(page.locator("#records")).to_have_text("2")
    page.select_option("#method", "auto")
    raw = json.dumps([{"name": "<img src=/never>", "id": i} for i in range(11)])
    page.locator("#file-input").set_input_files(
        {"name": "rows.json", "mimeType": "application/json", "buffer": raw.encode()}
    )
    page.click("#run")
    expect(page.locator("#records")).to_have_text("11")
    expect(page.locator("#content img")).to_have_count(0)
    page.click("#next")
    expect(page.locator("tr.record")).to_have_count(3)
    page.click(".reset")
    page.select_option("#method", "prompt")
    page.fill("#query", "Ambil nama dan harga")
    page.keyboard.press("Control+Enter")
    expect(page.locator("#records")).to_have_text("8")
    expect(page.locator("#content")).not_to_contain_text("category")
    assert not errors, errors
    assert all(url.startswith(base + "/") and not url.endswith("/never") for url in requests)
    page.close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--screenshots", type=Path)
    args = parser.parse_args()
    if args.screenshots:
        args.screenshots.mkdir(parents=True, exist_ok=True)
    with subprocess.Popen(
        [args.binary.resolve(), "serve", "--offline", "--port", "0"], stderr=subprocess.PIPE, text=True
    ) as server:
        try:
            base = server.stderr.readline().strip().split()[-1]
            assert base.startswith("http://127.0.0.1:")
            with sync_playwright() as driver:
                browser = driver.chromium.launch(chromium_sandbox=True)
                check(browser, base, args.screenshots)
                browser.close()
        finally:
            server.terminate()
    print("Dashboard passed: loopback only, desktop/mobile, imports, views, download, errors and history.")


if __name__ == "__main__":
    main()

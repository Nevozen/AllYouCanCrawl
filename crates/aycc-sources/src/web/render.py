"""Optional single-document Chromium worker. All input and output use pipes."""
import json
import sys

from playwright.sync_api import sync_playwright

ORIGIN = "https://render.invalid/"
POLICY = ("sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; "
          "base-uri 'none'; form-action 'none'; frame-src 'none'; worker-src 'none'")


def render(job):
    with sync_playwright() as driver:
        browser = driver.chromium.launch(
            headless=True, chromium_sandbox=True, timeout=job["timeout"],
            args=["--disable-background-networking", "--disable-extensions",
                  "--force-webrtc-ip-handling-policy=disable_non_proxied_udp"],
        )
        try:
            # The sandbox gives the document an opaque origin. Playwright's
            # service worker shim itself throws on that origin; CSP forbids workers.
            context = browser.new_context(offline=True, accept_downloads=False, permissions=[])
            page = context.new_page()
            page.set_default_timeout(job["timeout"])
            served = False
            failed = False

            def script_error(_):
                nonlocal failed
                failed = True

            def route(request):
                nonlocal served
                if not served and request.request.url == ORIGIN and request.request.is_navigation_request():
                    served = True
                    request.fulfill(body=job["html"], content_type="text/html; charset=utf-8",
                                    headers={"Content-Security-Policy": POLICY})
                else:
                    request.abort()

            context.route("**/*", route)
            page.on("pageerror", script_error)
            page.goto(ORIGIN, wait_until="domcontentloaded")
            if job["wait"]:
                page.locator("css=" + job["wait"]).first.wait_for(state="attached")
            if (failed or not served or page.url != ORIGIN or len(context.pages) != 1
                    or page.locator("script[src]").count()):
                raise ValueError("unsupported document")
            result = page.content().encode("utf-8")
            if len(result) > job["limit"]:
                sys.exit(3)
            return result
        finally:
            browser.close()


if __name__ == "__main__":
    try:
        sys.stdout.buffer.write(render(json.load(sys.stdin.buffer)))
    except Exception:
        sys.exit(1)

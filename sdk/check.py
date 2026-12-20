"""Check both local SDKs against the same CLI replay without network access."""
import json
from pathlib import Path
import subprocess
import sys

from aycc import CrawlError, crawl

ROOT = Path(__file__).resolve().parents[1]
MENU = ROOT / "tests/fixtures/web/menu.json"
URL = "https://store.example/"
PROMPT = "Ambil nama produk, harga dan stok"


def check(binary):
    cli = subprocess.check_output(
        [binary, "crawl", URL, "--input", MENU, "--prompt", PROMPT], timeout=15
    )
    expected = json.loads(cli)
    with subprocess.Popen(
        [binary, "serve", "--offline", "--port", "0"], stderr=subprocess.PIPE, text=True
    ) as server:
        try:
            port = int(server.stderr.readline().strip().rsplit(":", 1)[1])
            job = {"document": {"media_type": "application/json",
                                "body": MENU.read_text(encoding="utf-8")}, "prompt": PROMPT}
            python_result = crawl(URL, port=port, **job)
            javascript = subprocess.check_output(
                ["node", "--input-type=module", "-e", """
import { crawl, CrawlError } from './sdk/aycc.mjs';
import { readFileSync } from 'node:fs';
const { url, job, port } = JSON.parse(readFileSync(0, 'utf8'));
const report = await crawl(url, job, port);
try {
  await crawl(url, {}, port);
  throw new Error("accepted live request");
} catch (error) {
  if (!(error instanceof CrawlError) || error.status !== 403) throw error;
}
console.log(JSON.stringify(report));
"""], cwd=ROOT, input=json.dumps({"url": URL, "job": job, "port": port}).encode(), timeout=15
            )
            if python_result != expected or json.loads(javascript) != expected:
                raise ValueError("SDK report differs from CLI")
            try:
                crawl(URL, port=port)
            except CrawlError as error:
                if error.status != 403:
                    raise
            else:
                raise ValueError("accepted live request")
        finally:
            server.terminate()
    print("Python and JavaScript match the CLI; both reject live jobs in offline mode.")


if __name__ == "__main__":
    check(sys.argv[1])

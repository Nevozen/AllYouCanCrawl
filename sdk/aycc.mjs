// Node 18+ or a browser page served by the same AYCC instance.
export class CrawlError extends Error {
  constructor(status, payload) {
    super(payload.error ?? "AYCC request failed");
    this.name = "CrawlError";
    this.status = status;
    this.requests = payload.requests ?? 0;
    this.bytes = payload.bytes ?? 0;
  }
}

export async function crawl(url, options = {}, port = 8787) {
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    throw new RangeError("invalid local port");
  }
  const response = await fetch(`http://127.0.0.1:${port}/v1/crawl`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ ...options, url }),
    credentials: "omit",
    redirect: "error",
    signal: AbortSignal.timeout(315000),
  });
  const data = await response.json();
  if (!response.ok) throw new CrawlError(response.status, data);
  return data;
}

"""Standard-library client for the local AllYouCanCrawl API."""
import json
from http.client import HTTPConnection


class CrawlError(Exception):
    def __init__(self, status, payload):
        super().__init__(payload.get("error", "AYCC request failed"))
        self.status = status
        self.requests = payload.get("requests", 0)
        self.bytes = payload.get("bytes", 0)


def crawl(url: str, *, port: int = 8787, **options) -> dict:
    """Submit one job. Pass document={media_type: ..., body: ...} for offline replay."""
    if type(port) is not int or not 1 <= port <= 65535:
        raise ValueError("invalid local port")
    payload = json.dumps({"url": url, **options}, ensure_ascii=False, allow_nan=False).encode()
    connection = HTTPConnection("127.0.0.1", port, timeout=315)
    try:
        connection.request("POST", "/v1/crawl", payload, {"Content-Type": "application/json"})
        response = connection.getresponse()
        data = json.load(response)
        if response.status != 200:
            raise CrawlError(response.status, data)
        return data
    finally:
        connection.close()

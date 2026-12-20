# 0010: A loopback adapter, not a hosted service

Bind one local HTTP/1 listener to IPv4 `127.0.0.1`. Accept only the listener authority and matching browser origins. Do not enable CORS, load files or pass request data to a shell. Non-browser clients may omit Origin. This service does not authenticate local processes: use a trusted, single-user host, never expose the port through a shared proxy or tunnel. Use `--offline` for fixture work.

Axum handles framing. A non-queued permit covers the upload and the blocking worker; the worker keeps it until completion even if the client disconnects. JSON uploads have a 5 MiB envelope limit and ten-second body deadline. Source and job budgets are independent. A worker uses the same typed job builder, authorized client and replay path as `aycc crawl`. No HTTP error includes the request body, selectors or full URL. The server does not store job history.

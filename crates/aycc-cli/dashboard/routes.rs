use axum::http::header;
use axum::response::Html;
use axum::routing::get;

use super::{App, Router};

const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

pub(super) fn routes() -> Router<App> {
    let mut router = Router::new().route(
        "/",
        get(async || {
            (
                [
                    (header::CONTENT_SECURITY_POLICY, POLICY),
                    (header::REFERRER_POLICY, "no-referrer"),
                ],
                Html(include_str!("index.html")),
            )
        }),
    );
    for (route, mime, bytes) in [
        ("/app.css", "text/css", &include_bytes!("app.css")[..]),
        ("/app.mjs", "text/javascript", include_bytes!("app.mjs")),
        (
            "/aycc.mjs",
            "text/javascript",
            include_bytes!("../../../sdk/aycc.mjs"),
        ),
        ("/mark.svg", "image/svg+xml", include_bytes!("mark.svg")),
        (
            "/dm-sans.woff2",
            "font/woff2",
            include_bytes!("dm-sans.woff2"),
        ),
        ("/OFL.txt", "text/plain", include_bytes!("OFL.txt")),
    ] {
        router = router.route(
            route,
            get(async move || ([(header::CONTENT_TYPE, mime)], bytes)),
        );
    }
    router
}

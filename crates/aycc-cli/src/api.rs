use std::env;
use std::io;
use std::net::Ipv4Addr;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, FromRequest, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use aycc_sources::web;
use clap::{Parser, error::ErrorKind};
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

use crate::crawl::Job;

#[path = "../dashboard/routes.rs"]
mod dashboard;

#[derive(Parser)]
#[command(
    bin_name = "aycc serve",
    about = "Serve the AYCC dashboard and API on IPv4 loopback only"
)]
struct Args {
    /// Local port; use 0 for an automatically assigned port
    #[arg(long, default_value_t = 8787)]
    port: u16,
    /// Accept only inline documents, never live jobs
    #[arg(long)]
    offline: bool,
}

#[derive(Clone)]
struct App {
    authority: String,
    offline: bool,
    slot: Arc<Semaphore>,
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({"error": message}))).into_response()
}

async fn local(State(app): State<App>, req: Request, next: Next) -> Response {
    let headers = req.headers();
    let origin = format!("http://{}", app.authority);
    let mut hosts = headers.get_all(header::HOST).iter();
    let allowed = hosts.next().is_some_and(|v| v == app.authority.as_str())
        && hosts.next().is_none()
        && headers
            .get_all(header::ORIGIN)
            .iter()
            .all(|v| v == origin.as_str());
    let mut response = if allowed {
        next.run(req).await
    } else {
        error(StatusCode::FORBIDDEN, "local requests only")
    };
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}

async fn health(State(app): State<App>) -> Json<serde_json::Value> {
    Json(json!({"status":"ok", "offline":app.offline, "version": aycc_core::VERSION}))
}

fn run(job: Job, offline: bool) -> Response {
    let request = match job.request() {
        Ok(request) => request,
        Err(reason) => return error(StatusCode::BAD_REQUEST, &reason.to_string()),
    };
    let result = match job.document {
        Some(input) => web::replay(&request, &input.media_type, input.body.as_bytes()),
        None if offline => return error(StatusCode::FORBIDDEN, "live jobs disabled"),
        None => web::crawl(&request),
    };
    match result {
        Ok(report) => Json(report).into_response(),
        Err(err) => (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({
            "error": err.reason.to_string(), "requests":err.usage.requests, "bytes":err.usage.bytes
        }))).into_response(),
    }
}

async fn crawl(State(app): State<App>, request: Request) -> Response {
    let Ok(permit) = app.slot.try_acquire_owned() else {
        return error(StatusCode::TOO_MANY_REQUESTS, "another job is active");
    };
    let job = match tokio::time::timeout(
        Duration::from_secs(10),
        Json::<Job>::from_request(request, &()),
    )
    .await
    {
        Err(_) => return error(StatusCode::REQUEST_TIMEOUT, "request timed out"),
        Ok(Err(e)) => return error(e.status(), "invalid JSON job or request size"),
        Ok(Ok(Json(job))) => job,
    };
    // Keep the permit in the worker: disconnecting does not cancel a blocking fetch.
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        run(job, app.offline)
    })
    .await
    .unwrap_or_else(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "job failed"))
}

async fn serve(args: Args) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, args.port)).await?;
    let state = App {
        authority: listener.local_addr()?.to_string(),
        offline: args.offline,
        slot: Arc::new(Semaphore::new(1)),
    };
    let router = dashboard::routes()
        .route("/health", get(health))
        .route("/v1/crawl", post(crawl))
        .layer(DefaultBodyLimit::max(5 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), local))
        .with_state(state.clone());
    eprintln!("AYCC listening on http://{}", state.authority);
    axum::serve(listener, router).await
}

pub fn command() -> ExitCode {
    let args = match Args::try_parse_from(env::args_os().skip(1)) {
        Ok(args) => args,
        Err(e) if e.kind() == ErrorKind::DisplayHelp => {
            return if e.print().is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
        Err(_) => {
            eprintln!("error: invalid server arguments; see aycc serve --help");
            return ExitCode::from(2);
        }
    };
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .and_then(|runtime| runtime.block_on(serve(args)));
    if result.is_err() {
        eprintln!("error: could not run the local server; check the port");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

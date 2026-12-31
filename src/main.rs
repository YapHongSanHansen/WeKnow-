use anyhow::{Context, Result, ensure};
use axum::{
    Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use leptos::prelude::*;
use leptos_axum::{LeptosRoutes, generate_route_list};
use unibridge_app::{app, server};

/// Guard: right host (local only), same-origin writes, admin password, safe headers.
async fn guard(State(port): State<u16>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let host = server::header(headers, "host").to_owned();
    let origin = server::header(headers, "origin");
    let writes = !matches!(*request.method(), Method::GET | Method::HEAD);
    // The host in front of a public demo ends HTTPS and only forwards its own addresses.
    let public = server::config().public;
    let scheme = if public { "https" } else { "http" };
    let foreign = (!origin.is_empty() && origin != format!("{scheme}://{host}"))
        || server::header(headers, "sec-fetch-site") == "cross-site";
    // Checking Host stops another website from reaching this server through DNS rebinding.
    let known = public || [format!("127.0.0.1:{port}"), format!("localhost:{port}")].contains(&host);
    if !known || (writes && foreign) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let path = request.uri().path().to_owned();
    if path == "/admin" || path.starts_with("/admin/") {
        match server::admin_allowed(headers) {
            Ok(()) => {}
            Err(StatusCode::UNAUTHORIZED) => {
                let challenge =
                    [(header::WWW_AUTHENTICATE, "Basic realm=\"UniBridge local admin\", charset=\"UTF-8\"")];
                return (StatusCode::UNAUTHORIZED, challenge).into_response();
            }
            Err(status) => {
                let help = "Administration is disabled.";
                return (status, help).into_response();
            }
        }
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    if !path.starts_with("/pkg/") && !path.starts_with("/fonts/") {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    response
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::from_filename(".env.local").ok();
    let mut args = std::env::args_os().skip(1);
    if let Some(action) = args.next() {
        ensure!(action == "import", "Usage: unibridge import <new.sqlite> (read JSON from stdin)");
        return server::migrate::import(args.next().context("Missing destination")?.into());
    }
    let config = server::start()?;

    let mut options = get_configuration(None)?.leptos_options;
    if options.output_name.is_empty() {
        options.output_name = "unibridge".into();
    }
    // Defaults for starting the program directly instead of through cargo-leptos.
    if std::env::var_os("LEPTOS_SITE_ROOT").is_none() {
        options.site_root = "target/site".into();
    }
    if std::env::var_os("LEPTOS_SITE_ADDR").is_none() {
        options.site_addr.set_port(3200);
    }
    if let Ok(port) = std::env::var("PORT") {
        options.site_addr.set_port(port.parse()?);
    }
    ensure!(config.public || options.site_addr.ip().is_loopback(), "This demo only listens on this computer");
    let listener = tokio::net::TcpListener::bind(options.site_addr).await?;
    let address = listener.local_addr()?;

    let routes = generate_route_list(app::App);
    let shell_options = options.clone();
    let router = Router::new()
        // The ambassador list moved from here to /user.
        .route("/user/find", get(|| async { Redirect::temporary("/user") }))
        .leptos_routes(&options, routes, move || app::shell(shell_options.clone()))
        .fallback(leptos_axum::file_and_error_handler(app::shell))
        .layer(DefaultBodyLimit::max(128 * 1024))
        .layer(middleware::from_fn_with_state(address.port(), guard))
        .with_state(options);
    println!("UniBridge local demo http://{address}  ({})", config.file.display());
    axum::serve(listener, router).await?;
    Ok(())
}

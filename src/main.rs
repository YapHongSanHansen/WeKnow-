mod accounts;
mod admin;
mod bookings;
mod catalog;
mod db;
mod directory;
mod migrate;
mod safety;
mod ui;
pub use catalog::*;

use anyhow::{Result, ensure};
use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, Method, StatusCode, Uri},
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
};
use maud::html;
use rusqlite::Connection;
use std::{path::PathBuf, time::Duration};

#[derive(Default, Debug)]
pub struct Fields(Vec<(String, String)>);
impl Fields {
    pub fn parse(s: &str) -> Self {
        Self(
            url::form_urlencoded::parse(s.as_bytes())
                .into_owned()
                .collect(),
        )
    }
    pub fn get(&self, k: &str) -> &str {
        self.0
            .iter()
            .find(|(key, _)| key == k)
            .map_or("", |(_, v)| v.as_str())
    }
    pub fn all(&self, k: &str) -> Vec<&str> {
        self.0
            .iter()
            .filter(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
            .collect()
    }
}
#[derive(Default)]
pub struct Ctx {
    pub student: String,
    pub provider: String,
    pub token: String,
    pub signed_role: String,
    pub zh: bool,
}
impl Ctx {
    pub fn t<'a>(&self, en: &'a str, zh: &'a str) -> &'a str {
        if self.zh { zh } else { en }
    }
}
pub fn id() -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    rand::random::<[u8; 10]>()
        .iter()
        .map(|n| CHARS[(n & 31) as usize] as char)
        .collect()
}
pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
pub fn money(p: i64) -> String {
    if p % 100 == 0 {
        format!("£{}", p / 100)
    } else {
        format!("£{}.{:02}", p / 100, p % 100)
    }
}
pub fn label(list: &[(&str, &str, &str)], id: &str, zh: bool) -> String {
    list.iter()
        .find(|row| row.0 == id)
        .map_or(id, |row| if zh { row.2 } else { row.1 })
        .to_owned()
}

#[derive(Clone)]
struct App {
    file: PathBuf,
    host: String,
    other: String,
    demo: bool,
}
fn connect(file: &PathBuf) -> Result<Connection> {
    let db = Connection::open(file)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("PRAGMA foreign_keys=ON;")?;
    Ok(db)
}
fn header<'a>(h: &'a HeaderMap, key: &str) -> &'a str {
    h.get(key).and_then(|v| v.to_str().ok()).unwrap_or("")
}
fn context(db: &Connection, h: &HeaderMap) -> Result<Ctx> {
    let cookie = |name: &str| {
        header(h, "cookie")
            .split(';')
            .filter_map(|s| s.trim().split_once('='))
            .find(|(key, _)| *key == name)
            .map_or("", |(_, v)| v)
    };
    let token = cookie("ub_session").to_owned();
    let (uid, signed_role) = accounts::session(db, &token)?.unwrap_or_default();
    let account = |role: &str, name: &str, default: &str| -> Result<String> {
        if signed_role == role {
            return Ok(uid.clone());
        }
        let selected = cookie(name);
        Ok(if ui::is_demo(selected, role)
            && db.query_row(
                "SELECT EXISTS(SELECT 1 FROM users WHERE role=? AND id=?)",
                (role, selected),
                |r| r.get(0),
            )?
        {
            selected
        } else {
            default
        }
        .to_owned())
    };
    Ok(Ctx {
        student: account("student", "ub_user", "stu-mei")?,
        provider: account("provider", "ub_provider", "prov-xinyi")?,
        signed_role,
        token,
        zh: cookie("ub_lang") == "zh",
    })
}
fn redirect(path: &str, cookie: Option<String>) -> Result<Response> {
    ensure!(
        path.starts_with('/')
            && !path.starts_with("//")
            && !path.contains(['\\', '\r', '\n'])
            && path.is_ascii(),
        "Invalid destination"
    );
    let mut r = Redirect::to(path).into_response();
    if let Some(value) = cookie {
        r.headers_mut().append("set-cookie", value.parse()?);
    }
    Ok(r)
}
fn dispatch(app: App, h: HeaderMap, uri: Uri, post: bool, body: Bytes) -> Result<Response> {
    let path = uri.path();
    if !post && matches!(path, "/language/en" | "/language/zh") {
        return redirect(
            "/",
            Some(format!("ub_lang={}; Path=/; SameSite=Lax", &path[10..])),
        );
    }
    // A separate local admin key protects imported data. The demo stays walk-through friendly.
    if path.starts_with("/admin") {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let password = std::env::var("UNIBRIDGE_ADMIN_PASSWORD").unwrap_or_default();
        if password.is_empty() && !app.demo {
            return Ok((
                StatusCode::FORBIDDEN,
                "Set UNIBRIDGE_ADMIN_PASSWORD and restart to unlock imported administration.",
            )
                .into_response());
        }
        if !password.is_empty()
            && header(&h, "authorization")
                != format!("Basic {}", STANDARD.encode(format!("admin:{password}")))
        {
            return Ok((
                StatusCode::UNAUTHORIZED,
                [(
                    "www-authenticate",
                    "Basic realm=\"UniBridge local admin\", charset=\"UTF-8\"",
                )],
            )
                .into_response());
        }
    }
    let mut db = connect(&app.file)?;
    let mut c = context(&db, &h)?;
    let query = uri.query().unwrap_or("");
    let f = Fields::parse(if post {
        std::str::from_utf8(&body)?
    } else if path == "/user/consult" {
        ""
    } else {
        query
    });
    if post && path == "/api/consult" {
        let result = safety::api(&db, serde_json::from_slice(&body)?)?;
        return Ok((
            [(
                "x-consult-source",
                result["source"].as_str().unwrap_or("library").to_owned(),
            )],
            result["answer"].as_str().unwrap_or_default().to_owned(),
        )
            .into_response());
    }
    if path.starts_with("/admin") {
        c.zh = false;
    }
    if (c.signed_role == "student" && path.starts_with("/provider"))
        || (c.signed_role == "provider"
            && (matches!(path, "/user/setup" | "/user/report")
                || path.starts_with("/user/bookings")))
    {
        return Ok((StatusCode::FORBIDDEN, "Sign out to switch roles.").into_response());
    }
    if post && path != "/user/consult" {
        let (to, cookie) = match path {
            "/language" => {
                let lang = if c.zh { "en" } else { "zh" };
                (
                    f.get("back").to_owned(),
                    Some(format!("ub_lang={lang}; Path=/; SameSite=Lax")),
                )
            }
            "/demo" => {
                ensure!(c.signed_role.is_empty(), "Sign out to switch accounts");
                let role = f.get("role");
                let chosen = f.get("chosen");
                ensure!(ui::is_demo(chosen, role), "Invalid demo account");
                let (to, key) = if role == "student" {
                    ("/user", "ub_user")
                } else {
                    ("/provider", "ub_provider")
                };
                (
                    to.to_string(),
                    Some(format!("{key}={chosen}; Path=/; HttpOnly; SameSite=Lax")),
                )
            }
            p if p.starts_with("/auth/") => accounts::action(&mut db, &c, path, &f)?,
            p if p.starts_with("/book/") => (bookings::action(&mut db, &c, path, &f)?, None),
            p if p.starts_with("/admin/") || p == "/user/report" => {
                ensure!(
                    path != "/admin/reset" || app.demo,
                    "Reset is disabled for imported data"
                );
                (admin::action(&mut db, &c, path, &f)?, None)
            }
            _ => return Ok(StatusCode::NOT_FOUND.into_response()),
        };
        return redirect(&to, cookie);
    }
    let content = match path {
        "/" => return Ok(ui::landing(&c)),
        "/user" => directory::list(&db, &c, &f)?,
        "/user/safety" | "/user/consult" => safety::page(&db, &c, path, &f)?,
        "/signin" | "/user/setup" | "/provider/setup" => accounts::page(&db, &c, path, &f)?,
        "/user/report"
        | "/admin"
        | "/admin/bookings"
        | "/admin/reports"
        | "/admin/verifications"
        | "/admin/providers" => admin::page(&db, &c, path, &f)?,
        p if p.starts_with("/user/find/") => directory::profile(&db, &c, &p[11..])?,
        p if p == "/provider"
            || p == "/user/bookings"
            || p.starts_with("/provider/bookings/")
            || p.starts_with("/user/bookings/") =>
        {
            bookings::page(&db, &c, path, &f)?
        }
        _ => return Ok(StatusCode::NOT_FOUND.into_response()),
    };
    Ok(
        Html(ui::layout(&db, &c, uri.path_and_query().unwrap().as_str(), content)?.into_string())
            .into_response(),
    )
}
async fn handler(
    State(app): State<App>,
    method: Method,
    h: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let host = header(&h, "host");
    let post = method == Method::POST;
    if (host != app.host && host != app.other)
        || (post
            && ((!header(&h, "origin").is_empty()
                && header(&h, "origin") != format!("http://{host}"))
                || header(&h, "sec-fetch-site") == "cross-site"))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let api = uri.path() == "/api/consult";
    let result = tokio::task::spawn_blocking(move || dispatch(app, h, uri, post, body)).await;
    let mut r = match result {
        Ok(Ok(response)) => response,
        Ok(Err(e)) => {
            let status = if e.to_string() == "Too many requests" {
                StatusCode::TOO_MANY_REQUESTS
            } else {
                StatusCode::BAD_REQUEST
            };
            let message = if e.is::<rusqlite::Error>() || e.is::<reqwest::Error>() {
                "This request could not be completed.".into()
            } else {
                e.to_string()
            };
            if api {
                (status, message).into_response()
            } else {
                (status,Html(html!{(maud::DOCTYPE) meta charset="utf-8"; link rel="stylesheet" href="/style.css"; main {h1 {"UniBridge"} p {(message)} a href="/user" {"Find an ambassador"} " · " a href="/signin" {"Sign in"} " · " a href="/" {"Home"}}}.into_string())).into_response()
            }
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    r.headers_mut()
        .insert("cache-control", "no-store".parse().unwrap());
    r.headers_mut()
        .insert("x-frame-options", "DENY".parse().unwrap());
    r.headers_mut()
        .insert("referrer-policy", "same-origin".parse().unwrap());
    r
}
#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::from_filename(".env.local").ok();
    let mut args = std::env::args_os().skip(1);
    if let Some(action) = args.next() {
        ensure!(
            action == "import",
            "Usage: unibridge import <new.sqlite> (read JSON from stdin)"
        );
        return migrate::import(
            args.next()
                .ok_or_else(|| anyhow::anyhow!("Missing destination"))?
                .into(),
        );
    }
    let file = std::env::var_os("UNIBRIDGE_DB")
        .map(PathBuf::from)
        .unwrap_or(".data/demo.sqlite".into());
    let demo = file == std::path::Path::new(".data/demo.sqlite");
    ensure!(
        demo || file.is_file(),
        "UNIBRIDGE_DB must point to an existing imported file"
    );
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut db = connect(&file)?;
    db.execute_batch("PRAGMA journal_mode=WAL;")?;
    db::init(&mut db)?;
    drop(db);
    let port = std::env::var("PORT")
        .unwrap_or_else(|_| "3100".into())
        .parse::<u16>()?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let host = listener.local_addr()?.to_string();
    let other = format!("localhost:{}", listener.local_addr()?.port());
    println!("UniBridge local demo http://{host}  ({})", file.display());
    let router = Router::new()
        .route(
            "/style.css",
            get(|| async {
                (
                    [("content-type", "text/css; charset=utf-8")],
                    include_str!("style.css"),
                )
            }),
        )
        .fallback(get(handler).post(handler))
        .layer(DefaultBodyLimit::max(128 * 1024))
        .with_state(App {
            file,
            host,
            other,
            demo,
        });
    axum::serve(listener, router).await?;
    Ok(())
}

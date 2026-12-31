//! Server only: request context, database access and the domain rules.
pub mod accounts;
pub mod admin;
pub mod bookings;
pub mod db;
pub mod directory;
pub mod migrate;
pub mod safety;

pub use crate::catalog::*;
use crate::model::{Lang, Loaded};
use anyhow::{Result, ensure};
use axum::http::{HeaderMap, StatusCode, request::Parts};
use leptos::prelude::*;
use rusqlite::Connection;
use std::{path::PathBuf, sync::OnceLock, time::Duration};

/// Form fields in submission order, as the domain rules read them.
#[derive(Default, Debug)]
pub struct Fields(Vec<(String, String)>);
impl Fields {
    pub fn new<'a>(pairs: impl IntoIterator<Item = (&'a str, String)>) -> Self {
        Self(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }
    #[cfg(test)]
    pub fn parse(s: &str) -> Self {
        Self(url::form_urlencoded::parse(s.as_bytes()).into_owned().collect())
    }
    pub fn push(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.0.push((key.into(), value.into()));
    }
    pub fn get(&self, k: &str) -> &str {
        self.0.iter().find(|(key, _)| key == k).map_or("", |(_, v)| v.as_str())
    }
    pub fn all(&self, k: &str) -> Vec<&str> {
        self.0.iter().filter(|(key, _)| key == k).map(|(_, v)| v.as_str()).collect()
    }
}

/// Who is asking, and in which language.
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
    pub fn lang(&self) -> Lang {
        if self.zh { Lang::Zh } else { Lang::En }
    }
    /// A signed-in person can only use the area of their own role.
    pub fn only(&self, role: &str) -> Result<()> {
        if self.signed_role.is_empty() || self.signed_role == role {
            return Ok(());
        }
        Err(Refused(StatusCode::FORBIDDEN, self.t("Sign out to switch roles.", "请先退出登录再切换身份。").into())
            .into())
    }
}

/// An error that also decides the page's HTTP status.
#[derive(Debug)]
pub struct Refused(pub StatusCode, pub String);
impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}
impl std::error::Error for Refused {}
pub fn missing(message: &str) -> anyhow::Error {
    Refused(StatusCode::NOT_FOUND, message.into()).into()
}

pub fn id() -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    rand::random::<[u8; 10]>().iter().map(|n| CHARS[(n & 31) as usize] as char).collect()
}
pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

pub struct Config {
    pub file: PathBuf,
    /// The bundled demo database, as opposed to imported pilot data.
    pub demo: bool,
    pub admin_password: String,
    /// The demo is served on the internet: see UNIBRIDGE_PUBLIC_DEMO in the README.
    pub public: bool,
}
static CONFIG: OnceLock<Config> = OnceLock::new();
pub fn config() -> &'static Config {
    CONFIG.get().expect("server is configured at startup")
}

/// Whether this is the demo on the internet. Unit tests run without a configuration.
pub fn public() -> bool {
    CONFIG.get().is_some_and(|c| c.public)
}

/// Reads the environment, opens the database and seeds the demo on first run.
pub fn start() -> Result<&'static Config> {
    let file = std::env::var_os("UNIBRIDGE_DB").map(PathBuf::from).unwrap_or(".data/demo.sqlite".into());
    let demo = file == std::path::Path::new(".data/demo.sqlite");
    ensure!(demo || file.is_file(), "UNIBRIDGE_DB must point to an existing imported file");
    let admin_password = std::env::var("UNIBRIDGE_ADMIN_PASSWORD").unwrap_or_default();
    let public = std::env::var("UNIBRIDGE_PUBLIC_DEMO").as_deref() == Ok("1");
    ensure!(!public || demo, "UNIBRIDGE_PUBLIC_DEMO only serves the demo database, never imported data");
    ensure!(
        !public || admin_password.is_empty() || admin_password.len() >= 16,
        "UNIBRIDGE_PUBLIC_DEMO needs an UNIBRIDGE_ADMIN_PASSWORD of at least 16 characters"
    );
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut db = connect(&file)?;
    db.execute_batch("PRAGMA journal_mode=WAL;")?;
    db::init(&mut db)?;
    Ok(CONFIG.get_or_init(|| Config { file, demo, admin_password, public }))
}
fn connect(file: &PathBuf) -> Result<Connection> {
    let db = Connection::open(file)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("PRAGMA foreign_keys=ON;")?;
    Ok(db)
}

pub fn header<'a>(h: &'a HeaderMap, key: &str) -> &'a str {
    h.get(key).and_then(|v| v.to_str().ok()).unwrap_or("")
}

/// Only a local demo can use admin without a password.
pub fn admin_allowed(h: &HeaderMap) -> std::result::Result<(), StatusCode> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use subtle::ConstantTimeEq;
    let password = &config().admin_password;
    if password.is_empty() {
        return if config().demo && !public() { Ok(()) } else { Err(StatusCode::FORBIDDEN) };
    }
    let expected = format!("Basic {}", STANDARD.encode(format!("admin:{password}")));
    if bool::from(header(h, "authorization").as_bytes().ct_eq(expected.as_bytes())) {
        Ok(())
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

pub fn is_demo(uid: &str, role: &str) -> bool {
    match role {
        "student" => ["stu-mei", "stu-tong", "stu-jing", "stu-hao", "stu-yu", "stu-new"].contains(&uid),
        "provider" => [
            "prov-xinyi",
            "prov-jiahao",
            "prov-yutong",
            "prov-lei",
            "prov-weiling",
            "prov-zixuan",
            "prov-ruoxi",
            "prov-emma",
            "prov-yang",
            "prov-new",
        ]
        .contains(&uid),
        _ => false,
    }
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
        let exists = is_demo(selected, role)
            && db.query_row("SELECT EXISTS(SELECT 1 FROM users WHERE role=? AND id=?)", (role, selected), |r| {
                r.get(0)
            })?;
        Ok(if exists { selected } else { default }.to_owned())
    };
    Ok(Ctx {
        student: account("student", "ub_user", "stu-mei")?,
        provider: account("provider", "ub_provider", "prov-xinyi")?,
        signed_role,
        token,
        zh: cookie("ub_lang") == "zh",
    })
}

/// Runs database work for the current request on a blocking thread.
pub async fn run<T: Send + 'static>(
    admin: bool,
    work: impl FnOnce(&mut Connection, &Ctx) -> Result<T> + Send + 'static,
) -> Result<T, ServerFnError> {
    let headers = use_context::<Parts>().map(|p| p.headers).unwrap_or_default();
    let refuse = |status: StatusCode| {
        if let Some(options) = use_context::<leptos_axum::ResponseOptions>() {
            options.set_status(status);
        }
    };
    if admin && let Err(status) = admin_allowed(&headers) {
        refuse(status);
        return Err(ServerFnError::new("Admin password required"));
    }
    let result = tokio::task::spawn_blocking(move || {
        let mut db = connect(&config().file)?;
        let mut ctx = context(&db, &headers)?;
        if admin {
            ctx.zh = false; // The admin area is English only.
        }
        work(&mut db, &ctx)
    })
    .await
    .map_err(|_| ServerFnError::new("This request could not be completed."))?;
    result.map_err(|e| {
        if let Some(Refused(status, _)) = e.downcast_ref() {
            refuse(*status);
        }
        if e.is::<rusqlite::Error>() || e.is::<reqwest::Error>() || e.is::<serde_json::Error>() {
            eprintln!("request failed: {e:#}");
            return ServerFnError::new("This request could not be completed.");
        }
        ServerFnError::new(e.to_string())
    })
}

/// Loads a page's data together with the visitor's language.
pub async fn load<T: Send + 'static>(
    admin: bool,
    work: impl FnOnce(&Connection, &Ctx) -> Result<T> + Send + 'static,
) -> Result<Loaded<T>, ServerFnError> {
    run(admin, move |db, c| Ok(Loaded { data: work(db, c)?, lang: c.lang() })).await
}

pub fn set_cookie(value: &str) {
    if let (Some(options), Ok(value)) = (use_context::<leptos_axum::ResponseOptions>(), value.parse()) {
        options.append_header(axum::http::header::SET_COOKIE, value);
    }
}

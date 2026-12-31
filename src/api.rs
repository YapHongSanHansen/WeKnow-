//! Server functions: the only way screens read or change data.
//! Admin functions live under /admin/api, so the admin password check covers them too.
// Each form field is one argument, because browsers submit forms that way.
#![allow(clippy::too_many_arguments)]
use crate::model::*;
#[cfg(feature = "ssr")]
use crate::server::{self, Fields};
use leptos::prelude::*;

/// The message to show a person when a server function fails.
pub fn message(e: &ServerFnError) -> String {
    match e {
        ServerFnError::ServerError(m) => m.clone(),
        _ => "This request could not be completed. Try again. · 请求未能完成，请重试。".into(),
    }
}
#[cfg(feature = "ssr")]
fn on(flag: &Option<String>) -> String {
    flag.clone().unwrap_or_default()
}

// ---------- Reading ----------

#[server]
pub async fn get_session() -> Result<Session, ServerFnError> {
    server::run(false, |db, c| server::accounts::current(db, c)).await
}
#[server]
pub async fn get_featured() -> Result<Loaded<Vec<Ambassador>>, ServerFnError> {
    server::load(false, server::directory::featured).await
}
#[server]
pub async fn get_directory(#[server(default)] filter: Filter) -> Result<Loaded<Directory>, ServerFnError> {
    server::load(false, move |db, c| server::directory::list(db, c, &filter)).await
}
#[server]
pub async fn get_profile(id: String) -> Result<Loaded<Profile>, ServerFnError> {
    server::load(false, move |db, c| server::directory::profile(db, c, &id)).await
}
#[server]
pub async fn my_bookings() -> Result<Loaded<Bookings>, ServerFnError> {
    server::load(false, |db, c| server::bookings::list(db, c, false)).await
}
#[server]
pub async fn provider_bookings() -> Result<Loaded<Bookings>, ServerFnError> {
    server::load(false, |db, c| server::bookings::list(db, c, true)).await
}
#[server]
pub async fn get_booking(id: String, provider: bool) -> Result<Loaded<Booking>, ServerFnError> {
    server::load(false, move |db, c| server::bookings::one(db, c, provider, &id)).await
}
#[server]
pub async fn get_student_setup() -> Result<Loaded<StudentSetup>, ServerFnError> {
    server::load(false, server::accounts::student_setup).await
}
#[server]
pub async fn get_provider_setup() -> Result<Loaded<ProviderSetup>, ServerFnError> {
    server::load(false, server::accounts::provider_setup).await
}
#[server]
pub async fn get_sign_in() -> Result<Loaded<Welcome>, ServerFnError> {
    server::load(false, server::accounts::sign_in_info).await
}
#[server]
pub async fn get_guide() -> Result<Loaded<Guide>, ServerFnError> {
    server::load(false, |_, c| Ok(server::safety::guide(c))).await
}
#[server]
pub async fn get_consult_info() -> Result<Loaded<ConsultInfo>, ServerFnError> {
    server::load(false, |_, c| Ok(server::safety::consult_info(c))).await
}
#[server]
pub async fn get_report_subject(booking: String) -> Result<Loaded<Option<(String, String)>>, ServerFnError> {
    server::load(false, move |db, c| server::admin::report_subject(db, c, &booking)).await
}

// ---------- Language and accounts ----------

#[server]
pub async fn set_lang(lang: String) -> Result<(), ServerFnError> {
    let lang = if lang == "zh" { "zh" } else { "en" };
    server::set_cookie(&format!("ub_lang={lang}; Path=/; SameSite=Lax; Max-Age=31536000"));
    Ok(())
}

/// Demo only: choose which fictional account to browse as.
#[server]
pub async fn switch_demo(role: String, chosen: String) -> Result<(), ServerFnError> {
    let valid = server::is_demo(&chosen, &role);
    server::run(false, move |_, c| {
        anyhow::ensure!(valid && c.signed_role.is_empty(), "Sign out to switch accounts");
        Ok(())
    })
    .await?;
    let key = if role == "student" { "ub_user" } else { "ub_provider" };
    server::set_cookie(&format!("{key}={chosen}; Path=/; HttpOnly; SameSite=Lax"));
    Ok(())
}

#[cfg(feature = "ssr")]
async fn account_action(path: &'static str, f: Fields) -> Result<(), ServerFnError> {
    let (to, cookie) = server::run(false, move |db, c| server::accounts::action(db, c, path, &f)).await?;
    if let Some(cookie) = cookie {
        server::set_cookie(&cookie);
        leptos_axum::redirect(&to);
    }
    Ok(())
}
#[server]
pub async fn sign_in(email: String, password: String) -> Result<(), ServerFnError> {
    account_action("/auth/signin", Fields::new([("email", email), ("password", password)])).await
}
#[server]
pub async fn register(
    role: String,
    name: String,
    email: String,
    password: String,
    consent: Option<String>,
) -> Result<(), ServerFnError> {
    let fields = [("role", role), ("name", name), ("email", email), ("password", password), ("consent", on(&consent))];
    account_action("/auth/register", Fields::new(fields)).await
}
#[server]
pub async fn sign_out() -> Result<(), ServerFnError> {
    account_action("/auth/signout", Fields::default()).await
}
#[server]
pub async fn save_student(
    name: String,
    email: String,
    college: String,
    gender: String,
    id_card: Option<String>,
) -> Result<(), ServerFnError> {
    let fields =
        [("name", name), ("email", email), ("college", college), ("gender", gender), ("idCardSelected", on(&id_card))];
    account_action("/auth/student", Fields::new(fields)).await
}
/// `days` lists the ticked weekdays; `start` and `end` always carry all seven.
#[server]
pub async fn save_provider(
    study_level: String,
    gender: String,
    course: String,
    college: String,
    headline_en: String,
    headline_zh: String,
    bio_en: String,
    bio_zh: String,
    #[server(default)] services: Vec<String>,
    #[server(default)] languages: Vec<String>,
    rate: String,
    #[server(default)] days: Vec<u8>,
    #[server(default)] start: Vec<String>,
    #[server(default)] end: Vec<String>,
    id_card: Option<String>,
    conduct: Option<String>,
) -> Result<(), ServerFnError> {
    let mut f = Fields::new([
        ("studyLevel", study_level),
        ("gender", gender),
        ("course", course),
        ("college", college),
        ("headlineEn", headline_en),
        ("headlineZh", headline_zh),
        ("bioEn", bio_en),
        ("bioZh", bio_zh),
        ("rate", rate),
        ("idCardSelected", on(&id_card)),
        ("conduct", on(&conduct)),
    ]);
    services.into_iter().for_each(|v| f.push("services", v));
    languages.into_iter().for_each(|v| f.push("languages", v));
    push_hours(&mut f, days, &start, &end);
    account_action("/auth/provider", f).await
}
#[cfg(feature = "ssr")]
fn push_hours(f: &mut Fields, days: Vec<u8>, start: &[String], end: &[String]) {
    for day in days {
        let hour = |list: &[String]| list.get(day as usize).cloned().unwrap_or_default();
        f.push(format!("day-{day}"), "on");
        f.push(format!("start-{day}"), hour(start));
        f.push(format!("end-{day}"), hour(end));
    }
}
/// An ambassador's services and weekly times, posted straight away.
#[server]
pub async fn save_offer(
    #[server(default)] services: Vec<String>,
    #[server(default)] days: Vec<u8>,
    #[server(default)] start: Vec<String>,
    #[server(default)] end: Vec<String>,
) -> Result<(), ServerFnError> {
    let mut f = Fields::default();
    services.into_iter().for_each(|v| f.push("services", v));
    push_hours(&mut f, days, &start, &end);
    account_action("/auth/offer", f).await
}

// ---------- Bookings ----------

#[server]
pub async fn request_booking(
    provider: String,
    rate: i64,
    service: String,
    /// "{UTC seconds}_{hours}"
    slot: String,
    location: String,
    #[server(default)] note: String,
) -> Result<(), ServerFnError> {
    let fields = Fields::new([
        ("provider", provider),
        ("rate", rate.to_string()),
        ("service", service),
        ("slot", slot),
        ("location", location),
        ("note", note),
    ]);
    let to = server::run(false, move |db, c| server::bookings::action(db, c, "/book/request", &fields)).await?;
    leptos_axum::redirect(&to);
    Ok(())
}
/// Moves a booking on: accept, decline, pay, complete, cancel-student or cancel-provider.
/// "pay" is a demo stand-in and charges nobody.
#[server]
pub async fn update_booking(id: String, step: String) -> Result<(), ServerFnError> {
    let path = match step.as_str() {
        "accept" => "/book/accept",
        "decline" => "/book/decline",
        "pay" => "/book/pay",
        "complete" => "/book/complete",
        "cancel-student" => "/book/cancel-student",
        "cancel-provider" => "/book/cancel-provider",
        _ => return Err(ServerFnError::new("Unknown booking action")),
    };
    let fields = Fields::new([("id", id)]);
    server::run(false, move |db, c| server::bookings::action(db, c, path, &fields)).await.map(|_| ())
}
#[server]
pub async fn review_booking(
    id: String,
    #[server(default)] rating: String,
    #[server(default)] comment: String,
) -> Result<(), ServerFnError> {
    let fields = Fields::new([("id", id), ("rating", rating), ("comment", comment)]);
    server::run(false, move |db, c| server::bookings::action(db, c, "/book/review", &fields)).await.map(|_| ())
}
/// Returns the report's reference.
#[server]
pub async fn send_report(
    category: String,
    description: String,
    #[server(default)] booking: String,
) -> Result<String, ServerFnError> {
    let fields = Fields::new([("category", category), ("description", description), ("bookingId", booking)]);
    server::run(false, move |db, c| server::admin::submit_report(db, c, &fields)).await
}
#[server]
pub async fn ask(messages: Vec<Message>) -> Result<Answer, ServerFnError> {
    server::run(false, move |db, c| server::safety::ask(db, c, &messages)).await
}

// ---------- Admin ----------

#[server(prefix = "/admin/api")]
pub async fn admin_overview() -> Result<Loaded<Overview>, ServerFnError> {
    server::load(true, |db, _| server::admin::overview(db)).await
}
#[server(prefix = "/admin/api")]
pub async fn admin_accounts() -> Result<Loaded<Vec<AdminAccount>>, ServerFnError> {
    server::load(true, |db, _| server::admin::verifications(db)).await
}
#[server(prefix = "/admin/api")]
pub async fn admin_ambassadors() -> Result<Loaded<Vec<AdminAmbassador>>, ServerFnError> {
    server::load(true, |db, _| server::admin::providers(db)).await
}
#[server(prefix = "/admin/api")]
pub async fn admin_bookings() -> Result<Loaded<Vec<AdminBooking>>, ServerFnError> {
    server::load(true, |db, _| server::admin::all_bookings(db)).await
}
#[server(prefix = "/admin/api")]
pub async fn admin_reports() -> Result<Loaded<Vec<AdminReport>>, ServerFnError> {
    server::load(true, |db, _| server::admin::reports(db)).await
}
#[cfg(feature = "ssr")]
async fn admin_action(path: &'static str, f: Fields) -> Result<(), ServerFnError> {
    server::run(true, move |db, _| server::admin::action(db, path, &f)).await
}
#[server(prefix = "/admin/api")]
pub async fn admin_verify(id: String, decision: String, #[server(default)] note: String) -> Result<(), ServerFnError> {
    admin_action("/admin/verify", Fields::new([("id", id), ("decision", decision), ("note", note)])).await
}
/// decision: approve, reject, suspend, reinstate, train or untrain.
#[server(prefix = "/admin/api")]
pub async fn admin_provider(
    id: String,
    decision: String,
    #[server(default)] note: String,
    university_approved: Option<String>,
    training_completed: Option<String>,
) -> Result<(), ServerFnError> {
    let fields = Fields::new([
        ("id", id),
        ("decision", decision),
        ("note", note),
        ("universityApproved", on(&university_approved)),
        ("trainingCompleted", on(&training_completed)),
    ]);
    admin_action("/admin/provider", fields).await
}
/// Records that money moved. kind: payout or refund. Nothing is transferred.
#[server(prefix = "/admin/api")]
pub async fn admin_money(id: String, kind: String) -> Result<(), ServerFnError> {
    let path = if kind == "refund" { "/admin/refund" } else { "/admin/payout" };
    admin_action(path, Fields::new([("id", id)])).await
}
#[server(prefix = "/admin/api")]
pub async fn save_report(
    id: String,
    status: String,
    #[server(default)] admin_note: String,
) -> Result<(), ServerFnError> {
    admin_action("/admin/report", Fields::new([("id", id), ("status", status), ("adminNote", admin_note)])).await
}
#[server(prefix = "/admin/api")]
pub async fn admin_reset(confirm: Option<String>) -> Result<(), ServerFnError> {
    if !server::config().demo {
        return Err(ServerFnError::new("Reset is disabled for imported data"));
    }
    admin_action("/admin/reset", Fields::new([("confirm", on(&confirm))])).await
}

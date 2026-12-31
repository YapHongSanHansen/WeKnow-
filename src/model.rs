//! Data passed from the server to the screens. Only fields a screen shows belong here,
//! because everything in these types reaches the browser.
use crate::i18n::{Dict, EN, ZH};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    En,
    Zh,
}
impl Lang {
    pub fn t(self) -> &'static Dict {
        match self {
            Lang::En => &EN,
            Lang::Zh => &ZH,
        }
    }
    pub fn zh(self) -> bool {
        self == Lang::Zh
    }
}

/// Fills {placeholders} in a translated string.
pub fn fmt(template: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(template.to_owned(), |s, (key, value)| s.replace(&format!("{{{key}}}"), value))
}
pub fn hours_label(t: &Dict, n: i64) -> String {
    let template = if n == 1 { t.common.hour } else { t.common.hours };
    fmt(template, &[("n", &n.to_string())])
}
pub fn money(p: i64) -> String {
    if p % 100 == 0 { format!("£{}", p / 100) } else { format!("£{}.{:02}", p / 100, p % 100) }
}

/// A page's data together with the language it was prepared in, so text never mixes languages.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loaded<T> {
    pub lang: Lang,
    pub data: T,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub email: String,
    pub role: String,
    pub gender: String,
    pub college: String,
    pub verification: String,
    pub note: String,
    pub email_confirmed: bool,
    pub id_card: bool,
}
impl Account {
    pub fn verified(&self) -> bool {
        self.verification == "verified"
    }
}
/// A demo account in the "Viewing as" menu. `status` is a verification or ambassador status.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DemoAccount {
    pub id: String,
    pub name: String,
    pub status: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub lang: Lang,
    /// The demo is on the internet, so visitors are warned about what they type.
    pub public: bool,
    /// Set only for a person who signed in on /signin.
    pub me: Option<Account>,
    pub student: String,
    pub provider: String,
    pub students: Vec<DemoAccount>,
    pub providers: Vec<DemoAccount>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub level: String,
    pub language: String,
    pub degree: String,
    pub service: String,
    pub gender: String,
    pub day: String,
    pub max: String,
    pub sort: String,
}
impl Filter {
    pub fn active(&self) -> bool {
        [&self.level, &self.language, &self.degree, &self.service, &self.gender, &self.day, &self.max]
            .iter()
            .any(|v| !v.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ambassador {
    pub id: String,
    pub name: String,
    pub course: String,
    pub college: String,
    pub level: String,
    pub gender: String,
    pub headline: String,
    pub bio: String,
    pub rate: i64,
    pub languages: Vec<String>,
    pub services: Vec<String>,
    pub status: String,
    pub kind: String,
    pub approved: bool,
    pub trained: bool,
    pub verified: bool,
    pub rating: Option<f64>,
    pub reviews: i64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Directory {
    pub people: Vec<Ambassador>,
    /// Bookable dates as (YYYY-MM-DD, label).
    pub days: Vec<(String, String)>,
    pub needs_setup: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub weekday: u32,
    pub start: u32,
    pub end: u32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub name: String,
    pub rating: i64,
    pub comment: String,
    pub date: String,
}
/// Free one-hour starts on one London date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Day {
    pub date: String,
    pub label: String,
    /// (UTC seconds, London clock hour)
    pub starts: Vec<(i64, u32)>,
}
impl Day {
    /// Starts with `hours` consecutive free hours after them.
    pub fn fitting(&self, hours: i64) -> Vec<(i64, u32)> {
        self.starts
            .iter()
            .copied()
            .filter(|(ts, _)| (0..hours).all(|h| self.starts.iter().any(|s| s.0 == ts + h * 3600)))
            .collect()
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub person: Ambassador,
    pub windows: Vec<Window>,
    pub reviews: Vec<Review>,
    pub days: Vec<Day>,
    pub can_book: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Booking {
    pub id: String,
    pub other_id: String,
    pub other_name: String,
    pub other_verified: bool,
    pub service: String,
    pub when: String,
    pub hours: i64,
    pub location: String,
    pub note: String,
    pub rate: i64,
    pub total: i64,
    pub fee: i64,
    pub payout: i64,
    pub status: String,
    pub payment: String,
    pub payout_status: String,
    pub rating: Option<i64>,
    pub comment: String,
}
impl Booking {
    pub fn active(&self) -> bool {
        matches!(self.status.as_str(), "requested" | "accepted" | "confirmed")
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bookings {
    pub name: String,
    /// The student's verification, or the ambassador's listing status ("" before setup).
    pub status: String,
    pub note: String,
    pub list: Vec<Booking>,
    /// What an ambassador has posted. None for students.
    pub offer: Option<Offer>,
}
/// What students can book with an ambassador, and when.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub person: String,
    pub services: Vec<String>,
    pub windows: Vec<Window>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudentSetup {
    pub account: Account,
    pub signed_in: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderSetup {
    pub account: Account,
    /// "" until the profile is submitted for the first time.
    pub status: String,
    pub status_note: String,
    pub level: String,
    pub course: String,
    pub headline_en: String,
    pub headline_zh: String,
    pub bio_en: String,
    pub bio_zh: String,
    pub languages: Vec<String>,
    pub services: Vec<String>,
    pub rate: String,
    pub windows: Vec<Window>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Welcome {
    pub me: Option<Account>,
    pub domains: String,
    pub registration_open: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub label: String,
    pub value: String,
    pub href: Option<String>,
    pub note: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Topic {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub steps: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Guide {
    pub topics: Vec<Topic>,
    pub contacts: Vec<Contact>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsultInfo {
    pub contacts: Vec<Contact>,
    pub online: bool,
    pub tee: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub content: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub source: String,
    pub answer: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stat {
    pub label: String,
    pub value: String,
    pub note: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Overview {
    /// (admin page, label, count)
    pub queue: Vec<(String, String, i64)>,
    pub groups: Vec<(String, Vec<Stat>)>,
    pub can_reset: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdminAccount {
    pub account: Account,
    pub created: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdminAmbassador {
    pub person: Ambassador,
    pub email: String,
    pub note: String,
    pub windows: Vec<Window>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdminBooking {
    pub booking: Booking,
    pub student: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdminReport {
    pub id: String,
    pub category: String,
    pub description: String,
    pub status: String,
    pub admin_note: String,
    pub created: String,
    pub reporter: String,
    pub provider_id: String,
    pub provider: String,
    pub provider_status: String,
    pub booking: String,
}

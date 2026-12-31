use super::{Ctx, Fields, LANGUAGES, LEVELS, SERVICES, id, is_demo, now};
use crate::model::{Account, DemoAccount, ProviderSetup, Session, StudentSetup, Welcome};
use anyhow::{Result, bail, ensure};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use rand::{RngCore, rngs::OsRng};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use unicode_normalization::UnicodeNormalization;

const LIFETIME: i64 = 30 * 86400;
type List = &'static [(&'static str, &'static str, &'static str)];
type Redirect = (String, Option<String>);

fn digest(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

pub fn session(db: &Connection, token: &str) -> Result<Option<(String, String)>> {
    if token.is_empty() {
        return Ok(None);
    }
    Ok(db
        .query_row(
            "SELECT u.id,u.role FROM sessions s JOIN users u ON u.id=s.user_id
        WHERE s.token_hash=? AND expires_at>?",
            params![digest(token), now()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

fn cookie(token: &str, max_age: i64) -> String {
    let https = super::public() || std::env::var("NODE_ENV").as_deref() == Ok("production");
    let secure = if https { "; Secure" } else { "" };
    format!("ub_session={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}")
}

fn issue(db: &Connection, user: &str, old: &str) -> Result<String> {
    let mut raw = [0u8; 32];
    OsRng.fill_bytes(&mut raw);
    let token = URL_SAFE_NO_PAD.encode(raw);
    db.execute("DELETE FROM sessions WHERE expires_at<=? OR token_hash=?", params![now(), digest(old)])?;
    db.execute(
        "INSERT INTO sessions(token_hash,user_id,expires_at) VALUES (?,?,?)",
        params![digest(&token), user, now() + LIFETIME],
    )?;
    Ok(cookie(&token, LIFETIME))
}

// Match the original NFKC-normalised scrypt hashes, including their 64-byte output.
fn derive(password: &str, salt: &[u8]) -> Result<[u8; 64]> {
    let mut key = [0; 64];
    let params = scrypt::Params::new(15, 8, 1, 64).map_err(|_| anyhow::anyhow!("Invalid scrypt settings"))?;
    scrypt::scrypt(password.nfkc().collect::<String>().as_bytes(), salt, &params, &mut key)
        .map_err(|_| anyhow::anyhow!("Password processing failed"))?;
    Ok(key)
}

fn hash(password: &str) -> Result<String> {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    Ok(format!("scrypt$32768$8$1${}${}", STANDARD.encode(salt), STANDARD.encode(derive(password, &salt)?)))
}

fn verify(password: &str, stored: Option<&str>) -> Result<bool> {
    let parts = stored
        .and_then(|s| s.strip_prefix("scrypt$32768$8$1$"))
        .and_then(|s| s.split_once('$'))
        .and_then(|(s, k)| Some((STANDARD.decode(s).ok()?, STANDARD.decode(k).ok()?)))
        .filter(|(s, k)| s.len() == 16 && k.len() == 64);
    // Keep doing the same expensive work on unknown emails.
    let valid = parts.is_some();
    let (salt, key) = parts.unwrap_or_else(|| (vec![0; 16], vec![0; 64]));
    let computed = derive(password, &salt)?;
    Ok(bool::from(computed.as_slice().ct_eq(&key)) && valid)
}

fn domains() -> Vec<String> {
    std::env::var("ALLOWED_EMAIL_DOMAINS")
        .unwrap_or_else(|_| "durham.ac.uk".into())
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn email_ok(email: &str, allowed: Option<&[String]>) -> bool {
    let Some((user, domain)) = email.split_once('@') else {
        return false;
    };
    !user.is_empty()
        && user.len() <= 64
        && email.len() <= 120
        && !user.starts_with('.')
        && !user.ends_with('.')
        && !user.contains("..")
        && user.bytes().all(|b| b.is_ascii_alphanumeric() || b"._+-'".contains(&b))
        && domain.contains('.')
        && domain.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && allowed.is_none_or(|domains| domains.iter().any(|a| a == domain || domain.ends_with(&format!(".{a}"))))
}

fn home(role: &str) -> &'static str {
    if role == "provider" { "/provider" } else { "/user" }
}

fn sign_in(db: &mut Connection, c: &Ctx, f: &Fields) -> Result<Redirect> {
    let email = f.get("email").trim().to_lowercase();
    let key = digest(&email);
    let password = f.get("password");
    let bad = c.t("Incorrect email or password.", "邮箱或密码错误。");
    ensure!(!email.is_empty() && email.len() <= 120 && !password.is_empty() && password.len() <= 1024, "{bad}");
    // Reserve the attempt before deriving the key to enforce the limit across connections.
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute("DELETE FROM login_failures WHERE attempted_at<=?", [now() - 900])?;
    let count =
        tx.query_row("SELECT count(*) FROM login_failures WHERE email_hash=?", [&key], |r| r.get::<_, i64>(0))?;
    ensure!(count < 8, "{}", c.t("Too many attempts. Wait 15 minutes.", "尝试次数过多，请等待 15 分钟。"));
    tx.execute("INSERT INTO login_failures(email_hash) VALUES (?)", [&key])?;
    tx.commit()?;
    let user = db
        .query_row("SELECT id,role,password_hash FROM users WHERE email=?", [&email], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))
        })
        .optional()?;
    let valid = verify(password, user.as_ref().and_then(|u| u.2.as_deref()))?;
    let Some((uid, role, _)) = user.filter(|u| valid && u.1 != "admin") else { bail!("{bad}") };
    let tx = db.transaction()?;
    tx.execute("DELETE FROM login_failures WHERE email_hash=?", [&key])?;
    let cookie = issue(&tx, &uid, &c.token)?;
    tx.commit()?;
    Ok((home(&role).into(), Some(cookie)))
}

fn register(db: &mut Connection, c: &Ctx, f: &Fields) -> Result<Redirect> {
    ensure!(!super::public(), "{}", c.t("Registration is closed in this public demo.", "公开演示版暂不开放注册。"));
    let email = f.get("email").trim().to_lowercase();
    let name = f.get("name").trim();
    let password = f.get("password");
    let role = f.get("role");
    ensure!(matches!(role, "provider" | "student"), "{}", c.t("Choose a role.", "请选择身份。"));
    ensure!((2..=80).contains(&name.chars().count()), "{}", c.t("Enter your full name.", "请填写姓名。"));
    ensure!(
        email_ok(&email, Some(&domains())),
        "{} {}",
        c.t("Use your university email at", "请使用学校邮箱"),
        domains().join(", ")
    );
    ensure!(
        (8..=200).contains(&password.chars().count()),
        "{}",
        c.t("Use 8–200 characters for your password.", "密码须为 8 至 200 个字符。")
    );
    ensure!(!f.get("consent").is_empty(), "{}", c.t("Agree to the identity check.", "请同意身份验证。"));
    let uid = format!("usr-{}", id());
    let hash = hash(password)?;
    let tx = db.transaction()?;
    let inserted = tx.execute(
        "INSERT INTO users(id,name,email,role,password_hash) VALUES (?,?,?,?,?) ON CONFLICT(email) DO NOTHING",
        params![uid, name, email, role, hash],
    )?;
    ensure!(inserted == 1, "{}", c.t("That email is already registered.", "该邮箱已注册。"));
    let cookie = issue(&tx, &uid, &c.token)?;
    tx.commit()?;
    Ok((format!("{}/setup", home(role)), Some(cookie)))
}

fn gender(f: &Fields) -> &str {
    match f.get("gender") {
        v @ ("male" | "female") => v,
        _ => "other",
    }
}
fn college(f: &Fields) -> String {
    f.get("college").trim().chars().take(80).collect()
}

fn student(db: &Connection, c: &Ctx, f: &Fields) -> Result<()> {
    let name = f.get("name").trim();
    let email = f.get("email").trim().to_lowercase();
    let signed = c.signed_role == "student";
    ensure!((2..=80).contains(&name.chars().count()), "{}", c.t("Enter your full name.", "请填写姓名。"));
    ensure!(signed || email_ok(&email, None), "{}", c.t("Enter a valid email.", "请填写有效邮箱。"));
    ensure!(f.get("idCardSelected") == "1", "{}", c.t("Confirm your ID card.", "请确认身份证件。"));
    let changed=db.execute("UPDATE OR IGNORE users SET name=?, email=CASE WHEN ? THEN email ELSE ? END,
        gender=?, college=nullif(?,''), email_confirmed=1,id_card_submitted=1, verification='pending', verification_note=NULL
        WHERE id=? AND role='student' AND verification!='verified'",params![name,signed,email,gender(f),college(f),c.student])?;
    ensure!(changed == 1, "{}", c.t("Email in use or already verified.", "邮箱已使用，或身份已认证。"));
    Ok(())
}

fn tags(f: &Fields, key: &str, list: List, c: &Ctx) -> Result<String> {
    let mut items = f.all(key);
    items.sort_unstable();
    items.dedup();
    ensure!(
        !items.is_empty() && items.iter().all(|v| list.iter().any(|x| x.0 == *v)),
        "{}",
        c.t("Select services and languages.", "请选择服务和语言。")
    );
    Ok(serde_json::to_string(&items)?)
}

fn pence(rate: &str) -> Option<i64> {
    let (whole, frac) = rate.trim().split_once('.').unwrap_or((rate.trim(), ""));
    if whole.is_empty() || frac.len() > 2 || !whole.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    format!("{whole}{frac:0<2}").parse().ok()
}

/// The ticked weekdays with their opening and closing hours.
fn hours(f: &Fields, c: &Ctx) -> Result<Vec<(i64, i64, i64)>> {
    let mut windows = vec![];
    for day in 0..7 {
        if f.get(&format!("day-{day}")).is_empty() {
            continue;
        }
        let hour = |key: &str| f.get(&format!("{key}-{day}")).parse::<i64>().unwrap_or(-1);
        let start = hour("start");
        let end = hour("end");
        ensure!(
            start >= 8 && end <= 20 && end > start,
            "{}",
            c.t("Use a valid interval between 08:00 and 20:00.", "请选择 08:00 至 20:00 之间的有效时段。")
        );
        windows.push((day, start, end));
    }
    ensure!(!windows.is_empty(), "{}", c.t("Select at least one day.", "请至少选择一天。"));
    Ok(windows)
}
fn post_hours(db: &Connection, uid: &str, windows: &[(i64, i64, i64)]) -> Result<()> {
    db.execute("DELETE FROM availability WHERE provider_id=?", [uid])?;
    for (day, start, end) in windows {
        db.execute(
            "INSERT INTO availability(provider_id,weekday,start_hour,end_hour) VALUES (?,?,?,?)",
            params![uid, day, start, end],
        )?;
    }
    Ok(())
}

/// Changes only what an ambassador offers and when. Approval and existing bookings stay as they are.
fn offer(db: &mut Connection, c: &Ctx, f: &Fields) -> Result<()> {
    let services = tags(f, "services", SERVICES, c)?;
    let windows = hours(f, c)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure!(
        tx.execute("UPDATE providers SET services=? WHERE user_id=?", params![services, c.provider])? == 1,
        "{}",
        c.t("Set up your ambassador profile first.", "请先完善你的大使资料。")
    );
    post_hours(&tx, &c.provider, &windows)?;
    tx.commit()?;
    Ok(())
}

fn provider(db: &mut Connection, c: &Ctx, f: &Fields) -> Result<()> {
    let uid = &c.provider;
    let level = f.get("studyLevel");
    ensure!(LEVELS.iter().any(|v| v.0 == level), "{}", c.t("Select your study level.", "请选择学历。"));
    let kind = if level == "staff" { "staff" } else { "student" };
    let rate = pence(f.get("rate")).unwrap_or(-1);
    ensure!(
        (1200..=3500).contains(&rate) || (rate == 0 && kind == "staff"),
        "{}",
        c.t("Choose £12–35 or £0 for staff.", "时薪应为 £12 至 £35，教职员可免费。")
    );
    let cut = |key: &str, n| f.get(key).trim().chars().take(n).collect::<String>();
    let course = cut("course", 80);
    let he = cut("headlineEn", 90);
    let hz = cut("headlineZh", 60);
    let be = cut("bioEn", 700);
    let bz = cut("bioZh", 400);
    ensure!(
        !course.is_empty()
            && (!he.is_empty() || !hz.is_empty())
            && (be.chars().count() >= 20 || bz.chars().count() >= 10),
        "{}",
        c.t(
            "Add your course, headline and introduction (20 English or 10 Chinese characters).",
            "请填写专业、标题和个人介绍（至少 10 个汉字或 20 个英文字符）。"
        )
    );
    let languages = tags(f, "languages", LANGUAGES, c)?;
    let services = tags(f, "services", SERVICES, c)?;
    let windows = hours(f, c)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let exists =
        tx.query_row("SELECT EXISTS(SELECT 1 FROM providers WHERE user_id=?)", [uid], |r| r.get::<_, bool>(0))?;
    ensure!(exists || !f.get("conduct").is_empty(), "{}", c.t("Agree to the code of conduct.", "请同意行为准则。"));
    ensure!(
        tx.execute(
            "UPDATE users SET gender=?,college=nullif(?,'') WHERE id=? AND role='provider'",
            params![gender(f), college(f), uid]
        )? == 1,
        "Unknown ambassador"
    );
    let needs_check: bool =
        tx.query_row("SELECT verification IN ('unverified','rejected') FROM users WHERE id=?", [uid], |r| r.get(0))?;
    if needs_check {
        ensure!(
            f.get("idCardSelected") == "1",
            "{}",
            c.t("Confirm your university ID is ready.", "请确认已备好校园证件。")
        );
        tx.execute("UPDATE users SET verification='pending',verification_note=NULL,email_confirmed=1,id_card_submitted=1 WHERE id=?",[uid])?;
    }
    tx.execute("INSERT INTO providers(user_id,provider_type,study_level,course,headline_en,headline_zh,bio_en,bio_zh,languages,services,hourly_rate_pence)
        VALUES (?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(user_id) DO UPDATE SET
        provider_type=excluded.provider_type,study_level=excluded.study_level,course=excluded.course,
        headline_en=excluded.headline_en,headline_zh=excluded.headline_zh,bio_en=excluded.bio_en,bio_zh=excluded.bio_zh,
        languages=excluded.languages,services=excluded.services,hourly_rate_pence=excluded.hourly_rate_pence,
        status=CASE WHEN status='rejected' OR (provider_type!=excluded.provider_type AND status='approved') THEN 'pending' ELSE status END,
        university_approved=CASE WHEN provider_type!=excluded.provider_type THEN 0 ELSE university_approved END",
        params![uid,kind,level,course,he,hz,be,bz,languages,services,rate])?;
    post_hours(&tx, uid, &windows)?;
    tx.commit()?;
    Ok(())
}

pub fn action(db: &mut Connection, c: &Ctx, path: &str, f: &Fields) -> Result<Redirect> {
    match path {
        "/auth/register" => register(db, c, f),
        "/auth/signin" => sign_in(db, c, f),
        "/auth/signout" => {
            db.execute("DELETE FROM sessions WHERE token_hash=?", [digest(&c.token)])?;
            Ok(("/".into(), Some(cookie("", 0))))
        }
        "/auth/student" => {
            ensure!(
                c.signed_role.is_empty() || c.signed_role == "student",
                "{}",
                c.t("Use a student account.", "请使用学生账户。")
            );
            student(db, c, f)?;
            Ok(("/user/setup".into(), None))
        }
        "/auth/provider" | "/auth/offer" => {
            ensure!(
                c.signed_role.is_empty() || c.signed_role == "provider",
                "{}",
                c.t("Use an ambassador account.", "请使用校园大使账户。")
            );
            if path == "/auth/offer" {
                offer(db, c, f)?;
                return Ok(("/provider/offer".into(), None));
            }
            provider(db, c, f)?;
            Ok(("/provider/setup?saved=1".into(), None))
        }
        _ => bail!("Unknown account action"),
    }
}

fn account(db: &Connection, uid: &str) -> Result<Account> {
    Ok(db.query_row(
        "SELECT id,name,email,role,gender,ifnull(college,''),verification,ifnull(verification_note,''),
        email_confirmed,id_card_submitted FROM users WHERE id=?",
        [uid],
        |r| {
            Ok(Account {
                id: r.get(0)?,
                name: r.get(1)?,
                email: r.get(2)?,
                role: r.get(3)?,
                gender: r.get(4)?,
                college: r.get(5)?,
                verification: r.get(6)?,
                note: r.get(7)?,
                email_confirmed: r.get(8)?,
                id_card: r.get(9)?,
            })
        },
    )?)
}
fn me(db: &Connection, c: &Ctx) -> Result<Option<Account>> {
    match c.signed_role.as_str() {
        "" => Ok(None),
        "provider" => account(db, &c.provider).map(Some),
        _ => account(db, &c.student).map(Some),
    }
}

pub fn current(db: &Connection, c: &Ctx) -> Result<Session> {
    // Only the fictional demo accounts are ever listed, never people who registered.
    let demo = |role: &str| -> Result<Vec<DemoAccount>> {
        let mut q = db.prepare(
            "SELECT u.id,u.name,CASE WHEN u.role='provider' THEN ifnull(p.status,'') ELSE u.verification END
            FROM users u LEFT JOIN providers p ON p.user_id=u.id WHERE u.role=? ORDER BY u.name",
        )?;
        let rows = q.query_map([role], |r| Ok(DemoAccount { id: r.get(0)?, name: r.get(1)?, status: r.get(2)? }))?;
        let mut list = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        list.retain(|a| is_demo(&a.id, role));
        Ok(list)
    };
    let me = me(db, c)?;
    let (students, providers) = if me.is_some() { (vec![], vec![]) } else { (demo("student")?, demo("provider")?) };
    Ok(Session {
        lang: c.lang(),
        public: super::public(),
        me,
        student: c.student.clone(),
        provider: c.provider.clone(),
        students,
        providers,
    })
}

pub fn sign_in_info(db: &Connection, c: &Ctx) -> Result<Welcome> {
    let domains = domains().iter().map(|d| format!("@{d}")).collect::<Vec<_>>().join(", ");
    Ok(Welcome { me: me(db, c)?, domains, registration_open: !super::public() })
}

pub fn student_setup(db: &Connection, c: &Ctx) -> Result<StudentSetup> {
    c.only("student")?;
    Ok(StudentSetup { account: account(db, &c.student)?, signed_in: !c.signed_role.is_empty() })
}

pub fn provider_setup(db: &Connection, c: &Ctx) -> Result<ProviderSetup> {
    c.only("provider")?;
    let mut setup = db
        .query_row(
            "SELECT study_level,course,headline_en,headline_zh,bio_en,bio_zh,languages,services,
            hourly_rate_pence,status,ifnull(status_note,'') FROM providers WHERE user_id=?",
            [&c.provider],
            |r| {
                let pence: i64 = r.get(8)?;
                Ok((
                    ProviderSetup {
                        account: Account::default(),
                        level: r.get(0)?,
                        course: r.get(1)?,
                        headline_en: r.get(2)?,
                        headline_zh: r.get(3)?,
                        bio_en: r.get(4)?,
                        bio_zh: r.get(5)?,
                        languages: vec![],
                        services: vec![],
                        rate: format!("{}.{:02}", pence / 100, pence % 100).trim_end_matches(".00").into(),
                        status: r.get(9)?,
                        status_note: r.get(10)?,
                        windows: vec![],
                    },
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                ))
            },
        )
        .optional()?
        .map(|(mut p, languages, services)| -> Result<_> {
            p.languages = serde_json::from_str(&languages)?;
            p.services = serde_json::from_str(&services)?;
            Ok(p)
        })
        .transpose()?
        .unwrap_or_else(|| ProviderSetup {
            account: Account::default(),
            level: "undergraduate".into(),
            course: String::new(),
            headline_en: String::new(),
            headline_zh: String::new(),
            bio_en: String::new(),
            bio_zh: String::new(),
            languages: vec![],
            services: vec![],
            rate: String::new(),
            status: String::new(),
            status_note: String::new(),
            windows: vec![],
        });
    setup.account = account(db, &c.provider)?;
    setup.windows = super::directory::windows(db, &c.provider)?;
    Ok(setup)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn visitor() -> Ctx {
        Ctx {
            student: "stu-new".into(),
            provider: "prov-new".into(),
            token: String::new(),
            signed_role: String::new(),
            zh: false,
        }
    }

    #[test]
    fn legacy_sign_in_expiry_and_lockout() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        crate::server::db::init(&mut db)?;
        let mut c = visitor();
        let f = Fields::parse("email=mei.lin%40durham.example&password=bridge-demo-2026");
        let (target, set) = sign_in(&mut db, &c, &f)?;
        assert_eq!(target, "/user");
        c.token = set.unwrap().split(';').next().unwrap().trim_start_matches("ub_session=").into();
        assert_eq!(session(&db, &c.token)?, Some(("stu-mei".into(), "student".into())));
        db.execute("UPDATE sessions SET expires_at=0", [])?;
        assert!(session(&db, &c.token)?.is_none());
        action(&mut db, &c, "/auth/signout", &f)?;
        for _ in 0..8 {
            db.execute("INSERT INTO login_failures(email_hash) VALUES (?)", [digest("mei.lin@durham.example")])?;
        }
        assert!(sign_in(&mut db, &c, &f).unwrap_err().to_string().contains("15"));
        Ok(())
    }

    #[test]
    fn registration_rules_and_nfkc() -> Result<()> {
        let allowed = vec!["durham.ac.uk".to_owned()];
        assert!(email_ok("x@y.durham.ac.uk", Some(&allowed)));
        for s in ["x@@durham.ac.uk", "x@fakedurham.ac.uk", "x@durham.ac.uk.invalid", "a..b@durham.ac.uk"] {
            assert!(!email_ok(s, Some(&allowed)));
        }
        let h = hash("ｆｕｌｌwidth")?;
        assert!(verify("fullwidth", Some(&h))?);
        Ok(())
    }

    #[test]
    fn profile_validation_and_pages() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        crate::server::db::init(&mut db)?;
        let c = visitor();
        let f = Fields::parse(
            "course=Test&studyLevel=masters&headlineEn=Hello&bioEn=An+introduction+for+this+test&languages=cmn&languages=en&services=campus&day-1=on&start-1=9&end-1=18&conduct=on&idCardSelected=1&rate=17.55",
        );
        let signed = Ctx { signed_role: "student".into(), ..visitor() };
        assert!(action(&mut db, &signed, "/auth/provider", &f).is_err());
        let signed = Ctx { signed_role: "provider".into(), ..visitor() };
        assert!(
            action(
                &mut db,
                &signed,
                "/auth/student",
                &Fields::parse("name=Test&email=test%40durham.example&idCardSelected=1")
            )
            .is_err()
        );
        action(&mut db, &c, "/auth/provider", &f)?;
        let approval = Fields::parse("id=prov-new&decision=approve&universityApproved=on");
        assert!(crate::server::admin::action(&mut db, "/admin/provider", &approval).is_err());
        crate::server::admin::action(&mut db, "/admin/verify", &approval)?;
        crate::server::admin::action(&mut db, "/admin/provider", &approval)?;
        assert_eq!(
            db.query_row("SELECT hourly_rate_pence FROM providers WHERE user_id='prov-new'", [], |r| r
                .get::<_, i64>(0))?,
            1755
        );
        assert!(provider(&mut db, &c, &Fields::parse("studyLevel=masters&rate=0")).is_err());
        student(&db, &c, &Fields::parse("name=New+student&email=test%40durham.example&idCardSelected=1"))?;
        assert_eq!(
            db.query_row("SELECT verification FROM users WHERE id='stu-new'", [], |r| r.get::<_, String>(0))?,
            "pending"
        );
        let setup = provider_setup(&db, &c)?;
        assert_eq!((setup.rate.as_str(), setup.windows.len()), ("17.55", 1));
        let change = Fields::parse(
            "services=healthcare&services=transport&day-2=on&start-2=9&end-2=12&day-4=on&start-4=13&end-4=20",
        );
        action(&mut db, &c, "/auth/offer", &change)?;
        let setup = provider_setup(&db, &c)?;
        assert_eq!((setup.status.as_str(), setup.rate.as_str()), ("approved", "17.55"), "nothing else changes");
        assert_eq!((setup.services.len(), setup.windows.len(), setup.windows[1].end), (2, 2, 20));
        for wrong in
            ["services=healthcare", "day-2=on&start-2=9&end-2=12", "services=healthcare&day-2=on&start-2=12&end-2=9"]
        {
            assert!(action(&mut db, &c, "/auth/offer", &Fields::parse(wrong)).is_err(), "{wrong}");
        }
        assert_eq!(provider_setup(&db, &c)?.windows.len(), 2, "a refused change keeps what was posted");
        assert_eq!(student_setup(&db, &c)?.account.verification, "pending");
        let signed = Ctx { signed_role: "student".into(), ..visitor() };
        assert!(provider_setup(&db, &signed).is_err());
        Ok(())
    }
}

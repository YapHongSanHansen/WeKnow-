use crate::{Ctx, Fields, GENDERS, LANGUAGES, LEVELS, SERVICES, WEEKDAYS, id, now};
use anyhow::{Result, bail, ensure};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use maud::{Markup, html};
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
    let secure = if std::env::var("NODE_ENV").as_deref() == Ok("production") {
        "; Secure"
    } else {
        ""
    };
    format!("ub_session={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}")
}

fn issue(db: &Connection, user: &str, old: &str) -> Result<String> {
    let mut raw = [0u8; 32];
    OsRng.fill_bytes(&mut raw);
    let token = URL_SAFE_NO_PAD.encode(raw);
    db.execute(
        "DELETE FROM sessions WHERE expires_at<=? OR token_hash=?",
        params![now(), digest(old)],
    )?;
    db.execute(
        "INSERT INTO sessions(token_hash,user_id,expires_at) VALUES (?,?,?)",
        params![digest(&token), user, now() + LIFETIME],
    )?;
    Ok(cookie(&token, LIFETIME))
}

// Match the original NFKC-normalised scrypt hashes, including their 64-byte output.
fn derive(password: &str, salt: &[u8]) -> Result<[u8; 64]> {
    let mut key = [0; 64];
    let params = scrypt::Params::new(15, 8, 1, 64)
        .map_err(|_| anyhow::anyhow!("Invalid scrypt settings"))?;
    scrypt::scrypt(
        password.nfkc().collect::<String>().as_bytes(),
        salt,
        &params,
        &mut key,
    )
    .map_err(|_| anyhow::anyhow!("Password processing failed"))?;
    Ok(key)
}

fn hash(password: &str) -> Result<String> {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    Ok(format!(
        "scrypt$32768$8$1${}${}",
        STANDARD.encode(salt),
        STANDARD.encode(derive(password, &salt)?)
    ))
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
        && user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-'".contains(&b))
        && domain.contains('.')
        && domain.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && allowed.is_none_or(|domains| {
            domains
                .iter()
                .any(|a| a == domain || domain.ends_with(&format!(".{a}")))
        })
}

fn home(role: &str) -> &'static str {
    if role == "provider" {
        "/provider"
    } else {
        "/user"
    }
}

fn sign_in(db: &mut Connection, c: &Ctx, f: &Fields) -> Result<Redirect> {
    let email = f.get("email").trim().to_lowercase();
    let key = digest(&email);
    let password = f.get("password");
    let bad = c.t("Incorrect email or password.", "邮箱或密码错误。");
    ensure!(
        !email.is_empty() && email.len() <= 120 && !password.is_empty() && password.len() <= 1024,
        "{bad}"
    );
    // Reserve the attempt before deriving the key to enforce the limit across connections.
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "DELETE FROM login_failures WHERE attempted_at<=?",
        [now() - 900],
    )?;
    let count = tx.query_row(
        "SELECT count(*) FROM login_failures WHERE email_hash=?",
        [&key],
        |r| r.get::<_, i64>(0),
    )?;
    ensure!(
        count < 8,
        "{}",
        c.t(
            "Too many attempts. Wait 15 minutes.",
            "尝试次数过多，请等待 15 分钟。"
        )
    );
    tx.execute("INSERT INTO login_failures(email_hash) VALUES (?)", [&key])?;
    tx.commit()?;
    let user = db
        .query_row(
            "SELECT id,role,password_hash FROM users WHERE email=?",
            [&email],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .optional()?;
    let valid = verify(password, user.as_ref().and_then(|u| u.2.as_deref()))?;
    let Some((uid, role, _)) = user.filter(|u| valid && u.1 != "admin") else {
        bail!("{bad}")
    };
    let tx = db.transaction()?;
    tx.execute("DELETE FROM login_failures WHERE email_hash=?", [&key])?;
    let cookie = issue(&tx, &uid, &c.token)?;
    tx.commit()?;
    Ok((home(&role).into(), Some(cookie)))
}

fn register(db: &mut Connection, c: &Ctx, f: &Fields) -> Result<Redirect> {
    let email = f.get("email").trim().to_lowercase();
    let name = f.get("name").trim();
    let password = f.get("password");
    let role = f.get("role");
    ensure!(
        matches!(role, "provider" | "student"),
        "{}",
        c.t("Choose a role.", "请选择身份。")
    );
    ensure!(
        (2..=80).contains(&name.chars().count()),
        "{}",
        c.t("Enter your full name.", "请填写姓名。")
    );
    ensure!(
        email_ok(&email, Some(&domains())),
        "{} {}",
        c.t("Use your university email at", "请使用学校邮箱"),
        domains().join(", ")
    );
    ensure!(
        (8..=200).contains(&password.chars().count()),
        "{}",
        c.t(
            "Use 8–200 characters for your password.",
            "密码须为 8 至 200 个字符。"
        )
    );
    ensure!(
        !f.get("consent").is_empty(),
        "{}",
        c.t("Agree to the identity check.", "请同意身份验证。")
    );
    let uid = format!("usr-{}", id());
    let hash = hash(password)?;
    let tx = db.transaction()?;
    let inserted=tx.execute("INSERT INTO users(id,name,email,role,password_hash) VALUES (?,?,?,?,?) ON CONFLICT(email) DO NOTHING",
        params![uid,name,email,role,hash])?;
    ensure!(
        inserted == 1,
        "{}",
        c.t("That email is already registered.", "该邮箱已注册。")
    );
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
    ensure!(
        (2..=80).contains(&name.chars().count()),
        "{}",
        c.t("Enter your full name.", "请填写姓名。")
    );
    ensure!(
        signed || email_ok(&email, None),
        "{}",
        c.t("Enter a valid email.", "请填写有效邮箱。")
    );
    ensure!(
        f.get("idCardSelected") == "1",
        "{}",
        c.t("Confirm your ID card.", "请确认身份证件。")
    );
    let changed=db.execute("UPDATE OR IGNORE users SET name=?, email=CASE WHEN ? THEN email ELSE ? END,
        gender=?, college=nullif(?,''), email_confirmed=1,id_card_submitted=1, verification='pending', verification_note=NULL
        WHERE id=? AND role='student' AND verification!='verified'",params![name,signed,email,gender(f),college(f),c.student])?;
    ensure!(
        changed == 1,
        "{}",
        c.t(
            "Email in use or already verified.",
            "邮箱已使用，或身份已认证。"
        )
    );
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
    if whole.is_empty()
        || frac.len() > 2
        || !whole
            .bytes()
            .chain(frac.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    format!("{whole}{frac:0<2}").parse().ok()
}

fn provider(db: &mut Connection, c: &Ctx, f: &Fields) -> Result<()> {
    let uid = &c.provider;
    let level = f.get("studyLevel");
    ensure!(
        LEVELS.iter().any(|v| v.0 == level),
        "{}",
        c.t("Select your study level.", "请选择学历。")
    );
    let kind = if level == "staff" { "staff" } else { "student" };
    let rate = pence(f.get("rate")).unwrap_or(-1);
    ensure!(
        (1200..=3500).contains(&rate) || (rate == 0 && kind == "staff"),
        "{}",
        c.t(
            "Choose £12–35 or £0 for staff.",
            "时薪应为 £12 至 £35，教职员可免费。"
        )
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
            c.t(
                "Use a valid interval between 08:00 and 20:00.",
                "请选择 08:00 至 20:00 之间的有效时段。"
            )
        );
        windows.push((day, start, end));
    }
    ensure!(
        !windows.is_empty(),
        "{}",
        c.t("Select at least one day.", "请至少选择一天。")
    );
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let exists = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM providers WHERE user_id=?)",
        [uid],
        |r| r.get::<_, bool>(0),
    )?;
    ensure!(
        exists || !f.get("conduct").is_empty(),
        "{}",
        c.t("Agree to the code of conduct.", "请同意行为准则。")
    );
    ensure!(
        tx.execute(
            "UPDATE users SET gender=?,college=nullif(?,'') WHERE id=? AND role='provider'",
            params![gender(f), college(f), uid]
        )? == 1,
        "Unknown ambassador"
    );
    let needs_check: bool = tx.query_row(
        "SELECT verification IN ('unverified','rejected') FROM users WHERE id=?",
        [uid],
        |r| r.get(0),
    )?;
    if needs_check {
        ensure!(
            f.get("idCardSelected") == "1",
            "{}",
            c.t(
                "Confirm your university ID is ready.",
                "请确认已备好校园证件。"
            )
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
    tx.execute("DELETE FROM availability WHERE provider_id=?", [uid])?;
    for (day, start, end) in windows {
        tx.execute(
            "INSERT INTO availability(provider_id,weekday,start_hour,end_hour) VALUES (?,?,?,?)",
            params![uid, day, start, end],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub fn action(db: &mut Connection, c: &Ctx, path: &str, f: &Fields) -> Result<Redirect> {
    match path {
        "/auth/register" => register(db, c, f),
        "/auth/signin" => sign_in(db, c, f),
        "/auth/signout" => {
            db.execute(
                "DELETE FROM sessions WHERE token_hash=?",
                [digest(&c.token)],
            )?;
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
        "/auth/provider" => {
            ensure!(
                c.signed_role.is_empty() || c.signed_role == "provider",
                "{}",
                c.t("Use an ambassador account.", "请使用校园大使账户。")
            );
            provider(db, c, f)?;
            Ok(("/provider/setup?saved=1".into(), None))
        }
        _ => bail!("Unknown account action"),
    }
}

fn sign_in_page(c: &Ctx) -> Markup {
    html! {
        div.grid{
            @for register in [false,true]{
                @let title=if register {c.t("Create account","创建账户")}else{c.t("Sign in","登录")};
                form.card.stack method="post" action=(if register{"/auth/register"}else{"/auth/signin"}){
                    h2{(title)}
                    @if register {
                        label{(c.t("Full name","姓名")) input name="name" autocomplete="name" required minlength="2" maxlength="80";}
                        label{(c.t("I am a","身份")) select name="role"{
                            option value="student"{(c.t("New student","新生"))}
                            option value="provider"{(c.t("Ambassador","校园大使"))}
                        }}
                        small.muted{(c.t("University email required","请使用学校邮箱")) " · " (domains().join(", "))}
                    }
                    label{(c.t("Email","邮箱")) input type="email" name="email" required maxlength="120" autocomplete="username";}
                    label{(c.t("Password","密码")) input type="password" name="password" required minlength="8" maxlength="200" autocomplete=(if register {"new-password"}else{"current-password"});}
                    @if register {
                        small.muted{(c.t("At least 8 characters","至少 8 个字符"))}
                        label{input type="checkbox" name="consent" required; " "(c.t("I agree to the identity check.","我同意进行身份验证。"))}
                    }
                    button{(title)}
                }
            }
        }
    }
}

fn options(list: List, current: &str, c: &Ctx) -> Markup {
    html! {@for &(value,en,zh) in list { option value=(value) selected[value==current]{(c.t(en,zh))} }}
}

fn boxes(list: List, name: &str, selected: &str, c: &Ctx) -> Result<Markup> {
    let items: Vec<String> = serde_json::from_str(selected)?;
    Ok(html! {div.row{@for &(value,en,zh) in list{
        label{input type="checkbox" name=(name) value=(value) checked[items.iter().any(|x|x==value)]; " "(c.t(en,zh))}
    }}})
}

pub fn page(db: &Connection, c: &Ctx, path: &str, f: &Fields) -> Result<Markup> {
    if path == "/signin" {
        return Ok(sign_in_page(c));
    }
    let is_student = path == "/user/setup";
    ensure!(
        is_student || path == "/provider/setup",
        "Unknown setup page"
    );
    let uid = if is_student { &c.student } else { &c.provider };
    let (name,email,gender,college,status,note)=db.query_row("SELECT name,email,gender,ifnull(college,''),verification,ifnull(verification_note,'') FROM users WHERE id=?",[uid],|r|
        Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?)))?;
    let personal = html! {
        div.grid{
            label{(c.t("Gender","性别")) select name="gender"{(options(GENDERS,&gender,c))}}
            label{(c.t("College","学院")) input name="college" value=(college) maxlength="80";}
        }
    };
    if is_student {
        return Ok(html! {
            h1{(c.t("Identity check","身份认证"))}
            div.card.stack{
                h2{(name)}
                p{(match status.as_str(){
                    "verified"=>c.t("Verified","认证通过"),
                    "pending"=>c.t("Awaiting review","等待审核"),
                    "rejected"=>c.t("Please resubmit","请重新提交"),
                    _=>c.t("Unverified","未认证"),
                })}
                @if !note.is_empty(){p{(note)}}
                @if status=="verified"{
                    p{(email) " · "(college)}
                    a.button href="/user"{(c.t("Find an ambassador","寻找校园大使"))}
                }@else{
                    form.stack method="post" action="/auth/student"{
                        label{(c.t("Full name","姓名")) input name="name" required minlength="2" maxlength="80" value=(name);}
                        label{(c.t("Email","邮箱")) input type="email" name="email" required maxlength="120" value=(email) readonly[c.signed_role=="student"];}
                        (personal)
                        label{input type="checkbox" name="idCardSelected" value="1" required; " "(c.t("I have my student ID ready. This demo does not upload a photo.","已备好学生证。演示版不会上传照片。"))}
                        button{(c.t("Submit for review","提交审核"))}
                    }
                }
            }
        });
    }
    let p=db.query_row("SELECT study_level,course,headline_en,headline_zh,bio_en,bio_zh,languages,services,
        printf('%.2f',hourly_rate_pence/100.0),status,ifnull(status_note,'') FROM providers WHERE user_id=?",[uid],|r|
        Ok([r.get::<_,String>(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?,r.get(9)?,r.get(10)?])).optional()?;
    let fresh = p.is_none();
    let [
        level,
        course,
        he,
        hz,
        be,
        bz,
        langs,
        services,
        rate,
        state,
        reason,
    ] = p.unwrap_or_else(|| {
        [
            "undergraduate",
            "",
            "",
            "",
            "",
            "",
            "[]",
            "[]",
            "15",
            "",
            "",
        ]
        .map(String::from)
    });
    let slots = db
        .prepare("SELECT weekday,start_hour,end_hour FROM availability WHERE provider_id=?")?
        .query_map([uid], |r| {
            Ok((
                r.get::<_, usize>(0)?,
                r.get::<_, i32>(1)?,
                r.get::<_, i32>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(html! {
        h1{(c.t("Ambassador profile","校园大使资料"))}
        @if f.get("saved")=="1"{p.notice{(c.t("Profile saved.","资料已保存。"))}}
        form.stack action="/auth/provider" method="post"{
            section.card.stack{
                h2{(name)}
                @if matches!(status.as_str(),"unverified"|"rejected"){
                    @if !note.is_empty(){p{(note)}}
                    label{input type="checkbox" name="idCardSelected" value="1" required; " "(c.t("I have my university ID ready. This demo does not upload a photo.","已备好校园证件。演示版不会上传照片。"))}
                }
                @if !fresh{
                    span.badge{(match state.as_str(){
                        "approved"=>c.t("Approved","已通过"),
                        "rejected"=>c.t("Rejected","已拒绝"),
                        "suspended"=>c.t("Suspended","已暂停"),
                        _=>c.t("Pending approval","待审核"),
                    })}
                    @if !reason.is_empty(){p{(reason)}}
                }
                (personal)
                div.grid{
                    label{(c.t("Study level","学历")) select name="studyLevel"{(options(LEVELS,&level,c))}}
                    label{(c.t("Course or position","专业或职位")) input name="course" required value=(course) maxlength="80";}
                }
                p.muted{(c.t("Add a headline and introduction in English or Chinese. Use at least 20 English or 10 Chinese characters for the introduction.","请用中文或英文填写标题和个人介绍。介绍至少 10 个汉字或 20 个英文字符。"))}
                div.grid{
                    label{"Headline" input name="headlineEn" maxlength="90" value=(he);}
                    label{"中文标题" input name="headlineZh" maxlength="60" value=(hz);}
                    label{"Introduction" textarea name="bioEn" maxlength="700" rows="5"{(be)}}
                    label{"个人介绍" textarea name="bioZh" maxlength="400" rows="5"{(bz)}}
                }
            }
            section.card.stack{
                h2{(c.t("Languages","语言"))}
                (boxes(LANGUAGES,"languages",&langs,c)?)
                h2{(c.t("Services","服务"))}
                (boxes(SERVICES,"services",&services,c)?)
                label{(c.t("Hourly rate (£12–35, staff may choose £0)","每小时费用（£12 至 £35，教职员可免费）"))
                    input type="number" name="rate" min="0" max="35" step="0.01" required value=(rate);}
            }
            section.card.stack{
                h2{(c.t("Weekly availability · London time","每周可预约时间 · 伦敦时间"))}
                @for (i,&(_,en,zh)) in WEEKDAYS.iter().enumerate(){
                    @let slot=slots.iter().find(|s|s.0==i);
                    @let (_,start,end)=slot.copied().unwrap_or((i,10,14));
                    div.row{
                        label{input type="checkbox" name=(format!("day-{i}")) checked[slot.is_some()]; " "(c.t(en,zh))}
                        @for (key,v) in [("start",start),("end",end)] {
                            label{
                                (if key=="start"{c.t("From","从")}else{c.t("To","至")})
                                select name=(format!("{key}-{i}")){
                                    @for h in 8..=20{option value=(h) selected[h==v]{(format!("{h:02}:00"))}}
                                }
                            }
                        }
                    }
                }
                @if fresh{
                    label{input type="checkbox" name="conduct" required; " "(c.t("I agree to meet in public, keep payments on UniBridge and respect student privacy.","我同意在公共场所见面，仅通过平台收款并尊重学生隐私。"))}
                }
                button{(if fresh{c.t("Submit for approval","提交审核")}else{c.t("Save changes","保存更改")})}
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn account() -> Ctx {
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
        crate::db::init(&mut db)?;
        let mut c = account();
        let f = Fields::parse("email=mei.lin%40durham.example&password=bridge-demo-2026");
        let (target, set) = sign_in(&mut db, &c, &f)?;
        assert_eq!(target, "/user");
        c.token = set
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .trim_start_matches("ub_session=")
            .into();
        assert_eq!(
            session(&db, &c.token)?,
            Some(("stu-mei".into(), "student".into()))
        );
        db.execute("UPDATE sessions SET expires_at=0", [])?;
        assert!(session(&db, &c.token)?.is_none());
        action(&mut db, &c, "/auth/signout", &f)?;
        for _ in 0..8 {
            db.execute(
                "INSERT INTO login_failures(email_hash) VALUES (?)",
                [digest("mei.lin@durham.example")],
            )?;
        }
        assert!(
            sign_in(&mut db, &c, &f)
                .unwrap_err()
                .to_string()
                .contains("15")
        );
        Ok(())
    }

    #[test]
    fn registration_rules_and_nfkc() -> Result<()> {
        let allowed = vec!["durham.ac.uk".to_owned()];
        assert!(email_ok("x@y.durham.ac.uk", Some(&allowed)));
        for s in [
            "x@@durham.ac.uk",
            "x@fakedurham.ac.uk",
            "x@durham.ac.uk.invalid",
            "a..b@durham.ac.uk",
        ] {
            assert!(!email_ok(s, Some(&allowed)));
        }
        let h = hash("ｆｕｌｌwidth")?;
        assert!(verify("fullwidth", Some(&h))?);
        Ok(())
    }

    #[test]
    fn profile_validation_and_pages() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        crate::db::init(&mut db)?;
        let c = account();
        let f = Fields::parse(
            "course=Test&studyLevel=masters&headlineEn=Hello&bioEn=An+introduction+for+this+test&languages=cmn&languages=en&services=campus&day-1=on&start-1=9&end-1=18&conduct=on&idCardSelected=1&rate=17.55",
        );
        let signed = Ctx {
            signed_role: "student".into(),
            ..account()
        };
        assert!(action(&mut db, &signed, "/auth/provider", &f).is_err());
        let signed = Ctx {
            signed_role: "provider".into(),
            ..account()
        };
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
        assert!(crate::admin::action(&mut db, &c, "/admin/provider", &approval).is_err());
        crate::admin::action(&mut db, &c, "/admin/verify", &approval)?;
        crate::admin::action(&mut db, &c, "/admin/provider", &approval)?;
        assert_eq!(
            db.query_row(
                "SELECT hourly_rate_pence FROM providers WHERE user_id='prov-new'",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            1755
        );
        assert!(provider(&mut db, &c, &Fields::parse("studyLevel=masters&rate=0")).is_err());
        student(
            &db,
            &c,
            &Fields::parse("name=New+student&email=test%40durham.example&idCardSelected=1"),
        )?;
        assert_eq!(
            db.query_row(
                "SELECT verification FROM users WHERE id='stu-new'",
                [],
                |r| r.get::<_, String>(0)
            )?,
            "pending"
        );
        for path in ["/signin", "/user/setup", "/provider/setup"] {
            assert!(page(&db, &c, path, &f)?.into_string().contains("<form"));
        }
        Ok(())
    }
}

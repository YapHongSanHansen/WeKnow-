//! London scheduling, guarded state changes and server-rendered booking screens.
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use chrono_tz::Europe::London;
use maud::{Markup, html};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeSet;

const WINDOW_DAYS: u64 = 14;

fn free_hours(db: &Connection, provider: &str, today: NaiveDate) -> Result<BTreeSet<i64>> {
    let mut stmt =
        db.prepare("SELECT weekday,start_hour,end_hour FROM availability WHERE provider_id=?1")?;
    let windows = stmt
        .query_map([provider], |r| {
            Ok((
                r.get::<_, u32>(0)?,
                r.get::<_, u32>(1)?,
                r.get::<_, u32>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut busy = db.prepare("SELECT starts_at, starts_at + duration_minutes * 60 FROM bookings
        WHERE provider_id=?1 AND status IN ('requested','accepted','confirmed') AND starts_at + duration_minutes * 60 > ?2")?;
    let occupied = busy
        .query_map(
            params![
                provider,
                today.and_time(chrono::NaiveTime::MIN).and_utc().timestamp()
            ],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut available = BTreeSet::new();
    for day in 1..=WINDOW_DAYS {
        // Advance local calendar dates first so spring and autumn changes never shift appointment times.
        let date = today + Days::new(day);
        for &(weekday, start, end) in &windows {
            if weekday != date.weekday().num_days_from_monday() {
                continue;
            }
            for hour in start.max(8)..end.min(20) {
                let Some(local) = date
                    .and_hms_opt(hour, 0, 0)
                    .and_then(|t| t.and_local_timezone(London).single())
                else {
                    continue;
                };
                let ts = local.timestamp();
                if !occupied.iter().any(|&(a, b)| ts < b && ts + 3600 > a) {
                    available.insert(ts);
                }
            }
        }
    }
    Ok(available)
}

fn fits(free: &BTreeSet<i64>, ts: i64, hours: i64) -> bool {
    (1..=3).contains(&hours) && (0..hours).all(|offset| free.contains(&(ts + 3600 * offset)))
}

fn london_today() -> NaiveDate {
    Utc::now().with_timezone(&London).date_naive()
}

fn when(ts: i64, zh: bool) -> String {
    let Some(utc) = DateTime::<Utc>::from_timestamp(ts, 0) else {
        return "–".into();
    };
    utc.with_timezone(&London)
        .format(if zh {
            "%-m月%-d日 %H:%M"
        } else {
            "%a %-d %b, %H:%M"
        })
        .to_string()
}

use crate::{Ctx, Fields, LOCATIONS, SERVICES, id, label, money, now};

fn offer(db: &Connection, provider: &str, c: &Ctx) -> Result<(i64, Vec<String>)> {
    let (rate,services):(i64,String)=db.query_row("SELECT hourly_rate_pence, services FROM providers WHERE user_id=?1 AND status='approved' AND university_approved AND EXISTS (SELECT 1 FROM users WHERE id=?1 AND verification='verified')",[provider],|r|Ok((r.get(0)?,r.get(1)?))).optional()?
        .context(c.t("This ambassador is unavailable.","该大使暂时无法接受预约。").to_owned())?;
    ensure!((0..=3500).contains(&rate), "Invalid rate");
    Ok((rate, serde_json::from_str(&services)?))
}

fn verified(db: &Connection, student: &str) -> Result<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM users WHERE id=?1 AND role='student' AND verification='verified')",[student],|r|r.get(0))?)
}

pub fn request_form(db: &Connection, c: &Ctx, provider: &str) -> Result<Markup> {
    let (rate, services) = offer(db, provider, c)?;
    let free = free_hours(db, provider, london_today())?;
    let ready = verified(db, &c.student)?;
    Ok(html! {
        section.card.stack {
            h2 { (c.t("Request a session","预约服务")) }
            @if !ready {
                p.notice { (c.t("Verify your account before booking.","预约前请先完成账户认证。")) " " a href="/user/setup" { (c.t("Go to setup","前往设置")) } }
            }
            @if free.is_empty() {
                p { (c.t("No free times in the next two weeks.","未来两周没有空闲时段。")) }
            } @else {
                form.stack method="post" action="/book/request" {
                    input type="hidden" name="provider" value=(provider);
                    input type="hidden" name="rate" value=(rate);
                    label { (c.t("What do you need help with?","需要哪项帮助？"))
                        select name="service" required {
                            @for svc in services {
                                option value=(&svc) { (label(SERVICES,&svc,c.zh)) }
                            }
                        }
                    }
                    label { (c.t("London time · duration · total","伦敦时间 · 时长 · 总价"))
                        select name="slot" required {
                            option value="" { (c.t("Choose a session","选择时段")) }
                            @for &start in &free {
                                @for h in 1..=3 {
                                    @if fits(&free,start,h) {
                                        option value=(format!("{start}_{h}")) {
                                            (when(start,c.zh)) " · " (h) (c.t("h","小时")) " · " (money(rate*h))
                                        }
                                    }
                                }
                            }
                        }
                    }
                    label { (c.t("Meeting point","见面地点"))
                        select name="location" required {
                            @for &(loc,en,zh) in LOCATIONS {
                                option value=(loc) { (c.t(en,zh)) }
                            }
                        }
                    }
                    label { (c.t("Message to the ambassador","给大使留言"))
                        textarea name="note" maxlength="600" rows="3" placeholder=(c.t("Leave out passport numbers, bank details and passwords.","请勿填写护照号码、银行信息或密码。")) {}
                    }
                    p.muted {
                        @if rate==0 { (c.t("Free session, no payment needed.","免费服务，无需付款。")) }
                        @else { (c.t("Pay only after the ambassador accepts.","大使接受后再付款。")) }
                    }
                    button disabled[!ready] { (c.t("Send request","发送预约申请")) }
                }
            }
        }
    })
}

// Run under BEGIN IMMEDIATE so another request cannot acquire the same slot during validation.
fn create(db: &Connection, c: &Ctx, f: &Fields) -> Result<String> {
    let provider = f.get("provider");
    let service = f.get("service");
    let location = f.get("location");
    let note = f.get("note").trim();
    let invalid = c.t("Check the booking details.", "请核对预约信息。");
    ensure!(
        verified(db, &c.student)?,
        "{}",
        c.t("Verify your account to book.", "请先认证账户。")
    );
    let (rate, services) = offer(db, provider, c)?;
    ensure!(
        f.get("rate").parse::<i64>().ok() == Some(rate),
        "{}",
        c.t(
            "The rate changed. Check the new price before booking.",
            "费用已变更，请重新确认。"
        )
    );
    ensure!(
        services.iter().any(|s| s == service)
            && SERVICES.iter().any(|s| s.0 == service)
            && LOCATIONS.iter().any(|l| l.0 == location)
            && note.chars().count() <= 600,
        "{invalid}"
    );
    let (ts, h) = f.get("slot").split_once('_').context(invalid.to_owned())?;
    let ts = ts.parse::<i64>().context(invalid.to_owned())?;
    let hours = h.parse::<i64>().context(invalid.to_owned())?;
    ensure!(
        fits(&free_hours(db, provider, london_today())?, ts, hours),
        "{}",
        c.t(
            "That time is unavailable. Choose another session.",
            "该时段不可用，请重新选择。"
        )
    );
    let total = rate * hours;
    let fee = (total + 2) / 4;
    let booking = format!("UB-{}", id());
    let payment = if total == 0 { "not_required" } else { "unpaid" };
    db.execute("INSERT INTO bookings (id,student_id,provider_id,service,starts_at,duration_minutes,location_id,note,
        hourly_rate_pence,total_pence,platform_fee_pence,provider_payout_pence,status,payment_status,payout_status,created_at)
        VALUES (?,?,?,?,?,?,?,?,?,?,?,?,'requested',?,'none',?)",
        params![booking,c.student,provider,service,ts,hours*60,location,note,rate,total,fee,total-fee,payment,now()])?;
    Ok(format!("/user/bookings/{booking}"))
}

pub fn action(db: &mut Connection, c: &Ctx, path: &str, f: &Fields) -> Result<String> {
    let student_action = matches!(
        path,
        "/book/request" | "/book/review" | "/book/pay" | "/book/cancel-student"
    );
    authorize(c, !student_action)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if path == "/book/request" {
        let target = create(&tx, c, f)?;
        tx.commit()?;
        return Ok(target);
    }
    let booking = f.get("id");
    let student = params![booking, c.student];
    let provider = params![booking, c.provider];
    // Owner and source state are checked in the mutation itself, including for stale browser tabs.
    let n=match path{
        "/book/accept"=>tx.execute("UPDATE bookings SET status=CASE WHEN total_pence=0 THEN 'confirmed' ELSE 'accepted' END
            WHERE id=?1 AND provider_id=?2 AND status='requested' AND EXISTS(SELECT 1 FROM providers WHERE user_id=?2 AND status='approved')",provider)?,
        "/book/decline"=>tx.execute("UPDATE bookings SET status='declined' WHERE id=?1 AND provider_id=?2 AND status='requested'",provider)?,
        "/book/complete"=>tx.execute("UPDATE bookings SET status='completed',completed_at=?3,
            payout_status=CASE WHEN provider_payout_pence>0 THEN 'pending' ELSE 'none' END
            WHERE id=?1 AND provider_id=?2 AND status='confirmed' AND payment_status IN ('paid','not_required')",params![booking,c.provider,now()])?,
        "/book/pay"=>tx.execute("UPDATE bookings SET status='confirmed',payment_status='paid',paid_at=?3
            WHERE id=?1 AND student_id=?2 AND status='accepted' AND payment_status='unpaid'",params![booking,c.student,now()])?,
        "/book/cancel-student"=>tx.execute("UPDATE bookings SET status='cancelled',cancelled_by='student',
            payment_status=CASE WHEN payment_status='paid' THEN 'refund_due' ELSE payment_status END
            WHERE id=?1 AND student_id=?2 AND status IN ('requested','accepted','confirmed')",student)?,
        "/book/cancel-provider"=>tx.execute("UPDATE bookings SET status='cancelled',cancelled_by='provider',
            payment_status=CASE WHEN payment_status='paid' THEN 'refund_due' ELSE payment_status END
            WHERE id=?1 AND provider_id=?2 AND status IN ('accepted','confirmed')",provider)?,
        "/book/review"=>{
            let rating=f.get("rating").parse::<i64>().unwrap_or(0);
            let comment=f.get("comment").trim();
            ensure!((1..=5).contains(&rating)&&comment.chars().count()<=1000,"{}",c.t("Check your rating and comment.","请核对评分和评价。"));
            tx.execute("INSERT INTO reviews(booking_id,student_id,provider_id,rating,comment,created_at)
                SELECT id,student_id,provider_id,?3,?4,?5 FROM bookings WHERE id=?1 AND student_id=?2 AND status='completed'
                ON CONFLICT(booking_id) DO NOTHING",params![booking,c.student,rating,comment,now()])?
        }
        _=>bail!("Unknown booking action"),
    };
    ensure!(
        n == 1,
        "{}",
        c.t(
            "Booking unavailable or already updated.",
            "预约不可用或已更新。"
        )
    );
    tx.commit()?;
    let side = if student_action { "user" } else { "provider" };
    Ok(format!("/{side}/bookings/{booking}"))
}

fn authorize(c: &Ctx, provider: bool) -> Result<()> {
    ensure!(
        c.signed_role.is_empty() || c.signed_role == if provider { "provider" } else { "student" },
        "{}",
        c.t("Switch accounts to access this page.", "请切换账户。")
    );
    Ok(())
}

pub fn has_day(db: &Connection, provider: &str, day: &str) -> Result<bool> {
    let Ok(date) = day.parse::<NaiveDate>() else {
        return Ok(false);
    };
    Ok(free_hours(db, provider, london_today())?.iter().any(|&ts| {
        DateTime::<Utc>::from_timestamp(ts, 0)
            .is_some_and(|dt| dt.with_timezone(&London).date_naive() == date)
    }))
}

const STATES: &[(&str, &str, &str)] = &[
    ("requested", "Awaiting response", "待回复"),
    ("accepted", "Awaiting payment", "待付款"),
    ("confirmed", "Confirmed", "已确认"),
    ("completed", "Completed", "已完成"),
    ("cancelled", "Cancelled", "已取消"),
    ("declined", "Declined", "已拒绝"),
];

struct Booking {
    id: String,
    provider: String,
    name: String,
    service: String,
    ts: i64,
    hours: i64,
    location: String,
    note: String,
    rate: i64,
    total: i64,
    fee: i64,
    payout: i64,
    status: String,
    payment: String,
    payout_status: String,
    rating: Option<i64>,
    comment: Option<String>,
}

fn rows(db: &Connection, c: &Ctx, provider: bool, booking: Option<&str>) -> Result<Vec<Booking>> {
    let mut stmt=db.prepare("SELECT b.id,b.provider_id,u.name,b.service,b.starts_at,b.duration_minutes/60,b.location_id,b.note,
            b.hourly_rate_pence,b.total_pence,b.platform_fee_pence,b.provider_payout_pence,b.status,b.payment_status,b.payout_status,
            r.rating,r.comment FROM bookings b
            JOIN users u ON u.id=CASE WHEN ?1 THEN b.student_id ELSE b.provider_id END
            LEFT JOIN reviews r ON r.booking_id=b.id
            WHERE CASE WHEN ?1 THEN b.provider_id ELSE b.student_id END=?2 AND (?3 IS NULL OR b.id=?3)
            ORDER BY b.starts_at")?;
    let owner = if provider { &c.provider } else { &c.student };
    Ok(stmt
        .query_map(params![provider, owner, booking], |r| {
            Ok(Booking {
                id: r.get(0)?,
                provider: r.get(1)?,
                name: r.get(2)?,
                service: r.get(3)?,
                ts: r.get(4)?,
                hours: r.get(5)?,
                location: r.get(6)?,
                note: r.get(7)?,
                rate: r.get(8)?,
                total: r.get(9)?,
                fee: r.get(10)?,
                payout: r.get(11)?,
                status: r.get(12)?,
                payment: r.get(13)?,
                payout_status: r.get(14)?,
                rating: r.get(15)?,
                comment: r.get(16)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

fn active(b: &Booking) -> bool {
    matches!(b.status.as_str(), "requested" | "accepted" | "confirmed")
}

fn decisions(c: &Ctx, b: &Booking, approved: bool) -> Markup {
    html! {
        form.row method="post" action="/book/accept" {
            input type="hidden" name="id" value=(&b.id);
            button disabled[!approved] { (c.t("Accept","接受")) }
            button.secondary formaction="/book/decline" { (c.t("Decline","拒绝")) }
        }
    }
}

fn summary(c: &Ctx, b: &Booking, provider: bool, detail: bool, approved: bool) -> Markup {
    let side = if provider { "provider" } else { "user" };
    html! {
        article.card.stack {
            div.row {
                h3 {
                    @if detail { (label(SERVICES,&b.service,c.zh)) }
                    @else { a href=(format!("/{side}/bookings/{}",b.id)) { (label(SERVICES,&b.service,c.zh)) " →" } }
                }
                span.badge { (label(STATES,&b.status,c.zh)) }
            }
            div {
                @if detail && !provider {
                    a href=(format!("/user/find/{}",b.provider)) { (&b.name) }
                } @else { strong { (&b.name) } }
                " · " (when(b.ts,c.zh)) (c.t(" UK · "," 英国时间 · ")) (b.hours) (c.t("h","小时"))
                p.muted { (label(LOCATIONS,&b.location,c.zh)) }
            }
            @if (detail || provider && b.status=="requested") && !b.note.is_empty() { p { "“" (&b.note) "”" } }
            @if detail && b.total>0 {
                p { (money(b.rate)) " × " (b.hours) (c.t("h","小时")) " = " (money(b.total)) }
                @if provider { p.muted { (c.t("Platform fee (25%)","平台费用（25%）")) " −" (money(b.fee)) } }
            }
            strong {
                @if b.total==0 { (c.t("Free","免费")) }
                @else if provider { (c.t("Your share · ","您的收入 · ")) (money(b.payout)) }
                @else { (c.t("Total · ","总价 · ")) (money(b.total)) }
            }
            @if provider && b.status=="requested" { (decisions(c,b,approved)) }
        }
    }
}

fn status_notice(db: &Connection, c: &Ctx, provider: bool) -> Result<(Markup, bool)> {
    let (status, note): (String, Option<String>) = if provider {
        db.query_row(
            "SELECT status,status_note FROM providers WHERE user_id=?1",
            [&c.provider],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or_default()
    } else {
        db.query_row(
            "SELECT verification,verification_note FROM users WHERE id=?1",
            [&c.student],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?
    };
    let message = match status.as_str() {
        "approved" | "verified" => return Ok((html! {}, true)),
        "pending" => c.t(
            "Your application is waiting for approval.",
            "您的申请正在审核中。",
        ),
        "rejected" => c.t(
            "Your application was declined. Check your details and submit again.",
            "您的申请未获通过，请检查资料并重新提交。",
        ),
        "suspended" => c.t(
            "Your profile is suspended. New requests cannot be accepted.",
            "您的资料已暂停，无法接受新预约。",
        ),
        _ if provider => c.t(
            "Set up your profile to start receiving bookings.",
            "请完成大使资料以开始接受预约。",
        ),
        _ => c.t(
            "Finish your account setup before booking.",
            "预约前请先完善账户资料。",
        ),
    };
    Ok((
        html! {
            div.notice { (message) " " (note.unwrap_or_default()) " "
                a href=(if provider{"/provider/setup"}else{"/user/setup"}) { (c.t("Setup","设置")) }
            }
        },
        false,
    ))
}

fn dashboard(c: &Ctx, bookings: &[Booking]) -> Markup {
    let payout = |state: &str| {
        money(
            bookings
                .iter()
                .filter(|b| b.payout_status == state)
                .map(|b| b.payout)
                .sum(),
        )
    };
    let count = bookings.iter().filter(|b| b.status == "completed").count();
    let scores: Vec<_> = bookings.iter().filter_map(|b| b.rating).collect();
    let average = if scores.is_empty() {
        "–".to_string()
    } else {
        format!(
            "{:.1}",
            scores.iter().sum::<i64>() as f64 / scores.len() as f64
        )
    };
    html! {
        div.grid {
            @for (title,value) in [(c.t("Paid out","已结算"),payout("paid")),(c.t("Pending payout","待结算"),payout("pending")),
                (c.t("Sessions completed","已完成服务"),count.to_string()),(c.t("Average rating","平均评分"),average)]{
                div.card { span.muted { (title) } h2 { (value) } }
            }
        }
    }
}

pub fn page(db: &Connection, c: &Ctx, path: &str, _f: &Fields) -> Result<Markup> {
    let provider = path == "/provider" || path.starts_with("/provider/bookings/");
    authorize(c, provider)?;
    let booking = path.strip_prefix(if provider {
        "/provider/bookings/"
    } else {
        "/user/bookings/"
    });
    ensure!(
        booking.is_some() || matches!(path, "/provider" | "/user/bookings"),
        "Unknown booking page"
    );
    let list = rows(db, c, provider, booking)?;
    let (notice, approved) = status_notice(db, c, provider)?;
    if booking.is_some() {
        let b = list
            .first()
            .context(c.t("Booking unavailable.", "未找到预约。").to_owned())?;
        return Ok(detail(c, b, provider, approved));
    }
    let requests = |b: &&Booking| provider && b.status == "requested";
    let upcoming: Vec<_> = list.iter().filter(|b| active(b) && !requests(b)).collect();
    let past: Vec<_> = list.iter().rev().filter(|b| !active(b)).collect();
    Ok(html! {
        div.stack {
            div.row {
                @if provider {
                    h1 { (c.t("Ambassador dashboard","大使工作台")) }
                    a.button.secondary href="/provider/setup" { (c.t("Edit profile","编辑资料")) }
                } @else {
                    h1 { (c.t("My bookings","我的预约")) }
                    a.button href="/user" { (c.t("Find an ambassador","寻找大使")) }
                }
            }
            (notice)
            @if provider {
                (dashboard(c,&list))
                h2 { (c.t("New requests","新预约申请")) }
                @if !list.iter().any(|b|b.status=="requested") { p.muted { (c.t("No new requests.","暂无新预约申请。")) } }
                @for b in list.iter().filter(requests) { (summary(c,b,true,false,approved)) }
            }
            h2 { (c.t("Upcoming sessions","即将开始的服务")) }
            @if upcoming.is_empty() { p.muted { (c.t("Nothing booked yet.","暂无预约。")) } }
            @for b in upcoming { (summary(c,b,provider,false,approved)) }
            @if !past.is_empty() {
                h2 { (c.t("History","历史记录")) }
                @for b in past { (summary(c,b,provider,false,approved)) }
            }
            @if !provider { a href="/user/consult" { (c.t("Ask a question for free →","免费咨询 →")) } }
        }
    })
}

fn detail(c: &Ctx, b: &Booking, provider: bool, approved: bool) -> Markup {
    html! {
        div.stack {
            a href=(if provider{"/provider"}else{"/user/bookings"}) { (c.t("← All bookings","← 全部预约")) }
            h1 { (c.t("Booking ","预约 ")) (&b.id) }
            (summary(c,b,provider,true,approved))
            @if !provider && b.status=="requested" {
                p.notice { (c.t("Waiting for the ambassador to respond.","等待大使回复。")) }
            }
            @if b.status=="accepted" {
                @if provider {
                    p.notice { (c.t("The slot is held until the student pays or the booking is cancelled.","时段已保留，等待学生付款或取消预约。")) }
                } @else {
                    form.card.stack method="post" action="/book/pay" {
                        input type="hidden" name="id" value=(&b.id);
                        h2 { (c.t("Pay to confirm your session","付款确认预约")) }
                        p { (c.t("Demo payment. No card will be charged.","模拟付款，不会实际扣款。")) }
                        button { (c.t("Pay ","支付 ")) (money(b.total)) (c.t(" (demo)","（模拟）")) }
                    }
                }
            }
            @if b.status=="confirmed" && provider {
                form.card.stack method="post" action="/book/complete" {
                    input type="hidden" name="id" value=(&b.id);
                    p { (c.t("Only mark it done after the session has taken place.","请在服务结束后确认完成。")) }
                    button { (c.t("Mark session as done","标记为已完成")) }
                }
            }
            @if b.status=="completed" {
                @if provider {
                    @if b.payout_status=="pending" { p.notice { (c.t("Payout pending","待结算")) } }
                    @if b.payout_status=="paid" { p.notice { (c.t("Paid out","已结算")) } }
                }
                @if let Some(rating)=b.rating {
                    section.card { h2 { (c.t("Review","评价")) " · " (rating) "/5" } p { (b.comment.as_deref().unwrap_or("")) } }
                } @else if !provider {
                    form.card.stack method="post" action="/book/review" {
                        input type="hidden" name="id" value=(&b.id);
                        h2 { (c.t("How was your session?","这次服务怎么样？")) }
                        label { (c.t("Rating","评分"))
                            select name="rating" required {
                                option value="" { "–" }
                                @for n in (1..=5).rev() { option value=(n) { (n) "/5" } }
                            }
                        }
                        label { (c.t("Comment","评价")) textarea name="comment" maxlength="1000" {} }
                        button { (c.t("Post review","提交评价")) }
                    }
                }
            }
            @if b.payment=="refund_due" { p.notice { (c.t("Refund pending","退款处理中")) } }
            @if b.payment=="refunded" { p.notice { (c.t("Refunded","已退款")) } }
            @if provider || b.status=="confirmed" {
                section.card {
                    h2 { (c.t("Before you meet","见面前须知")) }
                    ul {
                        @if provider {
                            li { (c.t("Meet only at the agreed public meeting point.","只在约定的公共地点见面。")) }
                            li { (c.t("Never handle cash, cards, passwords or codes. Never copy documents.","不得接触现金、银行卡、密码或验证码，不得复制文件。")) }
                            li { (c.t("Let the student make decisions and sign for themselves.","让学生自行决定和签字。")) }
                        } @else {
                            li { (c.t("Keep your documents and cards in your own hands.","请自行保管证件和银行卡。")) }
                            li { (c.t("Never share your PIN, passwords or one-time codes.","切勿透露密码或验证码。")) }
                            li { (c.t("If something feels wrong, leave and report it here.","如有异常，请离开并在此举报。")) }
                        }
                    }
                }
            }
            @if active(b) && (!provider || b.status!="requested") {
                details {
                    summary { (c.t("Cancel booking","取消预约")) }
                    form method="post" action=(if provider{"/book/cancel-provider"}else{"/book/cancel-student"}) {
                        input type="hidden" name="id" value=(&b.id);
                        button.danger { (c.t("Yes, cancel it","确定取消")) }
                    }
                }
            }
            @if !provider {
                @if matches!(b.status.as_str(),"declined"|"cancelled") {
                    a href="/user" { (c.t("Find another ambassador","寻找其他大使")) }
                }
                a href=(format!("/user/report?booking={}",b.id)) { (c.t("Report a problem","举报问题")) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike;

    fn fixture() -> Result<(Connection, Ctx)> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("schema.sql"))?;
        db.execute_batch(r#"
          INSERT INTO users(id,name,email,role,verification) VALUES
          ('s','Student','s@example.org','student','verified'),('p','Ambassador','p@example.org','provider','verified');
          INSERT INTO providers(user_id,status,university_approved,languages,services,hourly_rate_pence)
          VALUES ('p','approved',1,'["en"]','["banking"]',1201);
          INSERT INTO availability(provider_id,weekday,start_hour,end_hour) VALUES ('p',6,9,13);
        "#)?;
        let c = Ctx {
            student: "s".into(),
            provider: "p".into(),
            zh: false,
            token: String::new(),
            signed_role: String::new(),
        };
        Ok((db, c))
    }

    #[test]
    fn local_windows_across_clock_changes() -> Result<()> {
        let (db, _) = fixture()?;
        for (day, expected_hours) in [("2026-03-21", 167), ("2026-10-17", 169)] {
            let free = free_hours(&db, "p", day.parse()?)?;
            let slots: Vec<_> = free.iter().copied().collect();
            assert_eq!(slots.len(), 8);
            assert_eq!(slots[4] - slots[0], expected_hours * 3600);
            for &start in &[slots[0], slots[4]] {
                assert_eq!(
                    DateTime::<Utc>::from_timestamp(start, 0)
                        .unwrap()
                        .with_timezone(&London)
                        .hour(),
                    9
                );
                assert!(fits(&free, start, 3));
                assert!(!fits(&free, start, 4));
            }
            assert!(!fits(&free, slots[3], 2));
        }
        Ok(())
    }

    fn request(db: &Connection, rate: i64) -> Result<Fields> {
        let free = free_hours(db, "p", london_today())?;
        let start = free.first().unwrap();
        Ok(Fields::parse(&format!(
            "provider=p&rate={rate}&slot={start}_2&location=su&service=banking&note=%3Cx%3E"
        )))
    }

    #[test]
    fn paid_booking_is_guarded_and_reviewed_once() -> Result<()> {
        let (mut db, mut c) = fixture()?;
        let f = request(&db, 1201)?;
        let stale = request(&db, 1200)?;
        assert!(action(&mut db, &c, "/book/request", &stale).is_err());
        let detail = action(&mut db, &c, "/book/request", &f)?;
        assert!(action(&mut db, &c, "/book/request", &f).is_err());
        let key = detail.rsplit('/').next().unwrap();
        let update = Fields::parse(&format!("id={key}&rating=5&comment=Good"));
        let b = rows(&db, &c, false, Some(key))?.pop().unwrap();
        assert_eq!((b.total, b.fee, b.payout), (2402, 601, 1801));
        assert!(
            page(&db, &c, &detail, &update)?
                .into_string()
                .contains("&lt;x&gt;")
        );
        c.student = "other".into();
        assert!(page(&db, &c, &detail, &update).is_err());
        assert!(action(&mut db, &c, "/book/cancel-student", &update).is_err());
        c.student = "s".into();
        c.signed_role = "student".into();
        assert!(action(&mut db, &c, "/book/accept", &update).is_err());
        c.signed_role.clear();
        assert!(action(&mut db, &c, "/book/pay", &update).is_err());
        action(&mut db, &c, "/book/accept", &update)?;
        assert!(action(&mut db, &c, "/book/complete", &update).is_err());
        action(&mut db, &c, "/book/pay", &update)?;
        assert!(action(&mut db, &c, "/book/review", &update).is_err());
        action(&mut db, &c, "/book/complete", &update)?;
        action(&mut db, &c, "/book/review", &update)?;
        assert!(action(&mut db, &c, "/book/review", &update).is_err());
        let b = rows(&db, &c, true, None)?.pop().unwrap();
        assert_eq!(b.rating, Some(5));
        assert_eq!(b.payout_status, "pending");
        Ok(())
    }

    #[test]
    fn cancellation_frees_time_and_refunds_only_paid_sessions() -> Result<()> {
        let (mut db, c) = fixture()?;
        for rate in [1201, 0] {
            if rate == 0 {
                db.execute(
                    "UPDATE providers SET provider_type='staff',hourly_rate_pence=0",
                    [],
                )?;
            }
            let f = request(&db, rate)?;
            let path = action(&mut db, &c, "/book/request", &f)?;
            let key = path.rsplit('/').next().unwrap();
            let update = Fields::parse(&format!("id={key}"));
            action(&mut db, &c, "/book/accept", &update)?;
            if rate > 0 {
                action(&mut db, &c, "/book/pay", &update)?;
            }
            let b = rows(&db, &c, false, Some(key))?.pop().unwrap();
            assert_eq!(b.status, "confirmed");
            action(&mut db, &c, "/book/cancel-provider", &update)?;
            let b = rows(&db, &c, false, Some(key))?.pop().unwrap();
            assert_eq!(
                b.payment,
                if rate == 0 {
                    "not_required"
                } else {
                    "refund_due"
                }
            );
            assert!(fits(&free_hours(&db, "p", london_today())?, b.ts, 2));
        }
        Ok(())
    }
    #[test]
    fn eligibility_and_partial_overlap_are_rechecked_on_submit() -> Result<()> {
        let (mut db, mut c) = fixture()?;
        let f = request(&db, 1201)?;
        db.execute("UPDATE users SET verification='pending' WHERE id='s'", [])?;
        assert!(action(&mut db, &c, "/book/request", &f).is_err());
        db.execute("UPDATE users SET verification='verified' WHERE id='s'", [])?;
        let detail = action(&mut db, &c, "/book/request", &f)?;
        let key = detail.rsplit('/').next().unwrap();
        let update = Fields::parse(&format!("id={key}"));
        let b = rows(&db, &c, false, Some(key))?.pop().unwrap();
        let occupied = free_hours(&db, "p", london_today())?;
        assert!(!fits(&occupied, b.ts + 3600, 2));
        assert!(fits(&occupied, b.ts + 7200, 2));
        c.provider = "other".into();
        assert!(action(&mut db, &c, "/book/decline", &update).is_err());
        c.provider = "p".into();
        db.execute("UPDATE providers SET status='suspended'", [])?;
        assert!(action(&mut db, &c, "/book/accept", &update).is_err());
        action(&mut db, &c, "/book/decline", &update)?;
        assert!(fits(&free_hours(&db, "p", london_today())?, b.ts, 2));
        Ok(())
    }
}

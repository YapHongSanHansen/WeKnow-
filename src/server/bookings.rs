//! London scheduling, guarded state changes and booking data.
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Datelike, Days, NaiveDate, Timelike, Utc};
use chrono_tz::Europe::London;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeSet;

const WINDOW_DAYS: u64 = 14;

fn free_hours(db: &Connection, provider: &str, today: NaiveDate) -> Result<BTreeSet<i64>> {
    let mut stmt = db.prepare("SELECT weekday,start_hour,end_hour FROM availability WHERE provider_id=?1")?;
    let windows = stmt
        .query_map([provider], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, u32>(1)?, r.get::<_, u32>(2)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut busy = db.prepare("SELECT starts_at, starts_at + duration_minutes * 60 FROM bookings
        WHERE provider_id=?1 AND status IN ('requested','accepted','confirmed') AND starts_at + duration_minutes * 60 > ?2")?;
    let occupied = busy
        .query_map(params![provider, today.and_time(chrono::NaiveTime::MIN).and_utc().timestamp()], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })?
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
                let Some(local) = date.and_hms_opt(hour, 0, 0).and_then(|t| t.and_local_timezone(London).single())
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

pub fn london_today() -> NaiveDate {
    Utc::now().with_timezone(&London).date_naive()
}

/// "Wed 16 Dec" or "12月16日周三".
pub fn day_label(date: NaiveDate, zh: bool) -> String {
    if zh {
        let weekday = ["一", "二", "三", "四", "五", "六", "日"][date.weekday().num_days_from_monday() as usize];
        format!("{}月{}日周{weekday}", date.month(), date.day())
    } else {
        date.format("%a %-d %b").to_string()
    }
}
pub fn when(ts: i64, zh: bool) -> String {
    let Some(utc) = DateTime::<Utc>::from_timestamp(ts, 0) else {
        return "–".into();
    };
    let local = utc.with_timezone(&London);
    let separator = if zh { " " } else { ", " };
    format!("{}{separator}{}", day_label(local.date_naive(), zh), local.format("%H:%M"))
}

use super::{Ctx, Fields, LOCATIONS, SERVICES, id, missing, now};
use crate::model::{Booking, Bookings, Day};

fn offer(db: &Connection, provider: &str, c: &Ctx) -> Result<(i64, Vec<String>)> {
    let (rate,services):(i64,String)=db.query_row("SELECT hourly_rate_pence, services FROM providers WHERE user_id=?1 AND status='approved' AND university_approved AND EXISTS (SELECT 1 FROM users WHERE id=?1 AND verification='verified')",[provider],|r|Ok((r.get(0)?,r.get(1)?))).optional()?
        .context(c.t("This ambassador is unavailable.","该大使暂时无法接受预约。").to_owned())?;
    ensure!((0..=3500).contains(&rate), "Invalid rate");
    Ok((rate, serde_json::from_str(&services)?))
}

pub fn verified(db: &Connection, student: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM users WHERE id=?1 AND role='student' AND verification='verified')",
        [student],
        |r| r.get(0),
    )?)
}

/// Free hours grouped by London date.
pub fn days(db: &Connection, provider: &str, zh: bool) -> Result<Vec<Day>> {
    let mut days: Vec<Day> = vec![];
    for ts in free_hours(db, provider, london_today())? {
        let local = DateTime::<Utc>::from_timestamp(ts, 0).context("Invalid time")?.with_timezone(&London);
        let date = local.date_naive().to_string();
        if days.last().is_none_or(|d| d.date != date) {
            days.push(Day { date, label: day_label(local.date_naive(), zh), starts: vec![] });
        }
        if let Some(day) = days.last_mut() {
            day.starts.push((ts, local.hour()));
        }
    }
    Ok(days)
}

// Run under BEGIN IMMEDIATE so another request cannot acquire the same slot during validation.
fn create(db: &Connection, c: &Ctx, f: &Fields) -> Result<String> {
    let provider = f.get("provider");
    let service = f.get("service");
    let location = f.get("location");
    let note = f.get("note").trim();
    let invalid = c.t("Check the booking details.", "请核对预约信息。");
    ensure!(verified(db, &c.student)?, "{}", c.t("Verify your account to book.", "请先认证账户。"));
    let (rate, services) = offer(db, provider, c)?;
    ensure!(
        f.get("rate").parse::<i64>().ok() == Some(rate),
        "{}",
        c.t("The rate changed. Check the new price before booking.", "费用已变更，请重新确认。")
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
        c.t("That time is unavailable. Choose another session.", "该时段不可用，请重新选择。")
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
    let student_action = matches!(path, "/book/request" | "/book/review" | "/book/pay" | "/book/cancel-student");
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
    ensure!(n == 1, "{}", c.t("Booking unavailable or already updated.", "预约不可用或已更新。"));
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
        DateTime::<Utc>::from_timestamp(ts, 0).is_some_and(|dt| dt.with_timezone(&London).date_naive() == date)
    }))
}

fn rows(db: &Connection, c: &Ctx, provider: bool, booking: Option<&str>) -> Result<Vec<Booking>> {
    let mut stmt=db.prepare("SELECT b.id,u.id,u.name,b.service,b.starts_at,b.duration_minutes/60,b.location_id,b.note,
            b.hourly_rate_pence,b.total_pence,b.platform_fee_pence,b.provider_payout_pence,b.status,b.payment_status,b.payout_status,
            r.rating,coalesce(r.comment,''),u.verification='verified' FROM bookings b
            JOIN users u ON u.id=CASE WHEN ?1 THEN b.student_id ELSE b.provider_id END
            LEFT JOIN reviews r ON r.booking_id=b.id
            WHERE CASE WHEN ?1 THEN b.provider_id ELSE b.student_id END=?2 AND (?3 IS NULL OR b.id=?3)
            ORDER BY b.starts_at")?;
    let owner = if provider { &c.provider } else { &c.student };
    Ok(stmt
        .query_map(params![provider, owner, booking], |r| {
            Ok(Booking {
                id: r.get(0)?,
                other_id: r.get(1)?,
                other_name: r.get(2)?,
                service: r.get(3)?,
                when: when(r.get(4)?, c.zh),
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
                other_verified: r.get(17)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

/// The student's or ambassador's own bookings, soonest first.
pub fn list(db: &Connection, c: &Ctx, provider: bool) -> Result<Bookings> {
    c.only(if provider { "provider" } else { "student" })?;
    let owner = if provider { &c.provider } else { &c.student };
    let (name, status, note) = db.query_row(
        "SELECT u.name, CASE WHEN ?2 THEN ifnull(p.status,'') ELSE u.verification END,
        ifnull(CASE WHEN ?2 THEN p.status_note ELSE u.verification_note END,'')
        FROM users u LEFT JOIN providers p ON p.user_id=u.id WHERE u.id=?1",
        params![owner, provider],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let offer = if provider {
        let s = super::accounts::provider_setup(db, c)?;
        Some(crate::model::Offer { person: c.provider.clone(), services: s.services, windows: s.windows })
    } else {
        None
    };
    Ok(Bookings { name, status, note, list: rows(db, c, provider, None)?, offer })
}

/// One booking, only for the student or ambassador it belongs to.
pub fn one(db: &Connection, c: &Ctx, provider: bool, booking: &str) -> Result<Booking> {
    c.only(if provider { "provider" } else { "student" })?;
    rows(db, c, provider, Some(booking))?.pop().ok_or_else(|| missing(c.t("Booking unavailable.", "未找到预约。")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Result<(Connection, Ctx)> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("schema.sql"))?;
        db.execute_batch(
            r#"
          INSERT INTO users(id,name,email,role,verification) VALUES
          ('s','Student','s@example.org','student','verified'),('p','Ambassador','p@example.org','provider','verified');
          INSERT INTO providers(user_id,status,university_approved,languages,services,hourly_rate_pence)
          VALUES ('p','approved',1,'["en"]','["banking"]',1201);
          INSERT INTO availability(provider_id,weekday,start_hour,end_hour) VALUES ('p',6,9,13);
        "#,
        )?;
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
                assert_eq!(DateTime::<Utc>::from_timestamp(start, 0).unwrap().with_timezone(&London).hour(), 9);
                assert!(fits(&free, start, 3));
                assert!(!fits(&free, start, 4));
            }
            assert!(!fits(&free, slots[3], 2));
        }
        Ok(())
    }

    fn starts(db: &Connection, key: &str) -> Result<i64> {
        Ok(db.query_row("SELECT starts_at FROM bookings WHERE id=?", [key], |r| r.get(0))?)
    }

    fn request(db: &Connection, rate: i64) -> Result<Fields> {
        let free = free_hours(db, "p", london_today())?;
        let start = free.first().unwrap();
        Ok(Fields::parse(&format!("provider=p&rate={rate}&slot={start}_2&location=su&service=banking&note=%3Cx%3E")))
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
        assert_eq!(one(&db, &c, false, key)?.note, "<x>");
        c.student = "other".into();
        assert!(one(&db, &c, false, key).is_err());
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
                db.execute("UPDATE providers SET provider_type='staff',hourly_rate_pence=0", [])?;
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
            assert_eq!(b.payment, if rate == 0 { "not_required" } else { "refund_due" });
            assert!(fits(&free_hours(&db, "p", london_today())?, starts(&db, key)?, 2));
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
        let ts = starts(&db, key)?;
        let occupied = free_hours(&db, "p", london_today())?;
        assert!(!fits(&occupied, ts + 3600, 2));
        assert!(fits(&occupied, ts + 7200, 2));
        c.provider = "other".into();
        assert!(action(&mut db, &c, "/book/decline", &update).is_err());
        c.provider = "p".into();
        db.execute("UPDATE providers SET status='suspended'", [])?;
        assert!(action(&mut db, &c, "/book/accept", &update).is_err());
        action(&mut db, &c, "/book/decline", &update)?;
        assert!(fits(&free_hours(&db, "p", london_today())?, ts, 2));
        Ok(())
    }
}

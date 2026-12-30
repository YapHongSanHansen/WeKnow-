use super::{Ctx, Fields, bookings, config, directory, id, now};
use crate::model::{Account, AdminAccount, AdminAmbassador, AdminBooking, AdminReport, Booking, Overview, Stat, money};
use anyhow::{Result, bail, ensure};
use chrono::DateTime;
use rusqlite::{Connection, OptionalExtension, params};

const REPORT_STATES: [&str; 4] = ["open", "reviewing", "resolved", "dismissed"];
const CATEGORIES: [&str; 5] = ["misconduct", "fraud", "safety", "service", "other"];

fn date(unix: i64) -> String {
    DateTime::from_timestamp(unix, 0)
        .map(|d| d.with_timezone(&chrono_tz::Europe::London).format("%-d %b %Y").to_string())
        .unwrap_or_default()
}

pub fn overview(db: &Connection) -> Result<Overview> {
    let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0));
    let queue = [
        ("verifications", "Account verifications", count("SELECT count(*) FROM users WHERE verification='pending'")?),
        ("providers", "Ambassador applications", count("SELECT count(*) FROM providers WHERE status='pending'")?),
        ("reports", "Open reports", count("SELECT count(*) FROM reports WHERE status IN ('open','reviewing')")?),
        ("bookings", "Refunds due", count("SELECT count(*) FROM bookings WHERE payment_status='refund_due'")?),
    ];
    let approved = count("SELECT count(*) FROM providers WHERE status='approved'")?;
    let trained = count("SELECT count(*) FROM providers WHERE status='approved' AND training_completed")?;
    let avg: String = db.query_row(
        "SELECT CASE WHEN count(*)=0 THEN '–' ELSE printf('%.1f',avg(rating)) END FROM reviews",
        [],
        |r| r.get(0),
    )?;
    let groups = [
        (
            "People",
            [
                (
                    "Students registered",
                    count("SELECT count(*) FROM users WHERE role='student'")?.to_string(),
                    format!(
                        "{} verified",
                        count("SELECT count(*) FROM users WHERE role='student' AND verification='verified'")?
                    ),
                ),
                ("Ambassadors approved", approved.to_string(), "Pilot target of 20–30".into()),
                (
                    "Ambassadors trained",
                    format!("{}%", (trained * 100 + approved / 2) / approved.max(1)),
                    "Of approved ambassadors".into(),
                ),
                ("Average rating", avg, format!("{} reviews", count("SELECT count(*) FROM reviews")?)),
            ],
        ),
        (
            "Service",
            [
                (
                    "Free consultations",
                    count("SELECT count(*) FROM consult_events")?.to_string(),
                    format!("{} answered by AI", count("SELECT count(*) FROM consult_events WHERE source='ai'")?),
                ),
                (
                    "Sessions completed",
                    count("SELECT count(*) FROM bookings WHERE status='completed'")?.to_string(),
                    format!("{} total bookings", count("SELECT count(*) FROM bookings")?),
                ),
                (
                    "Sessions confirmed",
                    count("SELECT count(*) FROM bookings WHERE status='confirmed'")?.to_string(),
                    "Upcoming".into(),
                ),
                (
                    "Awaiting response or payment",
                    count("SELECT count(*) FROM bookings WHERE status IN ('requested','accepted')")?.to_string(),
                    String::new(),
                ),
            ],
        ),
        (
            "Money",
            [
                (
                    "Paid by students",
                    money(count("SELECT coalesce(sum(total_pence),0) FROM bookings WHERE payment_status='paid'")?),
                    String::new(),
                ),
                (
                    "Platform share",
                    money(count(
                        "SELECT coalesce(sum(platform_fee_pence),0) FROM bookings WHERE payment_status='paid'",
                    )?),
                    "25% of each session".into(),
                ),
                (
                    "Payouts pending",
                    money(count(
                        "SELECT coalesce(sum(provider_payout_pence),0) FROM bookings WHERE payout_status='pending'",
                    )?),
                    String::new(),
                ),
                (
                    "Payouts paid",
                    money(count(
                        "SELECT coalesce(sum(provider_payout_pence),0) FROM bookings WHERE payout_status='paid'",
                    )?),
                    String::new(),
                ),
            ],
        ),
    ];
    let stats = |items: [(&str, String, String); 4]| {
        items.map(|(label, value, note)| Stat { label: label.into(), value, note }).to_vec()
    };
    Ok(Overview {
        queue: queue.map(|(page, label, n)| (format!("/admin/{page}"), label.into(), n)).to_vec(),
        groups: groups.map(|(title, items)| (title.into(), stats(items))).to_vec(),
        can_reset: config().demo,
    })
}

pub fn verifications(db: &Connection) -> Result<Vec<AdminAccount>> {
    let mut q = db.prepare(
        "SELECT id,name,email,role,gender,ifnull(college,''),verification,ifnull(verification_note,''),
        email_confirmed,id_card_submitted,created_at FROM users
        WHERE role!='admin' AND verification!='unverified'
        ORDER BY verification='pending' DESC,created_at DESC",
    )?;
    let rows = q.query_map([], |r| {
        Ok(AdminAccount {
            account: Account {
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
            },
            created: date(r.get(10)?),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn providers(db: &Connection) -> Result<Vec<AdminAmbassador>> {
    directory::everyone(db)?
        .into_iter()
        .map(|person| {
            let (email, note) = db.query_row(
                "SELECT u.email,ifnull(p.status_note,'') FROM users u JOIN providers p ON p.user_id=u.id WHERE u.id=?",
                [&person.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            Ok(AdminAmbassador { windows: directory::windows(db, &person.id)?, person, email, note })
        })
        .collect()
}

pub fn all_bookings(db: &Connection) -> Result<Vec<AdminBooking>> {
    let mut q = db.prepare(
        "SELECT b.id,p.id,p.name,p.verification='verified',b.service,b.starts_at,b.duration_minutes/60,b.location_id,
        b.hourly_rate_pence,b.total_pence,b.platform_fee_pence,b.provider_payout_pence,b.status,b.payment_status,
        b.payout_status,s.name FROM bookings b JOIN users s ON b.student_id=s.id JOIN users p ON b.provider_id=p.id
        ORDER BY b.starts_at DESC",
    )?;
    let rows = q.query_map([], |r| {
        Ok(AdminBooking {
            booking: Booking {
                id: r.get(0)?,
                other_id: r.get(1)?,
                other_name: r.get(2)?,
                other_verified: r.get(3)?,
                service: r.get(4)?,
                when: bookings::when(r.get(5)?, false),
                hours: r.get(6)?,
                location: r.get(7)?,
                note: String::new(),
                rate: r.get(8)?,
                total: r.get(9)?,
                fee: r.get(10)?,
                payout: r.get(11)?,
                status: r.get(12)?,
                payment: r.get(13)?,
                payout_status: r.get(14)?,
                rating: None,
                comment: String::new(),
            },
            student: r.get(15)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn reports(db: &Connection) -> Result<Vec<AdminReport>> {
    let mut q = db.prepare(
        "SELECT r.id,r.category,r.description,r.status,ifnull(r.admin_note,''),r.created_at,s.name,
        ifnull(r.provider_id,''),ifnull(u.name,''),ifnull(p.status,''),ifnull(r.booking_id,'')
        FROM reports r JOIN users s ON s.id=r.reporter_id LEFT JOIN users u ON u.id=r.provider_id
        LEFT JOIN providers p ON p.user_id=r.provider_id ORDER BY r.created_at DESC",
    )?;
    let rows = q.query_map([], |r| {
        Ok(AdminReport {
            id: r.get(0)?,
            category: r.get(1)?,
            description: r.get(2)?,
            status: r.get(3)?,
            admin_note: r.get(4)?,
            created: date(r.get(5)?),
            reporter: r.get(6)?,
            provider_id: r.get(7)?,
            provider: r.get(8)?,
            provider_status: r.get(9)?,
            booking: r.get(10)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// (booking id, ambassador name) for a report about one of the student's own bookings.
pub fn report_subject(db: &Connection, c: &Ctx, booking: &str) -> Result<Option<(String, String)>> {
    c.only("student")?;
    Ok(db
        .query_row(
            "SELECT b.id,u.name FROM bookings b JOIN users u ON u.id=b.provider_id WHERE b.student_id=? AND b.id=?",
            params![c.student, booking],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

/// Saves a student's report and returns its reference.
pub fn submit_report(db: &Connection, c: &Ctx, f: &Fields) -> Result<String> {
    c.only("student")?;
    let category = f.get("category");
    let description = f.get("description").trim();
    ensure!(CATEGORIES.contains(&category), "Invalid category");
    ensure!(
        (20..=2000).contains(&description.chars().count()),
        "{}",
        c.t("Use 20 to 2,000 characters.", "请填写20至2000个字符。")
    );
    let reference = format!("RP-{}", id());
    let booking = f.get("bookingId");
    let changed = db.execute(
        "INSERT INTO reports(id,reporter_id,booking_id,provider_id,category,description)
         SELECT ?1,u.id,b.id,b.provider_id,?2,?3 FROM users u
         LEFT JOIN bookings b ON b.id=?4 AND b.student_id=u.id
         WHERE u.id=?5 AND u.role='student' AND (?4='' OR b.id IS NOT NULL)",
        params![reference, category, description, booking, c.student],
    )?;
    ensure!(changed == 1, "Invalid booking");
    Ok(reference)
}

pub fn action(db: &mut Connection, path: &str, f: &Fields) -> Result<()> {
    let key = f.get("id");
    let note: String = f.get("note").trim().chars().take(300).collect();
    let changed=match path {
        "/admin/reset"=>{
            ensure!(!f.get("confirm").is_empty(),"Confirm reset first");
            super::db::reset(db)?;
            return Ok(())
        },
        "/admin/verify"=>match f.get("decision"){
                "approve"=>db.execute("UPDATE users SET verification='verified',verification_note=NULL WHERE id=? AND verification='pending'",[key])?,
                "reject"=>db.execute("UPDATE users SET verification='rejected',verification_note=coalesce(nullif(?,''),'Details did not match') WHERE id=? AND verification='pending'",params![note,key])?,
                _=>bail!("Invalid decision")
        },
        "/admin/provider"=>match f.get("decision"){
                "approve"=>{
                    ensure!(!f.get("universityApproved").is_empty(),"University approval required");
                    ensure!(db.query_row("SELECT EXISTS(SELECT 1 FROM users WHERE id=? AND verification='verified' AND role='provider')",[key],|r|r.get::<_,bool>(0))?,"Verify the ambassador account before listing");
                    db.execute("UPDATE providers SET status='approved',university_approved=1,training_completed=?,status_note=NULL WHERE user_id=? AND status='pending'",params![!f.get("trainingCompleted").is_empty(),key])?
                },
                "reject"=>db.execute("UPDATE providers SET status='rejected',status_note=nullif(?,'') WHERE user_id=? AND status='pending'",params![note,key])?,
                "suspend"=>db.execute("UPDATE providers SET status='suspended',status_note=nullif(?,'') WHERE user_id=? AND status='approved'",params![note,key])?,
                "reinstate"=>db.execute("UPDATE providers SET status='approved',status_note=NULL WHERE user_id=? AND status='suspended' AND university_approved",[key])?,
                decision @ ("train"|"untrain")=>db.execute("UPDATE providers SET training_completed=? WHERE user_id=? AND status IN ('approved','suspended')",params![decision=="train",key])?,
                _=>bail!("Invalid decision")
        },
        "/admin/refund"=>db.execute("UPDATE bookings SET payment_status='refunded' WHERE id=? AND payment_status='refund_due'",[key])?,
        "/admin/payout"=>db.execute("UPDATE bookings SET payout_status='paid' WHERE id=? AND payout_status='pending'",[key])?,
        "/admin/report"=>{
            let status=f.get("status");
            ensure!(REPORT_STATES.contains(&status),"Invalid status");
            let comment:String=f.get("adminNote").trim().chars().take(1000).collect();
            db.execute("UPDATE reports SET status=?1,admin_note=nullif(?2,''),
                acknowledged_at=CASE WHEN ?1='open' THEN acknowledged_at ELSE coalesce(acknowledged_at,?3) END,
                resolved_at=CASE WHEN ?1 IN ('resolved','dismissed') THEN coalesce(resolved_at,?3) END WHERE id=?4",
                params![status,comment,now(),key])?
        },
        _=>bail!("Invalid action")
    };
    ensure!(changed == 1, "Record missing or already changed");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Result<(Connection, Ctx)> {
        let mut db = Connection::open_in_memory()?;
        crate::server::db::init(&mut db)?;
        let c = Ctx {
            student: "stu-mei".into(),
            provider: "prov-xinyi".into(),
            token: String::new(),
            signed_role: String::new(),
            zh: false,
        };
        Ok((db, c))
    }
    #[test]
    fn every_queue_loads() -> Result<()> {
        let (db, _) = fixture()?;
        assert_eq!(verifications(&db)?[0].account.verification, "pending");
        assert_eq!(providers(&db)?.len(), 9);
        assert_eq!(all_bookings(&db)?.len(), 16);
        assert_eq!(reports(&db)?.len(), 2);
        Ok(())
    }
    #[test]
    fn ownership_and_report_transitions() -> Result<()> {
        let (mut db, mut c) = fixture()?;
        let form = Fields::parse("bookingId=UB-DEMO09&category=service&description=Booking+was+cancelled+on+arrival.");
        assert!(submit_report(&db, &c, &form).is_err());
        c.student = "stu-tong".into();
        let key = submit_report(&db, &c, &form)?;
        for status in ["reviewing", "resolved", "open"] {
            let fields = Fields::parse(&format!("id={key}&status={status}"));
            action(&mut db, "/admin/report", &fields)?;
            let result = db.query_row(
                "SELECT acknowledged_at IS NOT NULL,resolved_at IS NOT NULL FROM reports WHERE id=?",
                [&key],
                |r| Ok((r.get::<_, bool>(0)?, r.get::<_, bool>(1)?)),
            )?;
            assert_eq!(result, (true, status == "resolved"));
        }
        Ok(())
    }
    #[test]
    fn payout_guard() -> Result<()> {
        let (mut db, _) = fixture()?;
        let booking: String =
            db.query_row("SELECT id FROM bookings WHERE payout_status='pending' LIMIT 1", [], |r| r.get(0))?;
        let f = Fields::parse(&format!("id={booking}"));
        assert!(action(&mut db, "/admin/refund", &f).is_err());
        action(&mut db, "/admin/payout", &f)?;
        assert!(action(&mut db, "/admin/payout", &f).is_err());
        Ok(())
    }
}

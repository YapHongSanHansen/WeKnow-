use crate::{Ctx, Fields, LANGUAGES, SERVICES, id, label, money, now};
use anyhow::{Result, bail, ensure};
use chrono::DateTime;
use maud::{Markup, html};
use rusqlite::{Connection, OptionalExtension, Row, params};

const REPORT_STATES: [&str; 4] = ["open", "reviewing", "resolved", "dismissed"];
const CATEGORIES: [&str; 5] = ["misconduct", "fraud", "safety", "service", "other"];

fn date(unix: i64) -> String {
    DateTime::from_timestamp(unix, 0)
        .map(|d| {
            d.with_timezone(&chrono_tz::Europe::London)
                .format("%d %b %Y, %H:%M %Z")
                .to_string()
        })
        .unwrap_or_default()
}
fn entry(row: &Row<'_>, key: &str) -> rusqlite::Result<String> {
    Ok(row.get::<_, Option<String>>(key)?.unwrap_or_default())
}
fn item_id(id: &str) -> Markup {
    html! { input type="hidden" name="id" value=(id); }
}
fn labels(list: &[(&str, &str, &str)], json: &str) -> Result<String> {
    Ok(serde_json::from_str::<Vec<String>>(json)?
        .iter()
        .map(|id| label(list, id, false))
        .collect::<Vec<_>>()
        .join(", "))
}

// Admin routes are authorized by the central router. Student report checks ownership here.
pub fn page(db: &Connection, c: &Ctx, path: &str, f: &Fields) -> Result<Markup> {
    match path {
        "/admin" => overview(db),
        "/admin/verifications" => verifications(db),
        "/admin/providers" => providers(db),
        "/admin/bookings" => bookings(db),
        "/admin/reports" => reports(db),
        "/user/report" => student_report(db, c, f),
        _ => bail!("Unknown page"),
    }
}

fn overview(db: &Connection) -> Result<Markup> {
    let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0));
    let queue = [
        (
            "verifications",
            "Account verifications",
            count("SELECT count(*) FROM users WHERE verification='pending'")?,
        ),
        (
            "providers",
            "Ambassador applications",
            count("SELECT count(*) FROM providers WHERE status='pending'")?,
        ),
        (
            "reports",
            "Open reports",
            count("SELECT count(*) FROM reports WHERE status IN ('open','reviewing')")?,
        ),
        (
            "bookings",
            "Refunds due",
            count("SELECT count(*) FROM bookings WHERE payment_status='refund_due'")?,
        ),
    ];
    let approved = count("SELECT count(*) FROM providers WHERE status='approved'")?;
    let trained =
        count("SELECT count(*) FROM providers WHERE status='approved' AND training_completed")?;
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
                        count(
                            "SELECT count(*) FROM users WHERE role='student' AND verification='verified'"
                        )?
                    ),
                ),
                (
                    "Ambassadors approved",
                    approved.to_string(),
                    "Pilot target of 20–30".into(),
                ),
                (
                    "Ambassadors trained",
                    format!("{}%", (trained * 100 + approved / 2) / approved.max(1)),
                    "Of approved ambassadors".into(),
                ),
                (
                    "Average rating",
                    avg,
                    format!("{} reviews", count("SELECT count(*) FROM reviews")?),
                ),
            ],
        ),
        (
            "Service",
            [
                (
                    "Free consultations",
                    count("SELECT count(*) FROM consult_events")?.to_string(),
                    format!(
                        "{} answered by AI",
                        count("SELECT count(*) FROM consult_events WHERE source='ai'")?
                    ),
                ),
                (
                    "Sessions completed",
                    count("SELECT count(*) FROM bookings WHERE status='completed'")?.to_string(),
                    format!("{} total bookings", count("SELECT count(*) FROM bookings")?),
                ),
                (
                    "Sessions confirmed",
                    count("SELECT count(*) FROM bookings WHERE status='confirmed'")?.to_string(),
                    String::new(),
                ),
                (
                    "Awaiting response or payment",
                    count(
                        "SELECT count(*) FROM bookings WHERE status IN ('requested','accepted')",
                    )?
                    .to_string(),
                    String::new(),
                ),
            ],
        ),
        (
            "Money",
            [
                (
                    "Paid by students",
                    money(count(
                        "SELECT coalesce(sum(total_pence),0) FROM bookings WHERE payment_status='paid'",
                    )?),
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
    Ok(html! {
        h1{"Overview"}
        h2{"Needs attention"}
        div.grid{
            @for (slug,title,total) in queue {
                a.card href={"/admin/"(slug)}{ strong{(total)} p{(title)" →"} }
            }
        }
        @for (title,items) in groups {
            h2{(title)}
            div.grid{
                @for (name,value,note) in items {
                    div.card{ (name) h2{(value)} small.muted{(note)} }
                }
            }
        }
        p.muted{"Payments and payouts are simulated."}
        details.card{
            summary{"Reset demo data"}
            form method="post" action="/admin/reset"{
                label{ input type="checkbox" name="confirm" required; " Delete all accounts, sessions and activity in this demo database and restore the original examples." }
                button.danger{"Reset demo data"}
            }
        }
    })
}

fn verifications(db: &Connection) -> Result<Markup> {
    let mut query=db.prepare("SELECT * FROM users WHERE role!='admin' AND verification!='unverified' ORDER BY verification='pending' DESC,created_at DESC")?;
    let mut rows = query.query([])?;
    Ok(html! {
        h1{"Account verifications"}
        p.notice{"The pilot records whether an ID card was selected. No photo is uploaded or reviewed."}
        div.stack{
            @while let Some(r)=rows.next()? {
                @let status=entry(r,"verification")?;
                article.card{
                    span.badge{(status)} h2{(entry(r,"name")?)}
                    p{(entry(r,"email")?)" · "(entry(r,"role")?)" · "(entry(r,"college")?)}
                    @if status=="pending"{
                        p{"Submitted "(date(r.get("created_at")?))}
                        p{(if r.get("email_confirmed")? {"✓"}else{"×"})" University email · "
                            (if r.get("id_card_submitted")? {"✓"}else{"×"})" ID card selected"}
                        form.row method="post" action="/admin/verify"{
                            (item_id(&entry(r,"id")?))
                            button name="decision" value="approve"{"Approve"}
                            input name="note" aria-label="Reason for rejection" placeholder="Reason for rejection" maxlength="300";
                            button.danger name="decision" value="reject"{"Reject"}
                        }
                    } @else {small{(entry(r,"verification_note")?)}}
                }
            }
        }
    })
}

fn providers(db: &Connection) -> Result<Markup> {
    let mut query=db.prepare("SELECT p.*,u.name,u.email,u.verification FROM providers p JOIN users u ON p.user_id=u.id ORDER BY status='pending' DESC,status='rejected',name")?;
    let mut rows = query.query([])?;
    Ok(html! {
        h1{"Ambassadors"}
        p.muted{"Check university approval before listing a new ambassador."}
        div.stack{
            @while let Some(r)=rows.next()? {
                @let status=entry(r,"status")?;
                @let trained:bool=r.get("training_completed")?;
                @let user_id=entry(r,"user_id")?;
                article.card{
                    span.badge{(status)} h2{(entry(r,"name")?)" · "(money(r.get("hourly_rate_pence")?))"/h"}
                    p{(entry(r,"email")?)" · "(entry(r,"verification")?)" · "(entry(r,"study_level")?)" · "(entry(r,"course")?)}
                    @for field in ["headline_en","headline_zh","bio_en","bio_zh","status_note"]{
                        @let val=entry(r,field)?;
                        @if !val.is_empty(){p{(val)}}
                    }
                    p{(labels(LANGUAGES,&entry(r,"languages")?)?)" · "(labels(SERVICES,&entry(r,"services")?)?)}
                    @if status=="pending" && entry(r,"verification")?!="verified"{
                        a href="/admin/verifications"{"Verify the account before listing"}
                    } @else if status=="pending"{
                        form.row method="post" action="/admin/provider"{
                            (item_id(&user_id))
                            label{input type="checkbox" name="universityApproved" required; " University approval confirmed"}
                            label{input type="checkbox" name="trainingCompleted" checked[trained]; " Training completed"}
                            button name="decision" value="approve"{"Approve and list"}
                        }
                        form.row method="post" action="/admin/provider"{
                            (item_id(&user_id))
                            input name="note" maxlength="300" aria-label="Reason for rejection" placeholder="Reason for rejection";
                            button.danger name="decision" value="reject"{"Reject"}
                        }
                    } @else if status!="rejected"{
                        form.row method="post" action="/admin/provider"{
                            (item_id(&user_id))
                            @if trained{button.secondary name="decision" value="untrain"{"Undo training completion"}}
                            @else{button name="decision" value="train"{"Mark training complete"}}
                            @if status=="approved"{button.danger name="decision" value="suspend"{"Suspend"}}
                            @else{button name="decision" value="reinstate"{"Reinstate"}}
                        }
                    }
                }
            }
        }
    })
}

fn bookings(db: &Connection) -> Result<Markup> {
    let mut query=db.prepare("SELECT b.*,s.name student,p.name ambassador FROM bookings b JOIN users s ON b.student_id=s.id JOIN users p ON b.provider_id=p.id ORDER BY b.starts_at DESC")?;
    let mut rows = query.query([])?;
    Ok(html! {
        h1{"Bookings and payouts"}
        p.muted{"Payments are simulated. Marking a payout or refund changes only its record."}
        div.card style="overflow-x:auto"{
            table{
                thead{tr{@for title in ["Booking","People","Status","Total","Platform 25%","Ambassador 75%","Payment","Payout"]{th scope="col"{(title)}}}}
                tbody{
                    @while let Some(r)=rows.next()?{
                        @let booking=entry(r,"id")?;
                        @let payment=entry(r,"payment_status")?;
                        @let payout=entry(r,"payout_status")?;
                        tr{
                            td{strong{(booking)} br; (label(SERVICES,&entry(r,"service")?,false)) br; small{(date(r.get("starts_at")?))}}
                            td{(entry(r,"student")?) br; "with "(entry(r,"ambassador")?)}
                            td{(entry(r,"status")?)}
                            @for field in ["total_pence","platform_fee_pence","provider_payout_pence"]{td{(money(r.get(field)?))}}
                            td{(payment.replace('_'," ")) @if payment=="refund_due"{form method="post" action="/admin/refund"{(item_id(&booking)) button{"Mark refunded"}}}}
                            td{(payout) @if payout=="pending"{form method="post" action="/admin/payout"{(item_id(&booking)) button{"Mark paid"}}}}
                        }
                    }
                }
            }
        }
    })
}

fn reports(db: &Connection) -> Result<Markup> {
    let mut query=db.prepare("SELECT r.*,s.name student,u.name ambassador,p.status provider_status FROM reports r JOIN users s ON s.id=r.reporter_id LEFT JOIN users u ON u.id=r.provider_id LEFT JOIN providers p ON p.user_id=r.provider_id ORDER BY r.created_at DESC")?;
    let mut rows = query.query([])?;
    let categories = &crate::safety::GUIDE["en"]["report"]["categories"];
    Ok(html! {
        h1{"Reports"}
        div.stack{
            @let mut any=false;
            @while let Some(r)=rows.next()?{
                @let report=entry(r,"id")?;
                @let status=entry(r,"status")?;
                @let provider=entry(r,"provider_status")?;
                @let category={any=true;entry(r,"category")?};

                article.card{
                    span.badge{(status)} h2{(categories[&category].as_str().unwrap_or(&category))}
                    p.muted{(report)" · "(date(r.get("created_at")?))" · "(entry(r,"student")?)
                        @if !provider.is_empty(){" · "(entry(r,"booking_id")?)" with "(entry(r,"ambassador")?)}
                    }
                    p{(entry(r,"description")?)}
                    form.row method="post" action="/admin/report"{
                        (item_id(&report))
                        label{"Status" select name="status"{@for s in REPORT_STATES{option selected[s==status] value=(s){(s)}}}}
                        label{"Admin note" textarea name="adminNote" rows="2" maxlength="1000"{(entry(r,"admin_note")?)}}
                        button{"Update report"}
                    }
                    @if provider=="approved"{
                        form.row method="post" action="/admin/provider"{
                            (item_id(&entry(r,"provider_id")?))
                            input type="hidden" name="note" value={"Suspended while report "(report)" is reviewed"};
                            button.danger name="decision" value="suspend"{"Suspend ambassador"}
                            small{"Hide from search and block new bookings."}
                        }
                    } @else if provider=="suspended"{p{"Ambassador suspended"}}
                }
            }
            @if !any{p{"No reports yet."}}
        }
    })
}

fn student_report(db: &Connection, c: &Ctx, f: &Fields) -> Result<Markup> {
    let t = &crate::safety::GUIDE[c.t("en", "zh")]["report"];
    let text = |key: &str| t[key].as_str().unwrap_or_default();
    let sent = f.get("sent");
    if !sent.is_empty()
        && db.query_row(
            "SELECT EXISTS(SELECT 1 FROM reports WHERE reporter_id=? AND id=?)",
            params![c.student, sent],
            |r| r.get::<_, bool>(0),
        )?
    {
        return Ok(html! {
            h1{(text("sentTitle"))} p{(text("sentBody").replace("{id}",sent))}
            a.button href="/user/bookings"{(text("backHome"))}
        });
    }
    let booking = f.get("booking");
    let name:Option<String>=db.query_row("SELECT u.name FROM bookings b JOIN users u ON u.id=b.provider_id WHERE b.student_id=? AND b.id=?",params![c.student,booking],|r|r.get(0)).optional()?;
    Ok(html! {
        h1{(text("title"))} p{(text("subtitle"))}
        form.card.stack method="post" action="/user/report"{
            @if let Some(name)=name{
                strong{(text("about").replace("{id}",booking).replace("{name}",&name))}
                input type="hidden" name="bookingId" value=(booking);
            }
            label{(text("category")) select name="category" required{
                @for key in CATEGORIES{option value=(key){(t["categories"][key].as_str().unwrap_or(key))}}
            }}
            label{(text("description")) textarea name="description" required minlength="20" maxlength="2000" rows="6"{}}
            small{(text("descriptionHint"))}
            button{(text("submit"))}
        }
    })
}

fn submit_report(db: &Connection, c: &Ctx, f: &Fields) -> Result<String> {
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
    Ok(format!("/user/report?sent={reference}"))
}

pub fn action(db: &mut Connection, c: &Ctx, path: &str, f: &Fields) -> Result<String> {
    let key = f.get("id");
    let note: String = f.get("note").trim().chars().take(300).collect();
    let (changed,location)=match path {
        "/user/report"=>return submit_report(db,c,f),
        "/admin/reset"=>{
            ensure!(!f.get("confirm").is_empty(),"Confirm reset first");
            crate::db::reset(db)?;
            return Ok("/admin".into())
        },
        "/admin/verify"=>{
            let n=match f.get("decision"){
                "approve"=>db.execute("UPDATE users SET verification='verified',verification_note=NULL WHERE id=? AND verification='pending'",[key])?,
                "reject"=>db.execute("UPDATE users SET verification='rejected',verification_note=coalesce(nullif(?,''),'Details did not match') WHERE id=? AND verification='pending'",params![note,key])?,
                _=>bail!("Invalid decision")
            };
            (n,"/admin/verifications")
        },
        "/admin/provider"=>{
            let n=match f.get("decision"){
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
            };
            (n,"/admin/providers")
        },
        "/admin/refund"=>(db.execute("UPDATE bookings SET payment_status='refunded' WHERE id=? AND payment_status='refund_due'",[key])?,"/admin/bookings"),
        "/admin/payout"=>(db.execute("UPDATE bookings SET payout_status='paid' WHERE id=? AND payout_status='pending'",[key])?,"/admin/bookings"),
        "/admin/report"=>{
            let status=f.get("status");
            ensure!(REPORT_STATES.contains(&status),"Invalid status");
            let comment:String=f.get("adminNote").trim().chars().take(1000).collect();
            let n=db.execute("UPDATE reports SET status=?1,admin_note=nullif(?2,''),
                acknowledged_at=CASE WHEN ?1='open' THEN acknowledged_at ELSE coalesce(acknowledged_at,?3) END,
                resolved_at=CASE WHEN ?1 IN ('resolved','dismissed') THEN coalesce(resolved_at,?3) END WHERE id=?4",
                params![status,comment,now(),key])?;
            (n,"/admin/reports")
        },
        _=>bail!("Invalid action")
    };
    ensure!(changed == 1, "Record missing or already changed");
    Ok(location.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Result<(Connection, Ctx)> {
        let mut db = Connection::open_in_memory()?;
        crate::db::init(&mut db)?;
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
    fn render_all_queues() -> Result<()> {
        let (db, c) = fixture()?;
        for path in [
            "/admin",
            "/admin/bookings",
            "/admin/verifications",
            "/admin/providers",
            "/admin/reports",
            "/user/report",
        ] {
            assert!(
                page(&db, &c, path, &Fields::parse(""))?
                    .into_string()
                    .contains("<h1>")
            );
        }
        Ok(())
    }
    #[test]
    fn ownership_and_report_transitions() -> Result<()> {
        let (mut db, mut c) = fixture()?;
        let form = Fields::parse(
            "bookingId=UB-DEMO09&category=service&description=Booking+was+cancelled+on+arrival.",
        );
        assert!(submit_report(&db, &c, &form).is_err());
        c.student = "stu-tong".into();
        let url = submit_report(&db, &c, &form)?;
        let key = url.split_once("sent=").unwrap().1;
        for status in ["reviewing", "resolved", "open"] {
            let fields = Fields::parse(&format!("id={key}&status={status}"));
            action(&mut db, &c, "/admin/report", &fields)?;
            let result=db.query_row("SELECT acknowledged_at IS NOT NULL,resolved_at IS NOT NULL FROM reports WHERE id=?",[key],|r|Ok((r.get::<_,bool>(0)?,r.get::<_,bool>(1)?)))?;
            assert_eq!(result, (true, status == "resolved"));
        }
        Ok(())
    }
    #[test]
    fn payout_guard() -> Result<()> {
        let (mut db, c) = fixture()?;
        let booking: String = db.query_row(
            "SELECT id FROM bookings WHERE payout_status='pending' LIMIT 1",
            [],
            |r| r.get(0),
        )?;
        let f = Fields::parse(&format!("id={booking}"));
        assert!(action(&mut db, &c, "/admin/refund", &f).is_err());
        action(&mut db, &c, "/admin/payout", &f)?;
        assert!(action(&mut db, &c, "/admin/payout", &f).is_err());
        Ok(())
    }
}

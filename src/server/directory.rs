use super::*;
use crate::model::{Ambassador, Directory, Filter, Profile, Review, Window};
use chrono::Days;

const SELECT: &str = "SELECT u.id,u.name,p.course,coalesce(u.college,''),p.study_level,u.gender,
    CASE WHEN ?1 AND p.headline_zh<>'' THEN p.headline_zh ELSE coalesce(nullif(p.headline_en,''),p.headline_zh) END,
    CASE WHEN ?1 AND p.bio_zh<>'' THEN p.bio_zh ELSE coalesce(nullif(p.bio_en,''),p.bio_zh) END,
    p.hourly_rate_pence,p.languages,p.services,p.status,p.provider_type,p.university_approved,p.training_completed,
    u.verification='verified',avg(r.rating),count(r.id)
    FROM users u JOIN providers p ON u.id=p.user_id LEFT JOIN reviews r ON r.provider_id=u.id";

fn query(db: &Connection, rest: &str, params: impl rusqlite::Params) -> Result<Vec<Ambassador>> {
    let mut q = db.prepare(&format!("{SELECT} {rest}"))?;
    let mut rows = q.query(params)?;
    let mut people = vec![];
    while let Some(r) = rows.next()? {
        people.push(Ambassador {
            id: r.get(0)?,
            name: r.get(1)?,
            course: r.get(2)?,
            college: r.get(3)?,
            level: r.get(4)?,
            gender: r.get(5)?,
            headline: r.get(6)?,
            bio: r.get(7)?,
            rate: r.get(8)?,
            languages: serde_json::from_str(&r.get::<_, String>(9)?)?,
            services: serde_json::from_str(&r.get::<_, String>(10)?)?,
            status: r.get(11)?,
            kind: r.get(12)?,
            approved: r.get(13)?,
            trained: r.get(14)?,
            verified: r.get(15)?,
            rating: r.get(16)?,
            reviews: r.get(17)?,
        });
    }
    Ok(people)
}

/// Every ambassador who can be booked, best rated first.
fn listed(db: &Connection, zh: bool) -> Result<Vec<Ambassador>> {
    query(
        db,
        "WHERE p.status='approved' AND p.university_approved AND u.verification='verified'
        GROUP BY u.id ORDER BY coalesce(avg(r.rating),0) DESC,count(r.id) DESC,u.name",
        [zh],
    )
}
/// Every ambassador in any state, for the admin area.
pub fn everyone(db: &Connection) -> Result<Vec<Ambassador>> {
    query(db, "GROUP BY u.id ORDER BY p.status='pending' DESC,p.status='rejected',u.name", [false])
}
pub fn windows(db: &Connection, provider: &str) -> Result<Vec<Window>> {
    let mut q = db.prepare(
        "SELECT weekday,start_hour,end_hour FROM availability WHERE provider_id=? ORDER BY weekday,start_hour",
    )?;
    let rows = q.query_map([provider], |r| Ok(Window { weekday: r.get(0)?, start: r.get(1)?, end: r.get(2)? }))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn list(db: &Connection, c: &Ctx, f: &Filter) -> Result<Directory> {
    let degree = f.degree.trim().to_lowercase();
    let max = f.max.parse::<i64>().unwrap_or(0);
    let today = bookings::london_today();
    let days: Vec<_> =
        (1..=14).map(|i| today + Days::new(i)).map(|d| (d.to_string(), bookings::day_label(d, c.zh))).collect();
    let by_day = days.iter().any(|(d, _)| *d == f.day);
    let is = |wanted: &str, value: &str| wanted.is_empty() || wanted == value;
    let has = |wanted: &str, values: &[String]| wanted.is_empty() || values.iter().any(|v| v == wanted);
    let mut people = vec![];
    for a in listed(db, c.zh)? {
        if is(stage(&f.level), stage(&a.level))
            && is(&f.gender, &a.gender)
            && has(&f.service, &a.services)
            && has(&f.language, &a.languages)
            && a.course.to_lowercase().contains(&degree)
            && (max <= 0 || a.rate <= max)
            && (!by_day || bookings::has_day(db, &a.id, &f.day)?)
        {
            people.push(a);
        }
    }
    if f.sort == "price" {
        people.sort_by_key(|a| a.rate);
    }
    let needs_setup = c.signed_role != "provider"
        && db.query_row(
            "SELECT verification IN ('unverified','rejected') FROM users WHERE id=?",
            [&c.student],
            |r| r.get(0),
        )?;
    Ok(Directory { people, days, needs_setup })
}

pub fn featured(db: &Connection, c: &Ctx) -> Result<Vec<Ambassador>> {
    let mut people = listed(db, c.zh)?;
    people.retain(|a| a.rating.is_some());
    people.truncate(2);
    Ok(people)
}

pub fn profile(db: &Connection, c: &Ctx, id: &str) -> Result<Profile> {
    // A suspended ambassador keeps a profile page but cannot be booked.
    let person = query(
        db,
        "WHERE u.id=?2 AND p.status IN ('approved','suspended') AND p.university_approved
        AND u.verification='verified' GROUP BY u.id",
        (c.zh, id),
    )?
    .pop()
    .ok_or_else(|| missing(c.t("Profile unavailable", "未找到该大使")))?;
    let mut q = db.prepare(
        "SELECT u.name,r.rating,r.comment,r.created_at FROM reviews r JOIN users u ON u.id=r.student_id
        WHERE r.provider_id=? ORDER BY r.created_at DESC",
    )?;
    let reviews = q
        .query_map([id], |r| {
            let name: String = r.get(0)?;
            let created: i64 = r.get(3)?;
            Ok(Review {
                // First part of the name only: reviews are public.
                name: name.split(' ').next().unwrap_or_default().into(),
                rating: r.get(1)?,
                comment: r.get(2)?,
                date: chrono::DateTime::from_timestamp(created, 0)
                    .map(|d| d.format(if c.zh { "%Y年%-m月%-d日" } else { "%-d %b %Y" }).to_string())
                    .unwrap_or_default(),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let days = if person.status == "approved" { bookings::days(db, id, c.zh)? } else { vec![] };
    Ok(Profile {
        windows: windows(db, id)?,
        reviews,
        days,
        can_book: c.signed_role != "provider" && bookings::verified(db, &c.student)?,
        person,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_and_visibility() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db::init(&mut db)?;
        let c = Ctx { student: "stu-mei".into(), ..Ctx::default() };
        let names =
            |f: Filter| -> Result<Vec<String>> { Ok(list(&db, &c, &f)?.people.into_iter().map(|p| p.id).collect()) };
        assert_eq!(names(Filter::default())?.len(), 8);
        assert_eq!(names(Filter { level: "postgraduate".into(), ..Filter::default() })?.len(), 3);
        assert_eq!(names(Filter { level: "undergraduate".into(), ..Filter::default() })?.len(), 4);
        assert_eq!(names(Filter { degree: " LAW ".into(), ..Filter::default() })?, ["prov-yutong"]);
        assert_eq!(names(Filter { sort: "price".into(), ..Filter::default() })?[0], "prov-emma");
        assert!(profile(&db, &c, "prov-yang").is_err(), "pending profiles are not public");
        db.execute("UPDATE providers SET status='suspended' WHERE user_id='prov-xinyi'", [])?;
        assert!(profile(&db, &c, "prov-xinyi")?.days.is_empty());
        assert!(!list(&db, &c, &Filter::default())?.people.iter().any(|p| p.id == "prov-xinyi"));
        Ok(())
    }
}

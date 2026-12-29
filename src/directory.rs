use crate::*;
use chrono::{Days, Utc};
use chrono_tz::Europe::London;
use maud::Markup;

struct Ambassador {
    id: String,
    name: String,
    course: String,
    college: String,
    level: String,
    gender: String,
    headline: String,
    bio: String,
    rate: i64,
    languages: Vec<String>,
    services: Vec<String>,
    approved: bool,
    trained: bool,
    verified: bool,
    rating: f64,
    count: i64,
}
fn load(db: &Connection, c: &Ctx, provider: &str) -> Result<Vec<Ambassador>> {
    let mut q = db.prepare(
        "SELECT u.id,u.name,p.course,coalesce(u.college,''),p.study_level,u.gender,
 CASE WHEN ?1 AND p.headline_zh<>'' THEN p.headline_zh ELSE coalesce(nullif(p.headline_en,''),p.headline_zh) END,
 CASE WHEN ?1 AND p.bio_zh<>'' THEN p.bio_zh ELSE coalesce(nullif(p.bio_en,''),p.bio_zh) END,
 p.hourly_rate_pence,p.languages,p.services,p.university_approved,p.training_completed,
 u.verification='verified',coalesce(avg(r.rating),0.0),count(r.id)
 FROM users u JOIN providers p ON u.id=p.user_id LEFT JOIN reviews r ON r.provider_id=u.id
 WHERE p.status='approved' AND p.university_approved AND u.verification='verified' AND (?2='' OR u.id=?2) GROUP BY u.id ORDER BY 15 DESC,16 DESC,u.name",
    )?;
    let mut rows = q.query((c.zh, provider))?;
    let mut result = vec![];
    while let Some(r) = rows.next()? {
        result.push(Ambassador {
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
            approved: r.get(11)?,
            trained: r.get(12)?,
            verified: r.get(13)?,
            rating: r.get(14)?,
            count: r.get(15)?,
        });
    }
    Ok(result)
}
fn intro(a: &Ambassador, c: &Ctx) -> Markup {
    let initials: String = a
        .name
        .split_whitespace()
        .take(2)
        .filter_map(|w| w.chars().next())
        .collect();
    html! {
    div.row{span.avatar{(initials)} div{strong{(&a.name)} @if a.verified{span.check title=(c.t("Verified","已认证")){" ✓"}}
    div.muted{(label(LEVELS,&a.level,c.zh))" · "(&a.course)}}}
    div.row{strong{ @if a.rate==0{(c.t("Free","免费"))}@else{(money(a.rate))(c.t("/h","/小时"))}}
    @if a.count>0 {span.rating{(format!("★ {:.1} ({})",a.rating,a.count))}} @else {span.badge{(c.t("New","新加入"))}}
    }
    div{(&a.headline)}
    div.muted{(a.languages.iter().map(|s|label(LANGUAGES,s,c.zh)).collect::<Vec<_>>().join(" · "))}
    div.row{@for svc in &a.services{span.badge{(label(SERVICES,svc,c.zh))}}}
    }
}
pub fn list(db: &Connection, c: &Ctx, f: &Fields) -> Result<Markup> {
    let mut people = vec![];
    let degree = f.get("degree").trim().to_lowercase();
    let max = f.get("max").parse::<i64>().unwrap_or(0);
    let today = Utc::now().with_timezone(&London).date_naive();
    let days: Vec<_> = (1..=14)
        .map(|i| (today + Days::new(i)).to_string())
        .collect();
    let day = f.get("day");
    for a in load(db, c, "")? {
        let fits = |key: &str, v: &str| f.get(key).is_empty() || f.get(key) == v;
        let has =
            |key: &str, v: &Vec<String>| f.get(key).is_empty() || v.iter().any(|x| x == f.get(key));
        if fits("level", &a.level)
            && fits("gender", &a.gender)
            && a.course.to_lowercase().contains(&degree)
            && has("service", &a.services)
            && has("language", &a.languages)
            && (max <= 0 || a.rate <= max)
            && (!days.iter().any(|d| d == day) || bookings::has_day(db, &a.id, day)?)
        {
            people.push(a)
        }
    }
    if f.get("sort") == "price" {
        people.sort_by_key(|a| a.rate)
    }
    let setup: bool = db.query_row(
        "SELECT verification IN ('unverified','rejected') FROM users WHERE id=?",
        [&c.student],
        |r| r.get(0),
    )?;
    Ok(html! {
    h1{(c.t("Find an ambassador","寻找向导"))}
    @if setup {p.notice{a href="/user/setup"{(c.t("Complete your profile to request a session","请先完成个人资料再预约"))}}}
    form.card.stack method="get"{
    div.filters{
    @for (key,name,items) in [("level",c.t("Study level","在读阶段"),LEVELS),("language",c.t("Language","语言"),LANGUAGES),("service",c.t("Service","服务"),SERVICES),("gender",c.t("Gender","性别"),GENDERS)]{
    label{(name) select name=(key){option value=""{(c.t("Any","不限"))} @for &(id,en,zh) in items{option value=(id) selected[f.get(key)==id]{(c.t(en,zh))}}}}}
    label{(c.t("Degree","专业")) input name="degree" maxlength="60" value=(f.get("degree")) placeholder=(c.t("Any","不限"));}
    label{(c.t("Day in London","伦敦日期")) select name="day"{option value=""{(c.t("Any","不限"))} @for d in &days{option selected[d==day]{(d)}}}}
    label{(c.t("Max per hour","每小时上限")) select name="max"{option value=""{(c.t("Any","不限"))}@for p in [1500,1800,2000,2500]{option value=(p) selected[p==max]{(money(p))}}}}
    label{(c.t("Sort by","排序")) select name="sort"{option value="rating"{(c.t("Top rated","评分最高"))} option value="price" selected[f.get("sort")=="price"]{(c.t("Lowest rate","价格最低"))}}}
    }
    div.row{button{(c.t("Apply filters","筛选"))}a href="/user"{(c.t("Clear","重置"))}}
    }
    h2{(people.len())(c.t(" ambassadors"," 位向导"))}
    @if people.is_empty(){p{(c.t("Try another date or remove a filter.","请更换日期或减少筛选条件。"))}}
    div.grid{@for a in people{a.card.stack.person href=(format!("/user/find/{}",a.id)){(intro(&a,c)) strong{(c.t("View times →","查看时间 →"))}}}}
    })
}
pub fn profile(db: &Connection, c: &Ctx, id: &str) -> Result<Markup> {
    ensure!(!id.is_empty(), "Missing profile");
    let a = load(db, c, id)?
        .pop()
        .ok_or_else(|| anyhow::anyhow!("Profile unavailable"))?;
    let mut times=db.prepare("SELECT weekday,start_hour,end_hour FROM availability WHERE provider_id=? ORDER BY weekday,start_hour")?;
    let windows = times.query_map([id], |r| {
        Ok((
            r.get::<_, usize>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    let mut reviews=db.prepare("SELECT rating,comment,date(created_at,'unixepoch') FROM reviews WHERE provider_id=? ORDER BY created_at DESC")?;
    let lines = reviews.query_map([id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    Ok(html! {
    a href="/user"{(c.t("← All ambassadors","← 所有向导"))}
    div.split{div.stack{
    section.card.stack{(intro(&a,c)) p{(&a.bio)} div.muted{(&a.college)}
    div.row{@if a.approved{span.badge{(c.t("University approved","学校已批准"))}} @if a.trained{span.badge{(c.t("Training completed","已完成培训"))}}}}
    section.card{h2{(c.t("Weekly hours in London","每周服务时间（伦敦）"))}
    @for w in windows{@let (d,start,end)=w?;div{(label(WEEKDAYS,&d.to_string(),c.zh))(format!("  {start:02}:00 – {end:02}:00"))}}}
    section.card{h2{(c.t("Student reviews","学生评价"))}
    @if a.count==0{(c.t("No reviews yet","暂无评价"))}
    @for row in lines{@let (score,text,date)=row?;p{strong{"★ "(score)}" · "(date) br;(text)}}}
    a href="/user/report"{(c.t("Report a concern","举报问题"))}
    }(bookings::request_form(db,c,id)?)}
    })
}

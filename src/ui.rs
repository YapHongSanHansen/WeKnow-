use crate::*;
use maud::{DOCTYPE, Markup};

pub fn is_demo(uid: &str, role: &str) -> bool {
    match role {
        "student" => [
            "stu-mei", "stu-tong", "stu-jing", "stu-hao", "stu-yu", "stu-new",
        ]
        .contains(&uid),
        "provider" => [
            "prov-xinyi",
            "prov-jiahao",
            "prov-yutong",
            "prov-lei",
            "prov-weiling",
            "prov-zixuan",
            "prov-ruoxi",
            "prov-emma",
            "prov-yang",
            "prov-new",
        ]
        .contains(&uid),
        _ => false,
    }
}
pub fn landing(c: &Ctx) -> Response {
    Html(c.t(include_str!("web/en.html"), include_str!("web/zh.html"))).into_response()
}

fn account(db: &Connection, c: &Ctx, provider: bool) -> Result<Markup> {
    let (role, uid) = if provider {
        ("provider", &c.provider)
    } else {
        ("student", &c.student)
    };
    if !c.signed_role.is_empty() {
        let me = if c.signed_role == "provider" {
            &c.provider
        } else {
            &c.student
        };
        let name: String = db.query_row("SELECT name FROM users WHERE id=?", [me], |r| r.get(0))?;
        return Ok(
            html! {form.row method="post" action="/auth/signout"{(name) button.secondary{(c.t("Sign out","退出登录"))}}},
        );
    }
    let mut stmt = db.prepare("SELECT id,name FROM users WHERE role=? ORDER BY name")?;
    let accounts = stmt.query_map([role], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    Ok(html! {
    form.row method="post" action="/demo"{
    input type="hidden" name="role" value=(role);
    label.row{(c.t("Viewing as","当前身份")) select name="chosen"{
    @for pair in accounts{@let (id,name)=pair?; @if is_demo(&id,role){option value=(&id) selected[&id==uid]{(name)}}}
    }}
    button.secondary{(c.t("Switch","切换"))}
    a href="/signin"{(c.t("Sign in","登录"))}
    }
    })
}

pub fn layout(db: &Connection, c: &Ctx, path: &str, content: Markup) -> Result<Markup> {
    let admin = path.starts_with("/admin");
    let provider = path.starts_with("/provider");
    let links = if admin {
        vec![
            ("/admin", "Overview"),
            ("/admin/verifications", "Verifications"),
            ("/admin/providers", "Ambassadors"),
            ("/admin/bookings", "Bookings"),
            ("/admin/reports", "Reports"),
        ]
    } else if provider {
        vec![
            ("/provider", c.t("Dashboard", "工作台")),
            (
                "/provider/setup",
                c.t("Profile & availability", "个人资料与时间"),
            ),
        ]
    } else {
        vec![
            ("/user", c.t("Ambassadors", "向导")),
            ("/user/bookings", c.t("My bookings", "我的预约")),
            ("/user/consult", c.t("Free consultation", "免费咨询")),
            ("/user/safety", c.t("Safety guide", "安全指南")),
            ("/user/report", c.t("Report", "举报")),
            ("/user/setup", c.t("My account", "个人资料")),
        ]
    };
    Ok(html! {
    (DOCTYPE) html lang=(c.t("en","zh")){head{meta charset="UTF-8";meta name="viewport" content="width=device-width, initial-scale=1";title{"UniBridge · "(links.iter().find(|(url,_)|*url==path).map_or("Durham",|(_,title)|*title))}link rel="stylesheet" href="/style.css";}
    body{
    header.top{div.wrap.row{
    a.logo href="/"{"UniBridge"}
    a href="/user"{(c.t("Students","学生"))}
    a href="/provider"{(c.t("Ambassadors","向导"))}
    a href="/admin"{"Admin"}
    @if !admin{form method="post" action="/language"{input type="hidden" name="back" value=(path);button.secondary{(c.t("中文","EN"))}}}
    }}
    div.wrap{p.muted{(c.t("Local pilot · Demo accounts, verification and payments","本地演示 · 模拟账户、身份认证与支付"))}
    @if !admin && !path.starts_with("/signin"){(account(db,c,provider)?)}
    nav.row{@for (url,title) in links{a.active[path.split('?').next()==Some(url)] href=(url){(title)}}}}
    main.stack{(content)}
    footer.wrap{(c.t("Independent student-led pilot. In an emergency call 999.","学生自主发起的试点项目。紧急情况请拨打 999。"))}
    }}
    })
}

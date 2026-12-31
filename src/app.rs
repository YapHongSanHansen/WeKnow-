//! The document, header, navigation and routes.
use crate::{api, components::*, model::*, pages::*};
use leptos::{form::ActionForm, prelude::*};
#[cfg(feature = "ssr")]
use leptos_meta::MetaTags;
use leptos_meta::{Html, Stylesheet, Title, provide_meta_context};
use leptos_router::{
    SsrMode,
    components::{Outlet, ParentRoute, Route, Router, Routes},
    hooks::use_location,
    path,
};

#[cfg(feature = "ssr")]
pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html class="h-full antialiased">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <meta
                    name="description"
                    content="Verified senior students and staff help new international students settle in safely. Free anti-fraud consultation."
                />
                <link rel="icon" href="/favicon.ico" />
                <link rel="preload" href="/fonts/geist-latin.woff2" r#as="font" r#type="font/woff2" crossorigin="" />
                <AutoReload options=options.clone() />
                <HydrationScripts options />
                <MetaTags />
            </head>
            <body class="flex min-h-full flex-col">
                <App />
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    provide_context(Refresh(RwSignal::new(0)));
    // Async rendering sends each page complete, with its final status code, so it is readable
    // before (or without) the browser code.
    view! {
        <Stylesheet id="leptos" href="/pkg/unibridge.css" />
        <Title formatter=|text: String| if text.is_empty() { "UniBridge".into() } else { format!("{text} · UniBridge") } />
        <Router>
            <Frame>
                <Routes fallback=NotFound>
                    <Route path=path!("/") view=landing::Landing ssr=SsrMode::Async />
                    <Route path=path!("/signin") view=signin::SignInPage ssr=SsrMode::Async />
                    <ParentRoute path=path!("/user") view=Outlet ssr=SsrMode::Async>
                        <Route path=path!("") view=user::DirectoryPage ssr=SsrMode::Async />
                        <Route path=path!("/find/:id") view=user::ProfilePage ssr=SsrMode::Async />
                        <Route path=path!("/bookings") view=user::BookingsPage ssr=SsrMode::Async />
                        <Route path=path!("/bookings/:id") view=user::BookingPage ssr=SsrMode::Async />
                        <Route path=path!("/consult") view=user::ConsultPage ssr=SsrMode::Async />
                        <Route path=path!("/safety") view=user::SafetyPage ssr=SsrMode::Async />
                        <Route path=path!("/setup") view=user::SetupPage ssr=SsrMode::Async />
                        <Route path=path!("/report") view=user::ReportPage ssr=SsrMode::Async />
                    </ParentRoute>
                    <ParentRoute path=path!("/provider") view=Outlet ssr=SsrMode::Async>
                        <Route path=path!("") view=provider::DashboardPage ssr=SsrMode::Async />
                        <Route path=path!("/setup") view=provider::SetupPage ssr=SsrMode::Async />
                        <Route path=path!("/offer") view=provider::OfferPage ssr=SsrMode::Async />
                        <Route path=path!("/bookings/:id") view=provider::BookingPage ssr=SsrMode::Async />
                    </ParentRoute>
                    <ParentRoute path=path!("/admin") view=Outlet ssr=SsrMode::Async>
                        <Route path=path!("") view=admin::OverviewPage ssr=SsrMode::Async />
                        <Route path=path!("/verifications") view=admin::VerificationsPage ssr=SsrMode::Async />
                        <Route path=path!("/providers") view=admin::AmbassadorsPage ssr=SsrMode::Async />
                        <Route path=path!("/bookings") view=admin::BookingsPage ssr=SsrMode::Async />
                        <Route path=path!("/reports") view=admin::ReportsPage ssr=SsrMode::Async />
                    </ParentRoute>
                </Routes>
            </Frame>
        </Router>
    }
}

#[component]
fn NotFound() -> impl IntoView {
    #[cfg(feature = "ssr")]
    if let Some(options) = use_context::<leptos_axum::ResponseOptions>() {
        options.set_status(axum::http::StatusCode::NOT_FOUND);
    }
    view! {
        <Title text="Not found" />
        <div class="mx-auto w-full max-w-3xl px-4 py-10">
            {empty(
                "search-x",
                "We couldn't find that page · 找不到这个页面",
                None,
                view! { <a href="/" class=btn("primary", "")>"Home · 首页"</a> }.into_any(),
            )}
        </div>
    }
}

fn area(path: &str) -> &'static str {
    ["/user", "/provider", "/admin"]
        .into_iter()
        .find(|a| path == *a || path.starts_with(&format!("{a}/")))
        .unwrap_or("")
}

/// Header, area bar and footer around the current page.
#[component]
fn Frame(children: Children) -> impl IntoView {
    let refresh = expect_context::<Refresh>().0;
    let path = use_location().pathname;
    // Also reloads on navigation: signing in or out moves to another page.
    let session =
        Resource::new(move || (refresh.get(), area(&path.get()), path.get() == "/signin"), |_| api::get_session());
    view! {
        <Transition fallback=|| view! { <div class="h-24 border-b"></div> }>
            {move || Suspend::new(async move { session.await.map(|s| top(s, path)).unwrap_or_else(|e| failed(&e)) })}
        </Transition>
        <main class="flex-1">{children()}</main>
        <Transition>
            {move || Suspend::new(async move {
                let t = session.await.map(|s| s.lang).unwrap_or_default().t();
                view! {
                    <footer class="mt-12 border-t">
                        <div class="mx-auto max-w-6xl space-y-1 px-4 py-6 text-sm text-muted-foreground sm:px-6">
                            <p>{t.footer.line1}</p>
                            <p>{t.footer.line2}</p>
                        </div>
                    </footer>
                }
            })}
        </Transition>
    }
}

/// (address, text, only when the address matches exactly, other address that also counts)
type Tab = (&'static str, &'static str, bool, &'static str);
fn tabs(name: &str, items: Vec<Tab>, path: Memo<String>, class: &str) -> AnyView {
    view! {
        <nav aria-label=name.to_owned() class=format!("flex gap-1 overflow-x-auto {class}")>
            {items
                .into_iter()
                .map(|(href, text, exact, also)| {
                    let active = move || {
                        path.with(|p| {
                            p == href || (!exact && p.starts_with(href)) || (!also.is_empty() && p.starts_with(also))
                        })
                    };
                    view! {
                        <a
                            href=href
                            aria-current=move || active().then_some("page")
                            class=move || {
                                format!(
                                    "inline-flex h-10 shrink-0 items-center rounded-lg px-3 text-sm font-medium transition-colors {}",
                                    if active() {
                                        "bg-accent text-accent-foreground"
                                    } else {
                                        "text-muted-foreground hover:bg-muted hover:text-foreground"
                                    },
                                )
                            }
                        >
                            {text}
                        </a>
                    }
                })
                .collect_view()}
        </nav>
    }
    .into_any()
}

pub fn logo() -> AnyView {
    view! {
        <a href="/" class="flex items-center gap-2 font-heading text-xl font-semibold">
            <svg viewBox="0 0 32 32" class="size-7 text-primary" aria-hidden="true">
                <path d="M3 22c4-10 22-10 26 0" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round"></path>
                <path d="M3 25h26M10 16.5V25M16 14.6V25M22 16.5V25" stroke="currentColor" stroke-width="2" stroke-linecap="round"></path>
            </svg>
            "UniBridge"
        </a>
    }
    .into_any()
}

fn top(s: Session, path: Memo<String>) -> AnyView {
    let t = s.lang.t();
    let set_lang = action::<api::SetLang, _>();
    let html_lang = if s.lang.zh() { "zh-Hans" } else { "en" };
    let other = if s.lang.zh() { "en" } else { "zh" };
    let mut areas = vec![("/user", t.areas.user, false, ""), ("/provider", t.areas.provider, false, "")];
    if !s.public {
        areas.push(("/admin", t.areas.admin, false, ""));
    }
    view! {
        <Html attr:lang=html_lang />
        <p class="flex items-center justify-center gap-2 bg-highlight/50 px-4 py-1.5 text-center text-xs font-medium text-highlight-foreground dark:bg-highlight/15 dark:text-highlight">
            {icon("flask-conical", "size-3.5")} {if s.public { t.demo.public_banner } else { t.demo.banner }}
        </p>
        <header class="sticky top-0 z-40 border-b bg-background/90 backdrop-blur">
            <div class="mx-auto flex min-h-16 max-w-6xl flex-wrap items-center gap-x-4 gap-y-1 px-4 py-2 sm:px-6">
                {logo()}
                <div class="ml-auto sm:order-last sm:ml-0">
                    <ActionForm action=set_lang>
                        <input type="hidden" name="lang" value=other />
                        <button type="submit" class=btn("outline", "sm") aria-label=t.common.lang_switch_label>
                            {t.common.lang_switch}
                        </button>
                    </ActionForm>
                </div>
                {tabs("UniBridge", areas, path, "w-full sm:ml-auto sm:w-auto")}
            </div>
        </header>
        {move || area_bar(&s, area(&path.get()), path)}
    }
    .into_any()
}

fn area_bar(s: &Session, area: &str, path: Memo<String>) -> AnyView {
    let t = s.lang.t();
    let (name, items, side) = match area {
        "/user" => (
            t.areas.user,
            vec![
                ("/user", t.user_nav.find, true, "/user/find/"),
                ("/user/bookings", t.user_nav.home, false, ""),
                ("/user/consult", t.user_nav.consult, false, ""),
                ("/user/safety", t.user_nav.safety, false, ""),
                ("/user/setup", t.user_nav.setup, false, ""),
            ],
            who(s, "student"),
        ),
        "/provider" => (
            t.areas.provider,
            vec![
                ("/provider", t.provider_nav.home, true, "/provider/bookings/"),
                ("/provider/offer", t.provider_nav.offer, false, ""),
                ("/provider/setup", t.provider_nav.setup, false, ""),
            ],
            who(s, "provider"),
        ),
        "/admin" => (
            t.areas.admin,
            vec![
                ("/admin", "Overview", true, ""),
                ("/admin/verifications", "Verifications", false, ""),
                ("/admin/providers", "Ambassadors", false, ""),
                ("/admin/bookings", "Bookings and payouts", false, ""),
                ("/admin/reports", "Reports", false, ""),
            ],
            none(),
        ),
        _ => return none(),
    };
    view! {
        <div class="border-b bg-card/60">
            <div class="mx-auto flex min-h-14 max-w-6xl flex-wrap items-center justify-between gap-2 px-4 py-2 sm:px-6">
                {tabs(name, items, path, "")} {side}
            </div>
        </div>
    }
    .into_any()
}

/// The signed-in person, or the demo account menu when nobody is signed in.
fn who(s: &Session, role: &'static str) -> AnyView {
    let t = s.lang.t();
    if let Some(me) = &s.me {
        return view! {
            <div class="flex items-center gap-3 text-sm">
                {avatar(&me.name, me.verified(), "size-9 text-sm", t)}
                <span class="min-w-0">
                    <span class="block text-xs text-muted-foreground">{t.account.signed_in_as}</span>
                    <span class="block max-w-40 truncate font-medium">{me.name.clone()}</span>
                </span>
                {button_form(action::<api::SignOut, _>(), vec![], btn("outline", "sm"), t.account.sign_out.into(), false)}
            </div>
        }
        .into_any();
    }
    let switch = action::<api::SwitchDemo, _>();
    let (list, current) = if role == "student" { (&s.students, &s.student) } else { (&s.providers, &s.provider) };
    let menu = list
        .iter()
        .map(|a| {
            let status = if role == "student" { verification_text(&a.status, t) } else { listing_text(&a.status, t) };
            (a.id.clone(), format!("{} · {status}", a.name))
        })
        .collect::<Vec<_>>();
    let current = current.clone();
    view! {
        <label class="flex items-center gap-2 text-sm">
            <span class="shrink-0 text-muted-foreground">{t.demo.viewing_as}</span>
            <select
                class=format!("{INPUT} max-w-72")
                disabled=move || switch.pending().get()
                on:change=move |ev| {
                    switch.dispatch(api::SwitchDemo { role: role.into(), chosen: event_target_value(&ev) });
                }
            >
                {menu
                    .into_iter()
                    .map(|(id, text)| {
                        let selected = id == current;
                        view! { <option value=id selected=selected class="bg-[Canvas] text-[CanvasText]">{text}</option> }
                    })
                    .collect_view()}
            </select>
        </label>
    }
    .into_any()
}

//! The student side: find and book an ambassador, manage bookings, get safety advice.
use super::shared::*;
use crate::{api, catalog::*, components::*, model::*};
use leptos::{form::ActionForm, prelude::*, task::spawn_local};
use leptos_meta::Title;
use leptos_router::{
    components::Form,
    hooks::{use_params_map, use_query_map},
};

fn id_param() -> impl Fn() -> String + Send + Sync + 'static {
    let params = use_params_map();
    move || params.with(|p| p.get("id").unwrap_or_default())
}
fn link(href: &'static str, text: &'static str, variant: &str, size: &str) -> AnyView {
    view! { <a href=href class=btn(variant, size)>{text}</a> }.into_any()
}

// ---------- Directory ----------

#[component]
pub fn DirectoryPage() -> impl IntoView {
    let query = use_query_map();
    let filter = move || {
        query.with(|q| {
            let get = |key: &str| q.get(key).unwrap_or_default();
            Filter {
                level: get("level"),
                language: get("language"),
                degree: get("degree").trim().chars().take(60).collect(),
                service: get("service"),
                gender: get("gender"),
                day: get("day"),
                max: get("max"),
                sort: get("sort"),
            }
        })
    };
    view! {
        <Title text="Find an ambassador" />
        {page(false, filter, api::get_directory, move |data, lang| directory(data, untrack(filter), lang))}
    }
}

fn directory(d: Directory, f: Filter, lang: Lang) -> AnyView {
    let t = lang.t();
    let k = t.find;
    let any = |mut list: Vec<(String, String)>| {
        list.insert(0, (String::new(), t.common.any.into()));
        list
    };
    let genders = options(GENDERS, lang).into_iter().filter(|g| g.0 != "other").collect();
    let rates = [1500, 1800, 2000, 2500].map(|p| (p.to_string(), fmt(k.up_to, &[("amount", &money(p))]))).to_vec();
    let sorts =
        vec![("rating".to_owned(), k.sort_rating.to_owned()), ("price".to_owned(), k.sort_price_low.to_owned())];
    let choose =
        |id: &'static str, text: &str, value: &str, list| field(id, text, "", select(id, id.into(), value, list));
    let clear = move || link("/user", k.clear, "ghost", "");
    let count = match d.people.len() {
        1 => k.result_one.to_owned(),
        n => fmt(k.results, &[("n", &n.to_string())]),
    };
    view! {
        {header(k.title.into(), k.subtitle, none())}
        {d
            .needs_setup
            .then(|| {
                view! {
                    <div class="mb-6">
                        {notice(
                            "warning",
                            t.user_home.setup_needed_title,
                            t.user_home.setup_needed_body,
                            link("/user/setup", t.user_home.setup_cta, "primary", "sm"),
                        )}
                    </div>
                }
            })}
        <Form method="GET" action="/user" attr:class="mb-8 space-y-4 rounded-xl bg-card p-4 ring-1 ring-foreground/10">
            <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                {choose("level", k.level, stage(&f.level), any(options(STAGES, lang)))}
                {choose("language", k.language, &f.language, any(options(LANGUAGES, lang)))}
                {field(
                    "degree",
                    k.degree,
                    "",
                    view! {
                        <input id="degree" name="degree" type="search" value=f.degree.clone() placeholder=k.degree_placeholder maxlength="60" class=INPUT />
                    }
                        .into_any(),
                )}
                {choose("service", k.service, &f.service, any(options(SERVICES, lang)))}
                {choose("gender", k.gender, &f.gender, any(genders))}
                {choose("day", k.day, &f.day, any(d.days.clone()))}
                {choose("max", k.max_rate, &f.max, any(rates))} {choose("sort", k.sort, &f.sort, sorts)}
            </div>
            <div class="flex items-center gap-2">
                <button type="submit" class=btn("primary", "")>{k.apply}</button>
                {f.active().then(clear)}
                <p class="ml-auto text-sm text-muted-foreground" aria-live="polite">{count}</p>
            </div>
        </Form>
        {if d.people.is_empty() {
            empty("search-x", k.empty_title, Some(k.empty_body), clear())
        } else {
            view! {
                <ul class="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
                    {d.people.into_iter().map(|p| view! { <li>{ambassador_card(p, lang)}</li> }).collect_view()}
                </ul>
            }
                .into_any()
        }}
    }
    .into_any()
}

// ---------- Ambassador profile and booking form ----------

#[component]
pub fn ProfilePage() -> impl IntoView {
    let query = use_query_map();
    view! {
        <Title text="Ambassador" />
        {page(
            false,
            id_param(),
            api::get_profile,
            move |data, lang| profile(data, query.with_untracked(|q| q.get("service").unwrap_or_default()), lang),
        )}
    }
}

fn profile(p: Profile, service: String, lang: Lang) -> AnyView {
    let t = lang.t();
    let k = t.profile;
    let a = p.person.clone();
    let about = [label(LEVELS, &a.level, lang.zh()), a.course.clone(), a.college.clone()];
    let count = match a.reviews {
        0 => t.common.no_reviews.to_owned(),
        1 => t.common.review_count_one.to_owned(),
        n => fmt(t.common.review_count, &[("n", &n.to_string())]),
    };
    let form = if a.status != "approved" {
        notice("warning", k.not_available, "", none())
    } else if !p.can_book {
        let k = t.booking_form;
        notice("warning", k.need_verification, "", link("/user/setup", k.go_setup, "primary", "sm"))
    } else if p.days.is_empty() {
        notice("info", t.booking_form.no_slots, "", none())
    } else {
        booking_form(&a, p.days, service, lang)
    };
    view! {
        <a href="/user" class=BACK>{icon("arrow-left", "size-4")} {t.find.title}</a>
        <div class="grid gap-8 lg:grid-cols-[1fr_24rem] lg:items-start">
            <div class="space-y-8">
                <header class="flex items-start gap-4">
                    {avatar(&a.name, a.verified, "size-16 text-xl", t)}
                    <div class="min-w-0 space-y-2">
                        <h1 class="text-3xl font-semibold">{a.name.clone()}</h1>
                        <p class="text-muted-foreground">
                            {about.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")}
                        </p>
                        <div class="flex flex-wrap items-center gap-2">
                            {rating(a.rating, a.reviews, t)}
                            {pill("", if a.kind == "staff" { t.provider_type.staff } else { t.provider_type.student }.into())}
                            {a.approved.then(|| pill_icon("good", Some("badge-check"), k.approved.into()))}
                            {a.trained.then(|| pill_icon("", Some("shield-check"), k.trained.into()))}
                        </div>
                    </div>
                </header>
                <section>
                    {heading(k.about)} <p class="mb-2 font-medium text-pretty">{a.headline.clone()}</p>
                    <p class="max-w-prose text-muted-foreground text-pretty">{a.bio.clone()}</p>
                </section>
                <section>
                    {heading(k.services)}
                    <ul class="grid gap-2 sm:grid-cols-2">
                        {a
                            .services
                            .iter()
                            .map(|id| {
                                view! {
                                    <li class="flex items-center gap-3 rounded-lg bg-card px-3 py-2.5 ring-1 ring-foreground/10">
                                        {icon(service_icon(id), "size-5 text-primary")} {label(SERVICES, id, lang.zh())}
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                </section>
                <div class="grid gap-8 sm:grid-cols-2">
                    <section>
                        {heading(k.languages)}
                        <ul class="flex flex-wrap gap-1.5">
                            {a
                                .languages
                                .iter()
                                .map(|id| view! { <li>{pill("", label(LANGUAGES, id, lang.zh()))}</li> })
                                .collect_view()}
                        </ul>
                    </section>
                    <section>
                        {heading(k.availability)}
                        <ul class="space-y-1 text-sm">
                            {p
                                .windows
                                .iter()
                                .map(|w| {
                                    view! {
                                        <li class="flex justify-between gap-4">
                                            <span>{label(WEEKDAYS, &w.weekday.to_string(), lang.zh())}</span>
                                            <span class="text-muted-foreground tabular-nums">
                                                {format!("{:02}:00–{:02}:00", w.start, w.end)}
                                            </span>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    </section>
                </div>
                <section>
                    <div class="mb-3 flex items-baseline justify-between gap-3">
                        <h2 class="text-lg font-semibold">{k.reviews}</h2>
                        <span class="text-sm text-muted-foreground">{count}</span>
                    </div>
                    <ul class="space-y-3">
                        {p
                            .reviews
                            .into_iter()
                            .map(|r| {
                                view! {
                                    <li class="rounded-xl bg-card p-4 ring-1 ring-foreground/10">
                                        <div class="mb-1.5 flex flex-wrap items-center justify-between gap-2">
                                            {stars(r.rating)}
                                            <span class="text-sm text-muted-foreground">{format!("{} · {}", r.name, r.date)}</span>
                                        </div>
                                        <p class="text-pretty wrap-anywhere">{r.comment}</p>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                </section>
            </div>
            <aside class="space-y-4 lg:sticky lg:top-24">
                <div class=CARD>
                    <div class="mb-5 flex items-center justify-between gap-3">
                        <h2 class="text-lg font-semibold">{t.booking_form.title}</h2>
                        {price(a.rate, t)}
                    </div>
                    {form}
                </div>
                <div class="rounded-xl bg-accent/60 p-5">
                    <h2 class="mb-2 flex items-center gap-2 font-semibold">
                        {icon("shield-check", "size-5 text-accent-foreground")} {k.safety_title}
                    </h2>
                    <ul class="list-disc space-y-1.5 pl-5 text-sm text-muted-foreground">
                        {k.safety.iter().map(|&line| view! { <li>{line}</li> }).collect_view()}
                    </ul>
                </div>
            </aside>
        </div>
    }
    .into_any()
}

/// Radio buttons drawn as chips, so the keyboard and form submission work natively.
fn chip(name: &'static str, value: String, text: String, checked: Signal<bool>, pick: impl Fn() + 'static) -> AnyView {
    view! {
        <label class="contents">
            <input type="radio" name=name value=value prop:checked=checked checked=checked.get_untracked() on:change=move |_| pick() required class="peer sr-only" />
            <span class="inline-flex h-10 cursor-pointer items-center justify-center rounded-lg border border-input bg-card px-3 text-sm font-medium transition-colors select-none hover:bg-muted peer-checked:border-primary peer-checked:bg-primary peer-checked:text-primary-foreground peer-focus-visible:ring-3 peer-focus-visible:ring-ring/50">
                {text}
            </span>
        </label>
    }
    .into_any()
}
fn chips(title: &'static str, class: &str, items: impl IntoView + 'static) -> AnyView {
    view! {
        <fieldset class="space-y-2">
            <legend class="text-sm font-medium">{title}</legend>
            <div class=format!("grid gap-2 {class}")>{items}</div>
        </fieldset>
    }
    .into_any()
}

fn booking_form(a: &Ambassador, days: Vec<Day>, service: String, lang: Lang) -> AnyView {
    let t = lang.t();
    let k = t.booking_form;
    let a = a.clone();
    let send = action::<api::RequestBooking, _>();
    let hours = RwSignal::new(1i64);
    let date = RwSignal::new(days[0].date.clone());
    let start = RwSignal::new(None::<i64>);
    let days = StoredValue::new(days);
    // Only days that can fit the chosen length are offered.
    let fitting = Memo::new(move |_| {
        days.with_value(|list| list.iter().filter(|d| !d.fitting(hours.get()).is_empty()).cloned().collect::<Vec<_>>())
    });
    let day =
        Memo::new(move |_| fitting.with(|list| list.iter().find(|d| d.date == date.get()).or(list.first()).cloned()));
    let starts = Memo::new(move |_| day.with(|d| d.as_ref().map(|d| d.fitting(hours.get())).unwrap_or_default()));
    let chosen = Memo::new(move |_| start.get().filter(|ts| starts.with(|s| s.iter().any(|x| x.0 == *ts))));
    let rate = a.rate;
    let total = move || if rate == 0 { "£0".to_owned() } else { money(rate * hours.get()) };
    let services = options(SERVICES, lang).into_iter().filter(|s| a.services.contains(&s.0)).collect();
    view! {
        <ActionForm action=send attr:class="space-y-5">
            <input type="hidden" name="provider" value=a.id.clone() />
            <input type="hidden" name="rate" value=rate />
            {field("service", k.service, "", select("service", "service".into(), &service, services))}
            {chips(
                k.duration,
                "grid-cols-3",
                (1..=3)
                    .map(|n| chip("", n.to_string(), hours_label(t, n), Signal::derive(move || hours.get() == n), move || hours.set(n)))
                    .collect_view(),
            )}
            {move || {
                if fitting.with(Vec::is_empty) {
                    return notice("info", k.no_times, "", none());
                }
                let list = fitting
                    .get()
                    .into_iter()
                    .map(|d| {
                        let (is, set) = (d.date.clone(), d.date.clone());
                        let checked = Signal::derive(move || day.with(|x| x.as_ref().is_some_and(|x| x.date == is)));
                        chip("", d.date, d.label, checked, move || date.set(set.clone()))
                    })
                    .collect_view();
                chips(k.day, "grid-cols-2 sm:grid-cols-3", list)
            }}
            {move || {
                let length = hours.get();
                let list = starts
                    .get()
                    .into_iter()
                    .map(|(ts, hour)| {
                        let checked = Signal::derive(move || chosen.get() == Some(ts));
                        chip("slot", format!("{ts}_{length}"), format!("{hour:02}:00"), checked, move || start.set(Some(ts)))
                    })
                    .collect_view();
                chips(k.time, "grid-cols-3 sm:grid-cols-4", list)
            }}
            {field("location", k.location, k.location_hint, select("location", "location".into(), "", options(LOCATIONS, lang)))}
            {field(
                "note",
                k.note,
                k.note_hint,
                view! {
                    <textarea id="note" name="note" maxlength="600" placeholder=k.note_placeholder aria-describedby="note-hint" class=TEXTAREA></textarea>
                }
                    .into_any(),
            )}
            <div class="flex items-center justify-between rounded-lg bg-muted px-4 py-3">
                <div>
                    <p class="text-sm font-medium">{k.total}</p>
                    <p class="text-sm text-muted-foreground">{if rate == 0 { k.free_hint } else { k.total_hint }}</p>
                </div>
                <p id="total" class="text-2xl font-semibold tabular-nums" aria-live="polite">{total}</p>
            </div>
            {problem(send)}
            <Submit class=format!("{} w-full", btn("primary", "lg")) pending=send.pending()>
                {k.submit}
            </Submit>
        </ActionForm>
    }
    .into_any()
}

// ---------- Bookings ----------

#[component]
pub fn BookingsPage() -> impl IntoView {
    view! { <Title text="My bookings" /> {page(false, || (), |_| api::my_bookings(), bookings)} }
}

fn bookings(d: Bookings, lang: Lang) -> AnyView {
    let k = lang.t().user_home;
    let find = || link("/user", k.empty_cta, "primary", "");
    let setup = || link("/user/setup", k.setup_cta, "primary", "sm");
    let status = match d.status.as_str() {
        "verified" => none(),
        "pending" => notice("info", k.setup_pending_title, k.setup_pending_body, none()),
        "rejected" => notice("danger", k.setup_rejected_title, &d.note, setup()),
        _ => notice("warning", k.setup_needed_title, k.setup_needed_body, setup()),
    };
    let (upcoming, past): (Vec<_>, Vec<_>) = d.list.iter().partition(|b| b.active());
    view! {
        {header(fmt(k.title, &[("name", &d.name)]), k.subtitle, find())}
        <div class="space-y-10">
            {status}
            <section>
                {heading(k.upcoming)}
                {if upcoming.is_empty() {
                    empty("calendar-plus", k.empty_title, Some(k.empty_body), find())
                } else {
                    booking_rows(upcoming.into_iter(), false, lang)
                }}
            </section>
            {(!past.is_empty())
                .then(|| view! { <section>{heading(k.past)} {booking_rows(past.into_iter().rev(), false, lang)}</section> })}
            <section class="flex flex-wrap items-center justify-between gap-4 rounded-xl bg-accent/60 p-5">
                <div class="flex items-start gap-3">
                    {icon("message-circle", "mt-0.5 size-6 text-accent-foreground")}
                    <div>
                        <h2 class="font-semibold">{k.quick_consult_title}</h2>
                        <p class="text-sm text-muted-foreground">{k.quick_consult_body}</p>
                    </div>
                </div>
                {link("/user/consult", k.quick_consult_cta, "outline", "")}
            </section>
        </div>
    }
    .into_any()
}

#[component]
pub fn BookingPage() -> impl IntoView {
    view! { <Title text="Booking" /> {page(true, id_param(), |id| api::get_booking(id, false), booking)} }
}

fn booking(b: Booking, lang: Lang) -> AnyView {
    let t = lang.t();
    let k = t.booking;
    let update = action::<api::UpdateBooking, _>();
    let step = |step: &str| vec![("id", b.id.clone()), ("step", step.to_owned())];
    let named = |text: &str| fmt(text, &[("name", &b.other_name), ("amount", &money(b.total))]);
    let another = || link("/user", k.find_another, "outline", "sm");
    let status = match b.status.as_str() {
        "requested" => notice("info", &named(k.waiting_title), k.waiting_body, none()),
        "accepted" => view! {
            <div class="space-y-4 rounded-xl border border-primary/30 bg-accent/60 p-5">
                <div class="space-y-1">
                    <h2 class="text-lg font-semibold">{k.pay_title}</h2>
                    <p class="text-muted-foreground">{named(k.pay_body)}</p>
                </div>
                {button_form(update, step("pay"), btn("primary", "lg"), named(k.pay_cta), false)}
                <p class="text-sm text-muted-foreground">{k.pay_demo_note}</p>
            </div>
        }
        .into_any(),
        "confirmed" => notice("success", k.confirmed_title, k.confirmed_body, none()),
        "declined" => notice("warning", &named(k.declined_title), k.declined_body, another()),
        "cancelled" => {
            let refund = match b.payment.as_str() {
                "refund_due" => k.refund_note,
                "refunded" => t.payment_status.refunded,
                _ => "",
            };
            notice("warning", k.cancelled_title, refund, another())
        }
        _ => notice("success", k.completed_title, "", none()),
    };
    view! {
        <a href="/user/bookings" class=BACK>{icon("arrow-left", "size-4")} {t.user_nav.home}</a>
        {header(fmt(k.title, &[("id", &b.id)]), "", booking_pill(&b.status, t))}
        <div class="space-y-6">
            {status} {problem(update)} {booking_summary(&b, false, lang)}
            {(b.status == "confirmed").then(|| bullets(k.checklist_title, k.checklist))}
            {(b.status == "completed").then(|| review(&b, lang))}
            <div class="flex flex-wrap items-start justify-between gap-3">
                {if b.active() {
                    cancel(
                        button_form(update, step("cancel-student"), btn("danger", ""), k.cancel_confirm.into(), false),
                        k.cancel_cta,
                    )
                } else {
                    view! { <span></span> }.into_any()
                }}
                <a href=format!("/user/report?booking={}", b.id) class=btn("ghost", "")>
                    {icon("flag", "size-4")} {k.report_cta}
                </a>
            </div>
        </div>
    }
    .into_any()
}

fn review(b: &Booking, lang: Lang) -> AnyView {
    let k = lang.t().booking;
    if let Some(score) = b.rating {
        return view! {
            <section class=CARD>
                {heading(k.your_review)} {stars(score)} <p class="mt-2 text-pretty wrap-anywhere">{b.comment.clone()}</p>
            </section>
        }
        .into_any();
    }
    let id = b.id.clone();
    let send = action::<api::ReviewBooking, _>();
    view! {
        <section class=CARD>
            {heading(k.review_title)}
            <ActionForm action=send attr:class="space-y-4">
                <input type="hidden" name="id" value=id />
                <fieldset>
                    <legend class="mb-2 text-sm font-medium">{k.review_rating}</legend>
                    // Reversed so "this star and every one before it" can light up with CSS alone.
                    <div class="flex flex-row-reverse justify-end gap-1">
                        {(1..=5)
                            .rev()
                            .map(|n| {
                                view! {
                                    <label class="group/star peer cursor-pointer text-border hover:text-highlight peer-hover:text-highlight has-[:checked]:text-highlight peer-has-[:checked]:text-highlight">
                                        <input type="radio" name="rating" value=n required class="sr-only" aria-label=format!("{n}/5") />
                                        {icon("star", "size-10 fill-current p-0.5 group-has-[:focus-visible]/star:rounded-md group-has-[:focus-visible]/star:ring-3 group-has-[:focus-visible]/star:ring-ring/50")}
                                    </label>
                                }
                            })
                            .collect_view()}
                    </div>
                </fieldset>
                {field(
                    "comment",
                    k.review_comment,
                    "",
                    view! { <textarea id="comment" name="comment" maxlength="1000" class=TEXTAREA></textarea> }.into_any(),
                )} {problem(send)} <Submit class=btn("primary", "") pending=send.pending()>{k.review_submit}</Submit>
            </ActionForm>
        </section>
    }
    .into_any()
}

// ---------- Report ----------

#[component]
pub fn ReportPage() -> impl IntoView {
    let query = use_query_map();
    let key = move || query.with(|q| q.get("booking").unwrap_or_default());
    view! { <Title text="Report a problem" /> {page(true, key, api::get_report_subject, report)} }
}

fn report(subject: Option<(String, String)>, lang: Lang) -> AnyView {
    let k = lang.t().report;
    // Not `action()`: reloading the page would hide the reference number.
    let send = ServerAction::<api::SendReport>::new();
    let sent = send.value();
    let c = k.categories;
    let categories = [
        ("service", c.service),
        ("misconduct", c.misconduct),
        ("fraud", c.fraud),
        ("safety", c.safety),
        ("other", c.other),
    ]
    .map(|(id, text)| (id.to_owned(), text.to_owned()))
    .to_vec();
    let about = subject.as_ref().map(|(id, name)| fmt(k.about, &[("id", id), ("name", name)]));
    let booking = subject.map(|s| s.0).unwrap_or_default();
    let reference = move || sent.with(|v| v.as_ref().and_then(|r| r.as_ref().ok().cloned()));
    view! {
        {header(k.title.into(), k.subtitle, none())}
        {move || {
            reference()
                .map(|id| {
                    notice("success", k.sent_title, &fmt(k.sent_body, &[("id", &id)]), link("/user/bookings", k.back_home, "outline", "sm"))
                })
        }}
        <div class=CARD hidden=move || reference().is_some()>
            <ActionForm action=send attr:class="space-y-5">
                <input type="hidden" name="booking" value=booking />
                {about.map(|text| view! { <p class="rounded-lg bg-muted px-4 py-3 text-sm">{text}</p> })}
                {field("category", k.category, "", select("category", "category".into(), "service", categories))}
                {field(
                    "description",
                    k.description,
                    k.description_hint,
                    view! {
                        <textarea id="description" name="description" required minlength="20" maxlength="2000" aria-describedby="description-hint" class=format!("{TEXTAREA} min-h-36!")></textarea>
                    }
                        .into_any(),
                )} {problem(send)} <Submit class=btn("primary", "") pending=send.pending()>{k.submit}</Submit>
            </ActionForm>
        </div>
    }
    .into_any()
}

// ---------- Account setup ----------

#[component]
pub fn SetupPage() -> impl IntoView {
    view! { <Title text="Account setup" /> {page(true, || (), |_| api::get_student_setup(), setup)} }
}

fn setup(d: StudentSetup, lang: Lang) -> AnyView {
    let t = lang.t();
    let k = t.user_setup;
    let a = d.account;
    let steps = [
        ("mail", k.step_email, k.step_email_body, a.email_confirmed),
        ("id-card", k.step_id, k.step_id_body, a.id_card),
        ("user-check", k.step_review, k.step_review_body, a.verified()),
    ];
    let body = match a.verification.as_str() {
        "verified" => {
            notice("success", k.verified_title, k.verified_body, link("/user", t.user_nav.find, "primary", "sm"))
        }
        "pending" => notice("info", k.pending_title, k.pending_body, none()),
        _ => setup_form(&a, d.signed_in, lang),
    };
    view! {
        {header(k.title.into(), k.subtitle, verification_pill(&a.verification, t))}
        <ol class="mb-8 grid gap-3 sm:grid-cols-3">
            {steps
                .into_iter()
                .map(|(name, title, text, done)| {
                    view! {
                        <li class="rounded-xl bg-card p-4 ring-1 ring-foreground/10">
                            <div class="mb-2 flex items-center justify-between">
                                {icon(name, "size-5 text-primary")}
                                {if done { pill_icon("good", Some("check"), k.done.into()) } else { pill("off", k.todo.into()) }}
                            </div>
                            <p class="font-medium">{title}</p>
                            <p class="text-sm text-muted-foreground text-pretty">{text}</p>
                        </li>
                    }
                })
                .collect_view()}
        </ol>
        {body}
    }
    .into_any()
}

fn setup_form(a: &Account, signed_in: bool, lang: Lang) -> AnyView {
    let t = lang.t();
    let k = t.user_setup;
    let a = a.clone();
    let save = action::<api::SaveStudent, _>();
    let rejected = (a.verification == "rejected")
        .then(|| notice("danger", k.rejected_title, &fmt(k.rejected_body, &[("note", &a.note)]), none()));
    // The placeholder demo account starts blank so the form is filled in properly.
    let blank = a.id == "stu-new" && a.verification == "unverified";
    let (name, email) = if blank { Default::default() } else { (a.name.clone(), a.email.clone()) };
    view! {
        <div class="space-y-5">
            {rejected}
            <div class=CARD>
                <ActionForm action=save attr:class="space-y-5">
                    {field(
                        "name",
                        k.name,
                        k.name_hint,
                        view! { <input id="name" name="name" value=name autocomplete="name" required minlength="2" maxlength="80" class=INPUT /> }
                            .into_any(),
                    )}
                    {field(
                        "email",
                        k.email,
                        if signed_in { k.email_locked } else { k.email_demo_note },
                        view! {
                            <input id="email" name="email" type="email" value=email autocomplete="email" spellcheck="false" readonly=signed_in placeholder="name@durham.ac.uk" required maxlength="120" class=INPUT />
                        }
                            .into_any(),
                    )}
                    <div class="grid gap-5 sm:grid-cols-2">
                        {field(
                            "college",
                            &format!("{} ({})", k.college, t.common.optional),
                            "",
                            view! { <input id="college" name="college" value=a.college.clone() maxlength="80" class=INPUT /> }.into_any(),
                        )}
                        {field("gender", k.gender, "", select("gender", "gender".into(), &a.gender, options(GENDERS, lang)))}
                    </div>
                    {id_check(k.id_card, lang)} {problem(save)}
                    <Submit class=btn("primary", "") pending=save.pending()>{k.submit}</Submit>
                </ActionForm>
            </div>
        </div>
    }
    .into_any()
}

/// The pilot does not upload ID photos, so the form only records that the card is ready.
pub fn id_check(title: &'static str, lang: Lang) -> AnyView {
    let text = if lang.zh() {
        "我已备好学校证件。演示版不会上传照片。"
    } else {
        "I have my university ID card ready. This demo does not upload a photo."
    };
    view! {
        <fieldset class="space-y-2">
            <legend class="text-sm font-medium">{title}</legend>
            <label class="flex cursor-pointer items-start gap-3 rounded-lg bg-muted p-3 text-sm">
                <input type="checkbox" name="id_card" value="1" required class=CHECK /> <span class="text-pretty">{text}</span>
            </label>
        </fieldset>
    }
    .into_any()
}

// ---------- Safety guide and consultation ----------

/// Official contacts always come from the vetted list, never from AI output.
fn contact_list(list: Vec<Contact>, title: &'static str, note: &'static str) -> AnyView {
    view! {
        <section class=CARD>
            <h2 class="font-semibold">{title}</h2>
            <p class="mt-1 text-sm text-muted-foreground">{note}</p>
            <dl class="mt-4 space-y-3.5">
                {list
                    .into_iter()
                    .map(|c| {
                        view! {
                            <div>
                                <dt class="text-sm text-muted-foreground">{c.label}</dt>
                                <dd class="font-heading text-lg font-semibold break-all">
                                    {match c.href {
                                        Some(href) => {
                                            view! { <a href=href class="underline decoration-border underline-offset-4 hover:decoration-foreground">{c.value}</a> }
                                                .into_any()
                                        }
                                        None => c.value.into_any(),
                                    }}
                                </dd>
                                <dd class="text-sm text-muted-foreground text-pretty">{c.note}</dd>
                            </div>
                        }
                    })
                    .collect_view()}
            </dl>
        </section>
    }
    .into_any()
}

#[component]
pub fn SafetyPage() -> impl IntoView {
    view! { <Title text="Safety guide" /> {page(false, || (), |_| api::get_guide(), safety)} }
}

fn safety(g: Guide, lang: Lang) -> AnyView {
    let k = lang.t().safety;
    view! {
        {header(k.title.into(), k.subtitle, link("/user/consult", k.ask_cta, "primary", ""))}
        <div class="grid gap-6 lg:grid-cols-[1fr_22rem] lg:items-start">
            <div class="space-y-4">
                {notice("warning", "", k.draft_note, none())}
                {g
                    .topics
                    .into_iter()
                    .map(|topic| {
                        view! {
                            <article id=topic.id class="scroll-mt-24 rounded-xl bg-card p-5 ring-1 ring-foreground/10 sm:p-6">
                                <h2 class="mb-2 text-xl font-semibold">{topic.title}</h2>
                                <p class="max-w-prose text-muted-foreground text-pretty">{topic.summary}</p>
                                <h3 class="mt-4 mb-2 text-sm font-semibold">{k.do_title}</h3>
                                <ol class="list-decimal space-y-1.5 pl-5 marker:font-semibold marker:text-primary">
                                    {topic.steps.into_iter().map(|s| view! { <li class="max-w-prose text-pretty">{s}</li> }).collect_view()}
                                </ol>
                            </article>
                        }
                    })
                    .collect_view()}
            </div>
            <aside class="lg:sticky lg:top-24">{contact_list(g.contacts, k.contacts_title, "")}</aside>
        </div>
    }
    .into_any()
}

#[component]
pub fn ConsultPage() -> impl IntoView {
    // Lives in this browser tab only. The server keeps no copy.
    let chat = RwSignal::new(Vec::<(Message, String)>::new());
    view! {
        <Title text="Free consultation" />
        {page(false, || (), |_| api::get_consult_info(), move |info, lang| consult(info, chat, lang))}
    }
}

fn consult(info: ConsultInfo, chat: RwSignal<Vec<(Message, String)>>, lang: Lang) -> AnyView {
    let k = lang.t().consult;
    let draft = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let log = NodeRef::<leptos::html::Div>::new();
    // Follow the conversation inside its own box, without moving the page.
    Effect::new(move |_| {
        chat.track();
        busy.track();
        request_animation_frame(move || {
            if let Some(node) = log.get_untracked() {
                node.set_scroll_top(node.scroll_height());
            }
        });
    });
    let ask = move |question: String| {
        let question = question.trim().to_owned();
        if question.is_empty() || busy.get_untracked() {
            return;
        }
        chat.update(|c| c.push((Message { role: "user".into(), content: question.clone() }, String::new())));
        draft.set(String::new());
        error.set(String::new());
        busy.set(true);
        spawn_local(async move {
            // Recent messages only, each within the server's length limit.
            let recent = chat.with_untracked(|c| {
                let skip = c.len().saturating_sub(11);
                c.iter()
                    .skip(skip)
                    .map(|(m, _)| Message { role: m.role.clone(), content: m.content.chars().take(2000).collect() })
                    .collect()
            });
            match api::ask(recent).await {
                Ok(reply) => {
                    chat.update(|c| {
                        c.push((Message { role: "assistant".into(), content: reply.answer }, reply.source))
                    });
                }
                Err(e) => {
                    // Put the question back so nothing typed is lost.
                    chat.update(|c| {
                        c.pop();
                    });
                    draft.set(question);
                    error.set(api::message(&e));
                }
            }
            busy.set(false);
        });
    };
    let bubbles = move || {
        chat.get()
            .into_iter()
            .map(|(m, source)| {
                let mine = m.role == "user";
                let who = if mine {
                    view! { <span class="sr-only">{k.you} ": "</span> }.into_any()
                } else {
                    let library = source == "library";
                    view! {
                        <p class="flex items-center gap-1.5 text-xs font-medium text-muted-foreground">
                            {icon(if library { "book-open" } else { "bot" }, "size-3.5")}
                            {if library { k.from_library } else { k.assistant }}
                        </p>
                    }
                    .into_any()
                };
                let (row, bubble) = if mine {
                    ("flex justify-end", "rounded-br-md bg-primary text-primary-foreground")
                } else {
                    ("flex justify-start", "rounded-bl-md bg-muted")
                };
                view! {
                    <div class=row>
                        <div class=format!("max-w-[85%] space-y-1.5 rounded-2xl px-4 py-2.5 {bubble}")>
                            {who} <p class="text-pretty whitespace-pre-wrap wrap-anywhere">{m.content}</p>
                        </div>
                    </div>
                }
            })
            .collect_view()
    };
    let suggestions = move || {
        chat.with(Vec::is_empty).then(|| {
            view! {
                <div class="space-y-3">
                    <p class="text-sm font-medium text-muted-foreground">{k.suggestions_title}</p>
                    <ul class="grid gap-2 sm:grid-cols-2">
                        {k
                            .suggestions
                            .iter()
                            .map(|&s| {
                                view! {
                                    <li>
                                        <button
                                            type="button"
                                            on:click=move |_| ask(s.into())
                                            class="h-full min-h-12 w-full rounded-lg border bg-background px-3 py-2.5 text-left text-sm transition-colors outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50"
                                        >
                                            {s}
                                        </button>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                </div>
            }
        })
    };
    let (dot, status) = if info.online { ("bg-success", k.status_ai) } else { ("bg-warning", k.status_library) };
    view! {
        {header(k.title.into(), k.subtitle, none())}
        <div class="grid gap-6 lg:grid-cols-[1fr_22rem] lg:items-start">
            <div class="space-y-3">
                <div class="flex flex-wrap items-center gap-x-4 gap-y-2 text-sm text-muted-foreground">
                    <span class="inline-flex items-center gap-2 font-medium text-foreground">
                        <span class=format!("size-2 rounded-full {dot}") aria-hidden="true"></span>
                        {status}
                    </span>
                    <span class="inline-flex items-center gap-1.5">
                        {icon("lock", "size-4")} {if info.tee { k.privacy_tee } else { k.privacy_local }}
                    </span>
                </div>
                <div class="flex flex-col rounded-xl bg-card ring-1 ring-foreground/10">
                    <div node_ref=log id="chat" class="max-h-[32rem] min-h-72 space-y-4 overflow-y-auto p-4 sm:p-5" aria-live="polite">
                        {suggestions} {bubbles}
                        {move || busy.get().then(|| view! { <p class="text-sm text-muted-foreground">{k.thinking}</p> })}
                    </div>
                    {move || {
                        error.with(|e| (!e.is_empty()).then(|| view! { <div class="mx-4 mb-3">{notice("danger", e, "", none())}</div> }))
                    }}
                    <form
                        class="flex items-end gap-2 border-t p-3 sm:p-4"
                        on:submit=move |ev| {
                            ev.prevent_default();
                            ask(draft.get_untracked());
                        }
                    >
                        <textarea
                            aria-label=k.placeholder
                            placeholder=k.placeholder
                            maxlength="2000"
                            rows="1"
                            class=format!("{TEXTAREA} max-h-40 min-h-10!")
                            prop:value=draft
                            on:input=move |ev| draft.set(event_target_value(&ev))
                            on:keydown=move |ev| {
                                // Enter sends, Shift+Enter adds a line. Ignored while an IME is composing Chinese.
                                if ev.key() == "Enter" && !ev.shift_key() && !ev.is_composing() {
                                    ev.prevent_default();
                                    ask(draft.get_untracked());
                                }
                            }
                        ></textarea>
                        <button
                            type="submit"
                            class=btn("primary", "")
                            disabled=move || busy.get() || draft.with(|d| d.trim().is_empty())
                        >
                            {icon("send", "size-4")} {k.send}
                        </button>
                    </form>
                    <p class="border-t px-4 py-3 text-xs text-muted-foreground sm:px-5">{k.disclaimer}</p>
                </div>
            </div>
            <aside class="space-y-4">
                <div class="rounded-xl border border-destructive/30 bg-destructive/10 p-5">
                    <h2 class="flex items-center gap-2 font-semibold">
                        {icon("phone-off", "size-5 text-destructive")} {k.urgent_title}
                    </h2>
                    <p class="mt-1 text-sm text-pretty">{k.urgent_body}</p>
                </div>
                {contact_list(info.contacts, k.contacts_title, k.contacts_note)}
            </aside>
        </div>
    }
    .into_any()
}

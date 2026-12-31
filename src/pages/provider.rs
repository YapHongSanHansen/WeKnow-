//! The ambassador side: requests, sessions, earnings and profile.
use super::{shared::*, user::id_check};
use crate::{api, catalog::*, components::*, model::*};
use leptos::{form::ActionForm, prelude::*};
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;

#[component]
pub fn DashboardPage() -> impl IntoView {
    view! { <Title text="Ambassador dashboard" /> {page(false, || (), |_| api::provider_bookings(), dashboard)} }
}

fn dashboard(d: Bookings, lang: Lang) -> AnyView {
    let t = lang.t();
    let k = t.provider_home;
    if d.status.is_empty() {
        let start = view! { <a href="/provider/setup" class=btn("primary", "")>{k.not_setup_cta}</a> }.into_any();
        return view! {
            {header(k.title.into(), k.subtitle, none())}
            {empty("user-round-plus", k.not_setup_title, Some(k.not_setup_body), start)}
        }
        .into_any();
    }
    let approved = d.status == "approved";
    let by = |status: &'static str| d.list.iter().filter(move |b| b.status == status);
    let sum = |state: &str| money(d.list.iter().filter(|b| b.payout_status == state).map(|b| b.payout).sum());
    let scores: Vec<i64> = d.list.iter().filter_map(|b| b.rating).collect();
    let average = if scores.is_empty() {
        "–".into()
    } else {
        format!("{:.1}", scores.iter().sum::<i64>() as f64 / scores.len() as f64)
    };
    let stats = [
        (k.earned_paid, sum("paid")),
        (k.earned_pending, sum("pending")),
        (k.sessions, by("completed").count().to_string()),
        (k.rating, average),
    ];
    let status = match d.status.as_str() {
        "pending" => notice("info", k.pending_title, k.pending_body, none()),
        "rejected" => notice("danger", k.rejected_title, &d.note, none()),
        "suspended" => notice("danger", k.suspended_title, k.suspended_body, none()),
        _ => none(),
    };
    let update = action::<api::UpdateBooking, _>();
    let upcoming: Vec<_> = by("confirmed").chain(by("accepted")).collect();
    view! {
        {header(k.title.into(), k.subtitle, none())}
        <div class="space-y-10">
            {status} {d.offer.as_ref().map(|o| posted(o, approved, lang))}
            <dl class="grid grid-cols-2 gap-3 lg:grid-cols-4">
                {stats
                    .into_iter()
                    .map(|(name, value)| {
                        view! {
                            <div class="rounded-xl bg-card p-4 ring-1 ring-foreground/10">
                                <dt class="text-sm text-muted-foreground">{name}</dt>
                                <dd class="text-2xl font-semibold tabular-nums">{value}</dd>
                            </div>
                        }
                    })
                    .collect_view()}
            </dl>
            <section>
                {heading(k.requests)} {problem(update)}
                {if by("requested").next().is_none() {
                    empty("inbox", k.no_requests, None, none())
                } else {
                    view! { <ul class="space-y-3">{by("requested").map(|b| request(b, update, approved, lang)).collect_view()}</ul> }
                        .into_any()
                }}
            </section>
            <section>
                {heading(k.upcoming)}
                {if upcoming.is_empty() {
                    empty("calendar-clock", k.no_upcoming, None, none())
                } else {
                    booking_rows(upcoming.into_iter(), true, lang)
                }}
            </section>
            <section>
                {heading(k.history)}
                {if by("completed").next().is_none() {
                    view! { <p class="text-sm text-muted-foreground">{k.no_history}</p> }.into_any()
                } else {
                    booking_rows(by("completed").rev(), true, lang)
                }}
            </section>
        </div>
    }
    .into_any()
}

fn decide(id: &str, update: ServerAction<api::UpdateBooking>, approved: bool, lang: Lang) -> AnyView {
    let k = lang.t().provider_home;
    let step = |step: &str| vec![("id", id.to_owned()), ("step", step.to_owned())];
    view! {
        {button_form(update, step("decline"), btn("outline", ""), k.decline.into(), false)}
        {button_form(update, step("accept"), btn("primary", ""), k.accept.into(), !approved)}
    }
    .into_any()
}

fn request(b: &Booking, update: ServerAction<api::UpdateBooking>, approved: bool, lang: Lang) -> AnyView {
    let t = lang.t();
    let k = t.provider_home;
    let place = label(LOCATIONS, &b.location, lang.zh());
    let get = if b.total == 0 { t.common.free.into() } else { fmt(k.you_get, &[("amount", &money(b.payout))]) };
    view! {
        <li class="space-y-3 rounded-xl bg-card p-4 ring-1 ring-foreground/10">
            <div class="flex items-start gap-3">
                {avatar(&b.other_name, b.other_verified, "size-10 text-sm", t)}
                <div class="min-w-0 flex-1 space-y-0.5">
                    <p class="font-medium">{format!("{} · {}", label(SERVICES, &b.service, lang.zh()), b.other_name)}</p>
                    <p class="text-sm text-muted-foreground">{format!("{} · {} · {place}", b.when, hours_label(t, b.hours))}</p>
                    {(!b.note.is_empty())
                        .then(|| view! { <p class="pt-1 text-sm text-pretty wrap-anywhere">{format!("“{}”", b.note)}</p> })}
                </div>
            </div>
            <div class="flex flex-wrap items-center justify-between gap-3 border-t pt-3">
                <p class="text-sm font-medium">{get}</p>
                <div class="flex flex-wrap gap-2">
                    <a href=format!("/provider/bookings/{}", b.id) class=btn("ghost", "")>{k.open}</a>
                    {decide(&b.id, update, approved, lang)}
                </div>
            </div>
        </li>
    }
    .into_any()
}

#[component]
pub fn BookingPage() -> impl IntoView {
    let params = use_params_map();
    let id = move || params.with(|p| p.get("id").unwrap_or_default());
    view! { <Title text="Booking" /> {page(true, id, |id| api::get_booking(id, true), booking)} }
}

fn booking(b: Booking, lang: Lang) -> AnyView {
    let t = lang.t();
    let k = t.provider_booking;
    let update = action::<api::UpdateBooking, _>();
    let step = |step: &str| vec![("id", b.id.clone()), ("step", step.to_owned())];
    let status = match b.status.as_str() {
        "requested" => view! {
            <div class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-primary/30 bg-accent/60 p-5">
                <p class="font-medium">{t.provider_home.requests}</p>
                // The server refuses if this ambassador is not approved.
                <div class="flex gap-2">{decide(&b.id, update, true, lang)}</div>
            </div>
        }
        .into_any(),
        "accepted" => notice("info", t.provider_home.awaiting_payment, k.accepted_body, none()),
        "confirmed" => view! {
            <div class="space-y-3 rounded-xl border border-success/30 bg-success/10 p-5">
                <p class="font-medium">{k.confirmed_body}</p>
                {button_form(update, step("complete"), btn("primary", ""), k.complete_cta.into(), false)}
                <p class="text-sm text-muted-foreground">{k.complete_hint}</p>
            </div>
        }
        .into_any(),
        "completed" if b.payout_status == "paid" => notice("success", k.payout_paid, "", none()),
        "completed" if b.payout_status == "pending" => notice("info", k.payout_pending, "", none()),
        _ => none(),
    };
    let review = b.rating.map(|score| {
        view! {
            <section class=CARD>
                {heading(t.profile.reviews)} {stars(score)} <p class="mt-2 text-pretty wrap-anywhere">{b.comment.clone()}</p>
            </section>
        }
    });
    view! {
        <a href="/provider" class=BACK>{icon("arrow-left", "size-4")} {t.provider_nav.home}</a>
        {header(fmt(t.booking.title, &[("id", &b.id)]), "", booking_pill(&b.status, t))}
        <div class="space-y-6">
            {status} {problem(update)} {booking_summary(&b, true, lang)} {review} {bullets(k.rules_title, k.rules)}
            {matches!(b.status.as_str(), "accepted" | "confirmed")
                .then(|| {
                    cancel(
                        button_form(update, step("cancel-provider"), btn("danger", ""), t.booking.cancel_confirm.into(), false),
                        k.cancel_cta,
                    )
                })}
        </div>
    }
    .into_any()
}

// ---------- Profile ----------

#[component]
pub fn SetupPage() -> impl IntoView {
    // Remembered here because saving reloads the form below: "" / "saved" / "submitted".
    let saved = RwSignal::new("");
    view! {
        <Title text="Ambassador profile" />
        {page(true, || (), |_| api::get_provider_setup(), move |data, lang| setup(data, saved, lang))}
    }
}

fn check_chips(name: &'static str, title: &str, list: List, chosen: &[String], lang: Lang) -> AnyView {
    view! {
        <fieldset class="space-y-2">
            <legend class="text-sm font-medium">{title.to_owned()}</legend>
            <div class="flex flex-wrap gap-2">
                {options(list, lang)
                    .into_iter()
                    .map(|(id, text)| {
                        let checked = chosen.contains(&id);
                        view! {
                            <label class="inline-flex min-h-10 cursor-pointer items-center rounded-lg border border-input bg-card px-3 py-2 text-sm font-medium transition-colors select-none hover:bg-muted has-[:checked]:border-primary has-[:checked]:bg-primary has-[:checked]:text-primary-foreground has-[:focus-visible]:ring-3 has-[:focus-visible]:ring-ring/50">
                                <input type="checkbox" name=format!("{name}[]") value=id checked=checked class="sr-only" />
                                {text}
                            </label>
                        }
                    })
                    .collect_view()}
            </div>
        </fieldset>
    }
    .into_any()
}

/// The weekly hours: a tick and two times for each day.
fn week(windows: &[Window], lang: Lang) -> AnyView {
    let k = lang.t().provider_setup;
    let hour = |name: &str, day: u32, value: u32, text: &str| {
        let hours = (8..=20).map(|h| (h.to_string(), format!("{h:02}:00"))).collect();
        view! {
            <label class="flex items-center gap-2 text-sm text-muted-foreground">
                {text.to_owned()} {select("", format!("{name}[{day}]"), &value.to_string(), hours)}
            </label>
        }
    };
    let days = (0..7u32)
        .map(|day| {
            let window = windows.iter().find(|w| w.weekday == day);
            let (start, end) = window.map_or((10, 14), |w| (w.start, w.end));
            view! {
                <li class="flex flex-wrap items-center gap-x-4 gap-y-2 py-2.5">
                    <label class="flex min-h-10 w-32 cursor-pointer items-center gap-2.5 font-medium">
                        <input type="checkbox" name="days[]" value=day checked=window.is_some() class="size-4 accent-primary" />
                        {label(WEEKDAYS, &day.to_string(), lang.zh())}
                    </label>
                    {hour("start", day, start, k.from)} {hour("end", day, end, k.to)}
                </li>
            }
        })
        .collect_view();
    view! {
        <p class="text-sm text-muted-foreground">{k.availability_hint}</p>
        <ul class="divide-y">{days}</ul>
    }
    .into_any()
}

// ---------- Services and times ----------

#[component]
pub fn OfferPage() -> impl IntoView {
    let saved = RwSignal::new(false);
    view! {
        <Title text="Services and times" />
        {page(true, || (), |_| api::get_provider_setup(), move |data, lang| offer(data, saved, lang))}
    }
}

fn offer(p: ProviderSetup, saved: RwSignal<bool>, lang: Lang) -> AnyView {
    let t = lang.t();
    let k = t.provider_home;
    if p.status.is_empty() {
        let start = view! { <a href="/provider/setup" class=btn("primary", "")>{k.not_setup_cta}</a> }.into_any();
        return empty("user-round-plus", k.not_setup_title, Some(k.not_setup_body), start);
    }
    let save = action::<api::SaveOffer, _>();
    let value = save.value();
    Effect::new(move |_| {
        value.with(|v| {
            if let Some(v) = v {
                saved.set(v.is_ok());
            }
        })
    });
    let done = if p.status == "approved" { k.offer_saved } else { k.offer_saved_hidden };
    let see = (p.status == "approved").then(|| {
        view! { <a href=format!("/user/find/{}", p.account.id) class=btn("outline", "lg")>{k.offer_view}</a> }
    });
    view! {
        {header(t.provider_nav.offer.into(), k.offer_subtitle, none())}
        // Any new change makes the last "posted" message out of date.
        <ActionForm action=save attr:class="space-y-6" on:change=move |_| saved.set(false)>
            <section class=CARD>{check_chips("services", t.provider_setup.services, SERVICES, &p.services, lang)}</section>
            <section class=format!("{CARD} space-y-3")>
                <h2 class="text-lg font-semibold">{t.provider_setup.section_availability}</h2>
                {week(&p.windows, lang)}
            </section>
            {problem(save)} {move || saved.get().then(|| notice("success", done, k.offer_hint, none()))}
            <div class="flex flex-wrap gap-3">
                <Submit class=btn("primary", "lg") pending=save.pending()>
                    {k.offer_save}
                </Submit>
                {see}
            </div>
        </ActionForm>
    }
    .into_any()
}

/// The dashboard's summary of what is posted.
fn posted(o: &Offer, listed: bool, lang: Lang) -> AnyView {
    let k = lang.t().provider_home;
    view! {
        <section>
            <div class="mb-3 flex flex-wrap items-center justify-between gap-3">
                <h2 class="text-lg font-semibold">{k.offer_title}</h2>
                <div class="flex flex-wrap gap-2">
                    {listed
                        .then(|| {
                            view! { <a href=format!("/user/find/{}", o.person) class=btn("ghost", "")>{k.offer_view}</a> }
                        })} <a href="/provider/offer" class=btn("primary", "")>{icon("calendar-plus", "size-4")} {k.offer_edit}</a>
                </div>
            </div>
            <div class=format!("{CARD} grid gap-6 md:grid-cols-2")>
                <ul class="flex flex-wrap content-start gap-2">
                    {o
                        .services
                        .iter()
                        .map(|id| {
                            view! {
                                <li class="inline-flex items-center gap-1.5 self-start rounded-full bg-accent px-3 py-1.5 text-sm font-medium text-accent-foreground">
                                    {icon(service_icon(id), "size-4")} {label(SERVICES, id, lang.zh())}
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
                <ul class="space-y-1.5 text-sm">
                    {o
                        .windows
                        .iter()
                        .map(|w| {
                            view! {
                                <li class="flex justify-between gap-4">
                                    <span class="font-medium">{label(WEEKDAYS, &w.weekday.to_string(), lang.zh())}</span>
                                    <span class="text-muted-foreground tabular-nums">
                                        {format!("{:02}:00–{:02}:00", w.start, w.end)}
                                    </span>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            </div>
        </section>
    }
    .into_any()
}

fn setup(p: ProviderSetup, saved: RwSignal<&'static str>, lang: Lang) -> AnyView {
    let t = lang.t();
    let k = t.provider_setup;
    let save = action::<api::SaveProvider, _>();
    let new = p.status.is_empty();
    let value = save.value();
    Effect::new(move |_| {
        value.with(|v| match v {
            Some(Ok(())) => saved.set(if new { "submitted" } else { "saved" }),
            Some(Err(_)) => saved.set(""),
            None => {}
        })
    });
    let section = |title: &str, body: AnyView| {
        view! {
            <section class="space-y-5 rounded-xl bg-card p-5 ring-1 ring-foreground/10 sm:p-6">
                <h2 class="text-lg font-semibold">{title.to_owned()}</h2>
                {body}
            </section>
        }
        .into_any()
    };
    let input = |id: &'static str,
                 text: &str,
                 value: &str,
                 max: &'static str,
                 required: bool,
                 placeholder: &'static str| {
        let value = value.to_owned();
        field(
            id,
            text,
            "",
            view! { <input id=id name=id value=value maxlength=max required=required placeholder=placeholder class=INPUT /> }.into_any(),
        )
    };
    let area = |id: &'static str, text: &str, hint: &str, value: &str, max: &'static str| {
        let value = value.to_owned();
        field(
            id,
            text,
            hint,
            view! { <textarea id=id name=id maxlength=max class=TEXTAREA>{value}</textarea> }.into_any(),
        )
    };
    let about = view! {
        <div class="grid gap-5 sm:grid-cols-2">
            {field(
                "study_level",
                k.provider_type,
                "",
                select("study_level", "study_level".into(), &p.level, options(LEVELS, lang)),
            )}
            {field("gender", k.gender, k.gender_hint, select("gender", "gender".into(), &p.account.gender, options(GENDERS, lang)))}
            {input("course", k.course, &p.course, "80", true, k.course_placeholder)}
            {input("college", k.college, &p.account.college, "80", false, "")}
            {input("headline_en", k.headline_en, &p.headline_en, "90", false, "")}
            {input("headline_zh", k.headline_zh, &p.headline_zh, "60", false, "")}
            {area("bio_en", k.bio_en, k.bio_hint, &p.bio_en, "700")} {area("bio_zh", k.bio_zh, "", &p.bio_zh, "400")}
        </div>
        {matches!(p.account.verification.as_str(), "unverified" | "rejected").then(|| id_check(t.user_setup.id_card, lang))}
    }
    .into_any();
    let services = view! {
        {check_chips("services", k.services, SERVICES, &p.services, lang)}
        {check_chips("languages", k.languages, LANGUAGES, &p.languages, lang)}
    }
    .into_any();
    let rate = field(
        "rate",
        k.rate,
        &fmt(k.rate_hint, &[("min", "£12"), ("max", "£35")]),
        view! {
            <input id="rate" name="rate" type="number" inputmode="decimal" min="0" max="35" step="0.01" value=p.rate.clone() required aria-describedby="rate-hint" class=format!("{INPUT} max-w-xs") />
        }
        .into_any(),
    );
    let availability = week(&p.windows, lang);
    let tone = match p.status.as_str() {
        "approved" => "good",
        "pending" => "wait",
        "" => "off",
        _ => "bad",
    };
    view! {
        {header(k.title.into(), k.subtitle, pill(tone, listing_text(&p.status, t).into()))}
        {(!p.status_note.is_empty())
            .then(|| view! { <div class="mb-6">{notice("danger", listing_text(&p.status, t), &p.status_note, none())}</div> })}
        <ActionForm action=save attr:class="space-y-6">
            {section(k.section_about, about)} {section(k.section_services, services)} {section(k.section_rate, rate)}
            {section(k.section_availability, availability)}
            {new
                .then(|| {
                    view! {
                        <label class="flex cursor-pointer items-start gap-3 rounded-xl bg-accent/60 p-4 text-sm">
                            <input type="checkbox" name="conduct" required class=CHECK />
                            <span class="text-pretty">{k.conduct}</span>
                        </label>
                    }
                })} {problem(save)}
            {move || match saved.get() {
                "saved" => notice("success", k.saved, "", none()),
                "submitted" => notice("success", k.submitted, "", none()),
                _ => none(),
            }}
            <Submit class=btn("primary", "lg") pending=save.pending()>
                {if new { k.submit_new } else { k.submit_update }}
            </Submit>
        </ActionForm>
    }
    .into_any()
}

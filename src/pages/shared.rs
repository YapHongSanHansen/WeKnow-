//! Booking views used by both the student and the ambassador side.
use crate::{catalog::*, components::*, i18n::Dict, model::*};
use leptos::prelude::*;

/// One booking in a list.
pub fn booking_row(b: &Booking, provider: bool, lang: Lang) -> AnyView {
    let t = lang.t();
    let side = if provider { "provider" } else { "user" };
    let amount = if provider { b.payout } else { b.total };
    let person = if provider { b.other_name.clone() } else { fmt(t.user_home.with, &[("name", &b.other_name)]) };
    view! {
        <li>
            <a
                href=format!("/{side}/bookings/{}", b.id)
                class="flex items-center gap-4 rounded-xl bg-card p-4 ring-1 ring-foreground/10 transition-shadow hover:shadow-md"
            >
                <span class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-accent text-accent-foreground">
                    {icon(service_icon(&b.service), "size-5")}
                </span>
                <span class="min-w-0 flex-1 space-y-1">
                    <span class="flex flex-wrap items-center gap-x-2 gap-y-1">
                        <span class="font-medium">{label(SERVICES, &b.service, lang.zh())}</span>
                        {booking_pill(&b.status, t)}
                    </span>
                    <span class="block truncate text-sm text-muted-foreground">{person}</span>
                    <span class="flex flex-wrap gap-x-4 gap-y-1 text-sm text-muted-foreground">
                        <span class="inline-flex items-center gap-1.5">
                            {icon("calendar-clock", "size-4")} {format!("{} · {}", b.when, hours_label(t, b.hours))}
                        </span>
                        <span class="inline-flex items-center gap-1.5">
                            {icon("map-pin", "size-4")} {label(LOCATIONS, &b.location, lang.zh())}
                        </span>
                    </span>
                </span>
                <span class="shrink-0 text-right font-semibold tabular-nums">
                    {if b.total == 0 { t.common.free.into() } else { money(amount) }}
                </span>
                {icon("chevron-right", "size-4 text-muted-foreground")}
            </a>
        </li>
    }
    .into_any()
}
pub fn booking_rows<'a>(list: impl Iterator<Item = &'a Booking>, provider: bool, lang: Lang) -> AnyView {
    view! { <ul class="space-y-3">{list.map(|b| booking_row(b, provider, lang)).collect_view()}</ul> }.into_any()
}

/// Service, time, place, message and price.
pub fn booking_summary(b: &Booking, provider: bool, lang: Lang) -> AnyView {
    let t = lang.t();
    let k = t.booking;
    let person = if provider {
        view! {
            <span class="inline-flex items-center gap-3">
                {avatar(&b.other_name, b.other_verified, "size-9 text-sm", t)} {b.other_name.clone()}
            </span>
        }
        .into_any()
    } else {
        view! { <a href=format!("/user/find/{}", b.other_id) class="font-medium underline underline-offset-4">{b.other_name.clone()}</a> }
            .into_any()
    };
    let text = |s: String| view! { <span>{s}</span> }.into_any();
    let rows = vec![
        (if provider { k.student } else { k.provider }, person),
        (k.service, text(label(SERVICES, &b.service, lang.zh()))),
        (k.when, text(format!("{} · {}", b.when, hours_label(t, b.hours)))),
        (k.where_, text(label(LOCATIONS, &b.location, lang.zh()))),
        (k.note, text(if b.note.is_empty() { k.no_note.into() } else { b.note.clone() })),
    ];
    view! {
        <div class="rounded-xl bg-card ring-1 ring-foreground/10">
            <dl class="divide-y">
                {rows
                    .into_iter()
                    .map(|(name, value)| {
                        view! {
                            <div class="grid gap-1 px-5 py-3 sm:grid-cols-[8rem_1fr] sm:gap-4">
                                <dt class="text-sm text-muted-foreground">{name}</dt>
                                <dd class="text-pretty wrap-anywhere">{value}</dd>
                            </div>
                        }
                    })
                    .collect_view()}
            </dl>
            <div class="space-y-1.5 rounded-b-xl border-t bg-muted/50 px-5 py-4 text-sm">{price_lines(b, provider, t)}</div>
        </div>
    }
    .into_any()
}
fn price_lines(b: &Booking, provider: bool, t: &Dict) -> AnyView {
    let k = t.booking;
    let line = |strong: bool, name: String, value: String| {
        let class = if strong {
            "flex justify-between text-base font-semibold"
        } else {
            "flex justify-between text-muted-foreground"
        };
        view! { <p class=class><span>{name}</span> <span class="tabular-nums">{value}</span></p> }
    };
    if b.total == 0 {
        return line(true, k.total.into(), t.common.free.into()).into_any();
    }
    let rate = fmt(k.rate_line, &[("rate", &money(b.rate)), ("hours", &hours_label(t, b.hours))]);
    if provider {
        view! {
            {line(false, rate, money(b.total))}
            {line(false, k.platform_fee.into(), format!("−{}", money(b.fee)))}
            {line(true, k.you_receive.into(), money(b.payout))}
        }
        .into_any()
    } else {
        view! { {line(false, rate, money(b.total))} {line(true, k.total.into(), money(b.total))} }.into_any()
    }
}
pub fn bullets(title: &str, lines: &'static [&'static str]) -> AnyView {
    view! {
        <section class=CARD>
            {heading(title)}
            <ul class="list-disc space-y-1.5 pl-5 text-muted-foreground">
                {lines.iter().map(|&line| view! { <li>{line}</li> }).collect_view()}
            </ul>
        </section>
    }
    .into_any()
}
/// Cancelling needs a second click.
pub fn cancel(form: AnyView, text: &'static str) -> AnyView {
    view! {
        <details>
            <summary class="inline-flex h-10 cursor-pointer list-none items-center rounded-lg px-3 text-sm font-medium text-destructive hover:bg-destructive/10 [&::-webkit-details-marker]:hidden">
                {text}
            </summary>
            <div class="mt-2">{form}</div>
        </details>
    }
    .into_any()
}

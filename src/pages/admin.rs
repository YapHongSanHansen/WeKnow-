//! The platform team's area. English only, and always behind the admin password check.
use crate::{api, catalog::*, components::*, i18n::EN, model::*};
use leptos::{form::ActionForm, prelude::*};
use leptos_meta::Title;

const TD: &str = "px-4 py-3 align-top";

fn table(columns: &[&'static str], rows: Vec<AnyView>) -> AnyView {
    view! {
        <div class="overflow-x-auto rounded-xl bg-card ring-1 ring-foreground/10">
            <table class="w-full min-w-[52rem] text-left text-sm">
                <thead class="border-b text-muted-foreground">
                    <tr>
                        {columns.iter().map(|&c| view! { <th scope="col" class="px-4 py-3 font-medium">{c}</th> }).collect_view()}
                    </tr>
                </thead>
                <tbody class="divide-y">{rows}</tbody>
            </table>
        </div>
    }
    .into_any()
}
fn small(text: String) -> AnyView {
    view! { <p class="text-muted-foreground">{text}</p> }.into_any()
}

#[component]
pub fn OverviewPage() -> impl IntoView {
    view! { <Title text="Admin" /> {page(false, || (), |_| api::admin_overview(), overview)} }
}
fn overview(d: Overview, _: Lang) -> AnyView {
    let reset = action::<api::AdminReset, _>();
    view! {
        {header("Overview".into(), "What needs your attention, and the pilot's key numbers from the proposal's monitoring plan.", none())}
        <div class="space-y-10">
            <section>
                {heading("Needs attention")}
                <ul class="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
                    {d
                        .queue
                        .into_iter()
                        .map(|(href, text, count)| {
                            view! {
                                <li>
                                    <a href=href class="flex h-full flex-col justify-between gap-3 rounded-xl bg-card p-4 ring-1 ring-foreground/10 transition-shadow hover:shadow-md">
                                        <span class="text-3xl font-semibold tabular-nums">{count}</span>
                                        <span class="flex items-center justify-between gap-2 text-sm text-muted-foreground">
                                            {text} {icon("arrow-right", "size-4")}
                                        </span>
                                    </a>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            </section>
            {d
                .groups
                .into_iter()
                .map(|(title, stats)| {
                    view! {
                        <section>
                            {heading(&title)}
                            <dl class="grid grid-cols-2 gap-3 lg:grid-cols-4">
                                {stats
                                    .into_iter()
                                    .map(|s| {
                                        view! {
                                            <div class="rounded-xl bg-card p-4 ring-1 ring-foreground/10">
                                                <dt class="text-sm text-muted-foreground">{s.label}</dt>
                                                <dd class="text-2xl font-semibold tabular-nums">{s.value}</dd>
                                                <dd class="text-sm text-muted-foreground">{s.note}</dd>
                                            </div>
                                        }
                                    })
                                    .collect_view()}
                            </dl>
                        </section>
                    }
                })
                .collect_view()}
            <p class="text-sm text-muted-foreground">"Demo figures: payments and payouts are simulated."</p>
            {d
                .can_reset
                .then(|| {
                    view! {
                        <details class=CARD>
                            <summary class="cursor-pointer font-medium">"Reset demo data"</summary>
                            <ActionForm action=reset attr:class="mt-4 space-y-4">
                                <label class="flex cursor-pointer items-start gap-3 text-sm">
                                    <input type="checkbox" name="confirm" required class=CHECK />
                                    "Delete every account, session and booking in this demo database and restore the original examples."
                                </label>
                                <Submit class=btn("danger", "") pending=reset.pending()>"Reset demo data"</Submit>
                            </ActionForm>
                        </details>
                    }
                })} {problem(reset)}
        </div>
    }
    .into_any()
}

#[component]
pub fn VerificationsPage() -> impl IntoView {
    view! { <Title text="Verifications" /> {page(false, || (), |_| api::admin_accounts(), verifications)} }
}
fn verifications(list: Vec<AdminAccount>, _: Lang) -> AnyView {
    let verify = action::<api::AdminVerify, _>();
    let (pending, decided): (Vec<_>, Vec<_>) = list.into_iter().partition(|a| a.account.verification == "pending");
    let tick = |done: bool, text: &'static str| {
        let (name, color) = if done { ("check", "size-4 text-success") } else { ("x", "size-4 text-destructive") };
        view! {
            <span class="inline-flex items-center gap-1.5 text-sm">
                {icon(name, color)} {text} <span class="sr-only">{if done { "(done)" } else { "(missing)" }}</span>
            </span>
        }
    };
    let cards = pending
        .iter()
        .map(|a| {
            let (u, created) = (a.account.clone(), a.created.clone());
            let id = u.id.clone();
            let college = if u.college.is_empty() { "No college given".into() } else { u.college.clone() };
            view! {
                <li class="space-y-4 rounded-xl bg-card p-5 ring-1 ring-foreground/10">
                    <div class="flex flex-wrap items-start justify-between gap-3">
                        <div>
                            <p class="font-heading text-lg font-semibold">{u.name.clone()}</p>
                            <p class="text-sm break-all text-muted-foreground">
                                {format!("{} · {college} · {}", u.email, if u.role == "provider" { "ambassador" } else { "student" })}
                            </p>
                        </div>
                        <p class="text-sm text-muted-foreground">{format!("Registered {created}")}</p>
                    </div>
                    <div class="flex flex-wrap gap-x-6 gap-y-1">
                        {tick(u.email_confirmed, "University email")} {tick(u.id_card, "ID card declared")}
                    </div>
                    <div class="flex flex-wrap items-end justify-between gap-3 border-t pt-4">
                        <ActionForm action=verify attr:class="flex flex-wrap items-end gap-2">
                            <input type="hidden" name="id" value=id />
                            <input type="hidden" name="decision" value="reject" />
                            <label class="space-y-1.5 text-sm font-medium">
                                "Reason shown to the person"
                                <input name="note" placeholder="Name on the ID does not match" maxlength="300" class=format!("{INPUT} block w-72 max-w-full") />
                            </label>
                            <Submit class=btn("danger", "") pending=verify.pending()>"Reject"</Submit>
                        </ActionForm>
                        {button_form(
                            verify,
                            vec![("id", u.id.clone()), ("decision", "approve".into())],
                            btn("primary", ""),
                            "Approve account".into(),
                            false,
                        )}
                    </div>
                </li>
            }
        })
        .collect_view();
    let rows = decided
        .iter()
        .map(|a| {
            let u = &a.account;
            view! {
                <tr>
                    <td class=TD>
                        <p class="font-medium">{u.name.clone()}</p>
                        {small(u.note.clone())}
                    </td>
                    <td class=TD>{u.email.clone()}</td>
                    <td class=TD>{if u.role == "provider" { "Ambassador" } else { "Student" }}</td>
                    <td class=TD>{verification_pill(&u.verification, &EN)}</td>
                </tr>
            }
            .into_any()
        })
        .collect();
    let (waiting, done) = (pending.len(), decided.len());
    view! {
        {header("Account verifications".into(), "Check the person's identity before approving. The pilot does not send confirmation emails or upload ID photos.", none())}
        <div class="space-y-10">
            {problem(verify)}
            <section>
                {heading(&format!("Waiting for review ({waiting})"))}
                {if waiting == 0 {
                    empty("circle-check", "Nothing waiting", Some("New submissions appear here."), none())
                } else {
                    view! { <ul class="space-y-3">{cards}</ul> }.into_any()
                }}
            </section>
            <section>{heading(&format!("Decided ({done})"))} {table(&["Name", "Email", "Role", "Status"], rows)}</section>
        </div>
    }
    .into_any()
}

#[component]
pub fn AmbassadorsPage() -> impl IntoView {
    view! { <Title text="Ambassadors" /> {page(false, || (), |_| api::admin_ambassadors(), ambassadors)} }
}
fn ambassadors(list: Vec<AdminAmbassador>, _: Lang) -> AnyView {
    let change = action::<api::AdminProvider, _>();
    let of = |states: &'static [&'static str]| list.iter().filter(move |a| states.contains(&a.person.status.as_str()));
    let decide = move |id: &str, decision: &str, text: &str, variant: &str, size: &str| {
        let fields = vec![("id", id.to_owned()), ("decision", decision.to_owned())];
        button_form(change, fields, btn(variant, size), text.into(), false)
    };
    let applications = of(&["pending"]).map(|a| application(a, change)).collect_view();
    let rows = of(&["approved", "suspended"])
        .map(|a| {
            let p = &a.person;
            let suspended = p.status == "suspended";
            view! {
                <tr>
                    <td class=TD>
                        <p class="font-medium">{p.name.clone()}</p>
                        {small(format!("{} · {}", label(LEVELS, &p.level, false), p.course))}
                    </td>
                    <td class=format!("{TD} tabular-nums")>{if p.rate == 0 { "Free".into() } else { money(p.rate) }}</td>
                    <td class=TD>{rating(p.rating, p.reviews, &EN)}</td>
                    <td class=TD>
                        {if p.trained {
                            decide(&p.id, "untrain", "Completed", "ghost", "sm")
                        } else {
                            decide(&p.id, "train", "Mark completed", "outline", "sm")
                        }}
                    </td>
                    <td class=TD>
                        {if suspended { pill("bad", "Suspended".into()) } else { pill("good", "Listed".into()) }}
                        {small(a.note.clone())}
                    </td>
                    <td class=TD>
                        {if suspended {
                            decide(&p.id, "reinstate", "Reinstate", "outline", "sm")
                        } else {
                            decide(&p.id, "suspend", "Suspend", "danger", "sm")
                        }}
                    </td>
                </tr>
            }
            .into_any()
        })
        .collect();
    let rejected = of(&["rejected"])
        .map(|a| {
            view! {
                <li class="rounded-lg bg-card px-4 py-3 text-sm ring-1 ring-foreground/10">
                    <span class="font-medium">{a.person.name.clone()}</span>
                    <span class="text-muted-foreground">{format!(" · {}", a.note)}</span>
                </li>
            }
        })
        .collect_view();
    let count = |states| of(states).count();
    let (waiting, listed, refused) = (count(&["pending"]), count(&["approved", "suspended"]), count(&["rejected"]));
    view! {
        {header(
            "Ambassadors".into(),
            "An ambassador is listed only after the university has approved them. Suspend one to hide them while a report is reviewed.",
            none(),
        )}
        <div class="space-y-10">
            {problem(change)}
            <section>
                {heading(&format!("Applications ({waiting})"))}
                {if waiting == 0 {
                    empty("circle-check", "No applications waiting", None, none())
                } else {
                    view! { <ul class="space-y-3">{applications}</ul> }.into_any()
                }}
            </section>
            <section>
                {heading(&format!("Listed ambassadors ({listed})"))}
                {table(&["Ambassador", "Rate", "Rating", "Training", "Status", "Action"], rows)}
            </section>
            {(refused > 0)
                .then(|| view! { <section>{heading(&format!("Rejected ({refused})"))} <ul class="space-y-2">{rejected}</ul></section> })}
        </div>
    }
    .into_any()
}
fn application(a: &AdminAmbassador, change: ServerAction<api::AdminProvider>) -> AnyView {
    let p = a.person.clone();
    let (for_approval, for_rejection) = (p.id.clone(), p.id.clone());
    let hours = a
        .windows
        .iter()
        .map(|w| format!("{} {:02}:00–{:02}:00", label(WEEKDAYS, &w.weekday.to_string(), false), w.start, w.end))
        .collect::<Vec<_>>()
        .join(" · ");
    let decision = if p.verified {
        view! {
            <div class="grid gap-4 border-t pt-4 lg:grid-cols-2">
                <ActionForm action=change attr:class="space-y-3">
                    <input type="hidden" name="id" value=for_approval />
                    <input type="hidden" name="decision" value="approve" />
                    <label class="flex min-h-10 cursor-pointer items-center gap-2.5 text-sm font-medium">
                        <input type="checkbox" name="university_approved" required class="size-4 accent-primary" />
                        "The university has approved this person"
                    </label>
                    <label class="flex min-h-10 cursor-pointer items-center gap-2.5 text-sm font-medium">
                        <input type="checkbox" name="training_completed" checked=p.trained class="size-4 accent-primary" />
                        "Safety training completed"
                    </label>
                    <Submit class=btn("primary", "") pending=change.pending()>"Approve and list"</Submit>
                </ActionForm>
                <ActionForm action=change attr:class="space-y-3">
                    <input type="hidden" name="id" value=for_rejection />
                    <input type="hidden" name="decision" value="reject" />
                    <label class="block space-y-1.5 text-sm font-medium">
                        "Reason shown to the applicant" <input name="note" maxlength="300" class=INPUT />
                    </label>
                    <Submit class=btn("danger", "") pending=change.pending()>"Reject"</Submit>
                </ActionForm>
            </div>
        }
        .into_any()
    } else {
        let link = view! { <a href="/admin/verifications" class=btn("primary", "sm")>"Verifications"</a> }.into_any();
        notice("warning", "Verify this person's account before listing them", "", link)
    };
    view! {
        <li class="space-y-4 rounded-xl bg-card p-5 ring-1 ring-foreground/10">
            <div class="flex flex-wrap items-start justify-between gap-3">
                <div>
                    <p class="font-heading text-lg font-semibold">{p.name.clone()}</p>
                    <p class="text-sm break-all text-muted-foreground">
                        {format!("{} · {} · {} · {}", label(LEVELS, &p.level, false), p.course, p.college, a.email)}
                    </p>
                </div>
                {price(p.rate, &EN)}
            </div>
            <p class="text-pretty">{p.headline.clone()}</p>
            <p class="max-w-prose text-sm text-muted-foreground text-pretty">{p.bio.clone()}</p>
            <ul class="flex flex-wrap gap-1.5">
                {p.services.iter().map(|id| view! { <li>{pill("", label(SERVICES, id, false))}</li> }).collect_view()}
                {p.languages.iter().map(|id| view! { <li>{pill("accent", label(LANGUAGES, id, false))}</li> }).collect_view()}
            </ul>
            <p class="text-sm text-muted-foreground">{hours}</p>
            {decision}
        </li>
    }
    .into_any()
}

#[component]
pub fn BookingsPage() -> impl IntoView {
    view! { <Title text="Bookings and payouts" /> {page(false, || (), |_| api::admin_bookings(), bookings)} }
}
fn bookings(list: Vec<AdminBooking>, _: Lang) -> AnyView {
    let mark = action::<api::AdminMoney, _>();
    let record = move |id: &str, kind: &str, text: &str| {
        button_form(
            mark,
            vec![("id", id.to_owned()), ("kind", kind.to_owned())],
            btn("outline", "sm"),
            text.into(),
            false,
        )
    };
    let rows = list
        .iter()
        .map(|row| {
            let b = &row.booking;
            let paid = EN.payment_status;
            let payment = match b.payment.as_str() {
                "refund_due" => {
                    view! { <div class="space-y-1">{pill("bad", paid.refund_due.into())} {record(&b.id, "refund", "Mark refunded")}</div> }
                        .into_any()
                }
                "paid" => pill("", paid.paid.into()),
                "refunded" => pill("", paid.refunded.into()),
                "not_required" => pill("", paid.not_required.into()),
                _ => pill("", paid.unpaid.into()),
            };
            let payout = match b.payout_status.as_str() {
                "pending" => record(&b.id, "payout", "Mark paid out"),
                "paid" => pill("good", "Paid out".into()),
                _ => "–".into_any(),
            };
            view! {
                <tr>
                    <td class=TD>
                        <p class="font-medium">{b.id.clone()}</p>
                        {small(label(SERVICES, &b.service, false))} {small(b.when.clone())}
                    </td>
                    <td class=TD><p>{row.student.clone()}</p> {small(format!("with {}", b.other_name))}</td>
                    <td class=TD>{booking_pill(&b.status, &EN)}</td>
                    {[b.total, b.fee, b.payout]
                        .map(|p| view! { <td class=format!("{TD} text-right tabular-nums")>{money(p)}</td> })
                        .collect_view()} <td class=TD>{payment}</td> <td class=TD>{payout}</td>
                </tr>
            }
            .into_any()
        })
        .collect();
    let columns =
        ["Booking", "Student and ambassador", "Status", "Total", "Platform 25%", "Ambassador 75%", "Payment", "Payout"];
    view! {
        {header(
            "Bookings and payouts".into(),
            "Every booking with its 75/25 split. Mark a payout once the ambassador has been paid, and a refund once it has been returned.",
            none(),
        )}
        <div class="space-y-4">{problem(mark)} {table(&columns, rows)}</div>
    }
    .into_any()
}

#[component]
pub fn ReportsPage() -> impl IntoView {
    view! { <Title text="Reports" /> {page(false, || (), |_| api::admin_reports(), reports)} }
}
fn reports(list: Vec<AdminReport>, _: Lang) -> AnyView {
    let save = action::<api::SaveReport, _>();
    let suspend = action::<api::AdminProvider, _>();
    let c = EN.report.categories;
    let cards = list
        .iter()
        .cloned()
        .map(|r| {
            let title = match r.category.as_str() {
                "misconduct" => c.misconduct,
                "fraud" => c.fraud,
                "safety" => c.safety,
                "service" => c.service,
                _ => c.other,
            };
            let states = [("open", "Open", "bad"), ("reviewing", "Reviewing", "wait"), ("resolved", "Resolved", "good"), ("dismissed", "Dismissed", "off")];
            let (_, state, tone) = states.into_iter().find(|s| s.0 == r.status).unwrap_or(states[0]);
            let mut about = format!("{} · {} · from {}", r.id, r.created, r.reporter);
            if !r.provider.is_empty() {
                about += &format!(" · about {} · booking {}", r.provider, r.booking);
            }
            let note = format!("Suspended while report {} is reviewed", r.id);
            let ambassador = match r.provider_status.as_str() {
                "approved" => {
                    let fields = vec![("id", r.provider_id.clone()), ("decision", "suspend".into()), ("note", note)];
                    view! {
                        <div class="flex flex-wrap items-center gap-3">
                            {button_form(suspend, fields, btn("danger", "sm"), format!("Suspend {}", r.provider), false)}
                            <span class="text-sm text-muted-foreground">"Hides them from search and blocks new bookings."</span>
                        </div>
                    }
                    .into_any()
                }
                "suspended" => {
                    view! { <p class="text-sm font-medium text-destructive">{format!("{} is currently suspended.", r.provider)}</p> }.into_any()
                }
                _ => none(),
            };
            let options = states.map(|(id, text, _)| (id.to_owned(), text.to_owned())).to_vec();
            view! {
                <li class="space-y-4 rounded-xl bg-card p-5 ring-1 ring-foreground/10">
                    <div class="flex flex-wrap items-start justify-between gap-3">
                        <div>
                            <p class="font-heading text-lg font-semibold">{title}</p>
                            <p class="text-sm text-muted-foreground">{about}</p>
                        </div>
                        {pill(tone, state.into())}
                    </div>
                    <p class="max-w-prose text-pretty wrap-anywhere">{r.description.clone()}</p>
                    <ActionForm action=save attr:class="grid gap-3 border-t pt-4 sm:grid-cols-[12rem_1fr_auto] sm:items-end">
                        <input type="hidden" name="id" value=r.id.clone() />
                        <label class="space-y-1.5 text-sm font-medium">"Status" {select("", "status".into(), &r.status, options)}</label>
                        <label class="space-y-1.5 text-sm font-medium">
                            "Admin note"
                            <textarea name="admin_note" maxlength="1000" rows="1" class=format!("{TEXTAREA} min-h-10!")>
                                {r.admin_note.clone()}
                            </textarea>
                        </label>
                        <Submit class=btn("outline", "") pending=save.pending()>"Save"</Submit>
                    </ActionForm>
                    {ambassador}
                </li>
            }
        })
        .collect_view();
    view! {
        {header(
            "Reports".into(),
            "Acknowledge each report, record what you did, and suspend the ambassador if students could be at risk while you look into it.",
            none(),
        )}
        {problem(save)} {problem(suspend)}
        {if list.is_empty() {
            empty("circle-check", "No reports", Some("Reports from students appear here."), none())
        } else {
            view! { <ul class="space-y-4">{cards}</ul> }.into_any()
        }}
    }
    .into_any()
}

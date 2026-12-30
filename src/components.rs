//! Building blocks shared by every screen.
use crate::{
    api,
    catalog::{LANGUAGES, LEVELS, List, SERVICES, label},
    i18n::Dict,
    icon_paths,
    model::*,
};
use leptos::{
    form::ActionForm,
    prelude::*,
    server_fn::{
        Http, ServerFn,
        client::browser::BrowserClient,
        codec::{Json, PostUrl},
    },
};
use std::future::Future;

// ---------- Data and actions ----------

/// Bumped after every successful change; every page and the header reload from it.
#[derive(Clone, Copy)]
pub struct Refresh(pub RwSignal<u32>);

/// A server action that reloads the visible data once it succeeds.
pub fn action<S, T>() -> ServerAction<S>
where
    S: ServerFn<Output = T, Error = ServerFnError> + Clone + Send + Sync + 'static,
    T: Clone + Send + Sync + 'static,
{
    let action = ServerAction::<S>::new();
    let refresh = expect_context::<Refresh>().0;
    let value = action.value();
    Effect::new(move |_| {
        if value.with(|v| matches!(v, Some(Ok(_)))) {
            refresh.update(|n| *n += 1);
        }
    });
    action
}

/// Loads a page's data on the server, then draws it. `key` reloads the page when it changes.
pub fn page<K, T, Fut>(
    narrow: bool,
    key: impl Fn() -> K + Send + Sync + 'static,
    load: impl Fn(K) -> Fut + Send + Sync + 'static,
    draw: impl Fn(T, Lang) -> AnyView + Clone + Send + Sync + 'static,
) -> AnyView
where
    K: Clone + PartialEq + Send + Sync + 'static,
    T: Clone + Send + Sync + serde::Serialize + serde::de::DeserializeOwned + 'static,
    Fut: Future<Output = Result<Loaded<T>, ServerFnError>> + Send + 'static,
{
    let refresh = expect_context::<Refresh>().0;
    let data = Resource::new(move || (refresh.get(), key()), move |(_, key)| load(key));
    let width = if narrow { "max-w-3xl" } else { "max-w-6xl" };
    view! {
        <div class=format!("mx-auto w-full px-4 py-8 sm:px-6 sm:py-10 {width}")>
            <Transition fallback=skeleton>
                {move || {
                    let draw = draw.clone();
                    Suspend::new(async move {
                        match data.await {
                            Ok(page) => draw(page.data, page.lang),
                            Err(e) => failed(&e),
                        }
                    })
                }}
            </Transition>
        </div>
    }
    .into_any()
}

pub fn skeleton() -> impl IntoView {
    view! {
        <div class="space-y-6" aria-busy="true" aria-label="Loading">
            <div class="h-9 w-64 max-w-full animate-pulse rounded-md bg-muted motion-reduce:animate-none"></div>
            <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                {(0..6)
                    .map(|_| view! { <div class="h-40 animate-pulse rounded-xl bg-muted motion-reduce:animate-none"></div> })
                    .collect_view()}
            </div>
        </div>
    }
}

/// Shown when a page cannot load. The language may be unknown, so both appear.
pub fn failed(e: &ServerFnError) -> AnyView {
    empty(
        "search-x",
        &api::message(e),
        Some("The link may be old, or it belongs to a different account. · 链接可能已失效，或属于另一个账号。"),
        view! { <a href="/" class=btn("primary", "")>"Home · 首页"</a> }.into_any(),
    )
}

// ---------- Look ----------

pub fn icon(name: &'static str, class: &str) -> AnyView {
    view! {
        <svg
            xmlns="http://www.w3.org/2000/svg"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
            class=format!("shrink-0 {class}")
            inner_html=icon_paths::paths(name)
        ></svg>
    }
    .into_any()
}

pub fn btn(variant: &str, size: &str) -> String {
    let variant = match variant {
        "outline" => {
            "border-border bg-background hover:bg-muted dark:border-input dark:bg-input/30 dark:hover:bg-input/50"
        }
        "secondary" => "border-transparent bg-secondary text-secondary-foreground hover:bg-secondary/80",
        "ghost" => "border-transparent hover:bg-muted",
        "danger" => {
            "border-transparent bg-destructive/10 text-destructive hover:bg-destructive/20 dark:bg-destructive/20 dark:hover:bg-destructive/30"
        }
        _ => "border-transparent bg-primary text-primary-foreground hover:bg-primary/85",
    };
    let size = match size {
        "sm" => "h-9 gap-1.5 px-3 text-sm pointer-coarse:h-10",
        "lg" => "h-12 gap-2 px-6 text-base",
        _ => "h-10 gap-2 px-4 text-sm",
    };
    format!(
        "inline-flex shrink-0 items-center justify-center rounded-lg border bg-clip-padding font-medium whitespace-nowrap transition-colors outline-none select-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 active:translate-y-px disabled:pointer-events-none disabled:opacity-50 {variant} {size}"
    )
}
pub const INPUT: &str = "h-10 w-full min-w-0 rounded-lg border border-input bg-card px-3 py-1 text-base transition-colors outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 md:text-sm dark:bg-input/30 [&[readonly]]:bg-muted";
pub const TEXTAREA: &str = "field-sizing-content min-h-24 w-full rounded-lg border border-input bg-card px-3 py-2 text-base transition-colors outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 md:text-sm dark:bg-input/30";
pub const CARD: &str = "rounded-xl bg-card p-5 ring-1 ring-foreground/10";
pub const CHECK: &str = "mt-0.5 size-4 shrink-0 accent-primary";
pub const BACK: &str = "mb-6 inline-flex h-10 items-center gap-1.5 text-sm text-muted-foreground hover:text-foreground";

pub fn header(title: String, subtitle: &str, side: AnyView) -> AnyView {
    view! {
        <header class="mb-8 flex flex-wrap items-end justify-between gap-4">
            <div class="max-w-2xl space-y-2">
                <h1 class="text-3xl font-semibold sm:text-4xl">{title}</h1>
                {(!subtitle.is_empty())
                    .then(|| view! { <p class="text-base text-muted-foreground text-pretty">{subtitle.to_owned()}</p> })}
            </div>
            {side}
        </header>
    }
    .into_any()
}
pub fn heading(text: &str) -> AnyView {
    view! { <h2 class="mb-3 text-lg font-semibold">{text.to_owned()}</h2> }.into_any()
}
pub fn empty(name: &'static str, title: &str, body: Option<&str>, side: AnyView) -> AnyView {
    view! {
        <div class="flex flex-col items-center gap-3 rounded-xl border border-dashed bg-card/50 px-6 py-10 text-center">
            {icon(name, "size-8 text-muted-foreground")}
            <div class="space-y-1">
                <p class="font-medium">{title.to_owned()}</p>
                {body.map(|b| view! { <p class="max-w-md text-sm text-muted-foreground">{b.to_owned()}</p> })}
            </div>
            {side}
        </div>
    }
    .into_any()
}

/// tone: info, success, warning or danger.
pub fn notice(tone: &str, title: &str, body: &str, side: AnyView) -> AnyView {
    let (name, frame, color) = match tone {
        "success" => ("circle-check", "border-success/30 bg-success/10", "text-success"),
        "warning" => ("triangle-alert", "border-warning/40 bg-highlight/25", "text-warning"),
        "danger" => ("circle-alert", "border-destructive/30 bg-destructive/10", "text-destructive"),
        _ => ("info", "border-border bg-accent/60", "text-accent-foreground"),
    };
    let role = if tone == "danger" { "alert" } else { "status" };
    view! {
        <div role=role class=format!("flex flex-wrap items-start gap-3 rounded-xl border p-4 {frame}")>
            {icon(name, &format!("mt-0.5 size-5 {color}"))}
            <div class="min-w-0 flex-1 space-y-1">
                {(!title.is_empty()).then(|| view! { <p class="font-medium">{title.to_owned()}</p> })}
                {(!body.is_empty())
                    .then(|| view! { <p class="text-sm text-muted-foreground text-pretty">{body.to_owned()}</p> })}
            </div>
            {side}
        </div>
    }
    .into_any()
}
pub fn none() -> AnyView {
    ().into_any()
}

const PILL: &str =
    "inline-flex h-6 w-fit shrink-0 items-center gap-1 rounded-full px-2.5 text-xs font-medium whitespace-nowrap";
pub fn pill(tone: &str, text: String) -> AnyView {
    pill_icon(tone, None, text)
}
pub fn pill_icon(tone: &str, name: Option<&'static str>, text: String) -> AnyView {
    let tone = match tone {
        "good" => "bg-success/15 text-success",
        "wait" => "bg-highlight/40 text-highlight-foreground dark:bg-highlight/20 dark:text-highlight",
        "bad" => "bg-destructive/10 text-destructive",
        "accent" => "bg-accent text-accent-foreground",
        "off" => "bg-muted text-muted-foreground",
        _ => "bg-secondary text-secondary-foreground",
    };
    view! { <span class=format!("{PILL} {tone}")>{name.map(|n| icon(n, "size-3.5"))} {text}</span> }.into_any()
}
pub fn booking_pill(status: &str, t: &Dict) -> AnyView {
    let s = t.booking_status;
    let (tone, text) = match status {
        "requested" => ("wait", s.requested),
        "accepted" => ("wait", s.accepted),
        "confirmed" => ("accent", s.confirmed),
        "completed" => ("good", s.completed),
        "declined" => ("off", s.declined),
        _ => ("off", s.cancelled),
    };
    pill(tone, text.into())
}
pub fn verification_text(status: &str, t: &Dict) -> &'static str {
    match status {
        "verified" => t.verification.verified,
        "pending" => t.verification.pending,
        "rejected" => t.verification.rejected,
        _ => t.verification.unverified,
    }
}
pub fn verification_pill(status: &str, t: &Dict) -> AnyView {
    let (tone, name) = match status {
        "verified" => ("good", Some("badge-check")),
        "pending" => ("wait", None),
        "rejected" => ("bad", None),
        _ => ("off", None),
    };
    pill_icon(tone, name, verification_text(status, t).into())
}
pub fn listing_text(status: &str, t: &Dict) -> &'static str {
    match status {
        "approved" => t.provider_setup.status_approved,
        "pending" => t.provider_setup.status_pending,
        "rejected" => t.provider_setup.status_rejected,
        "suspended" => t.provider_setup.status_suspended,
        _ => t.provider_setup.status_new,
    }
}

/// Initials, with the verified mark once an admin has confirmed the person.
pub fn avatar(name: &str, verified: bool, size: &str, t: &Dict) -> AnyView {
    let latin: String =
        name.split_whitespace().filter_map(|w| w.chars().next()).filter(char::is_ascii_alphabetic).take(2).collect();
    let initials = if latin.is_empty() { name.chars().take(1).collect() } else { latin };
    let verified = verified.then_some(t.verification.verified);
    view! {
        <span class="relative inline-flex shrink-0">
            <span
                aria-hidden="true"
                class=format!(
                    "inline-flex items-center justify-center rounded-full bg-accent font-heading font-semibold text-accent-foreground uppercase {size}",
                )
            >
                {initials}
            </span>
            {verified
                .map(|label| {
                    view! {
                        <span
                            role="img"
                            aria-label=label
                            title=label
                            class="absolute -right-1 -bottom-1 flex rounded-full bg-card p-px ring-1 ring-card"
                        >
                            {icon("badge-check", "size-5 fill-success text-card")}
                        </span>
                    }
                })}
        </span>
    }
    .into_any()
}
pub fn rating(score: Option<f64>, count: i64, t: &Dict) -> AnyView {
    match score {
        None => pill("", t.common.new.into()),
        Some(score) => view! {
            <span class="inline-flex shrink-0 items-center gap-1 text-sm font-medium">
                {icon("star", "size-4 fill-highlight text-highlight")}
                <span class="tabular-nums">{format!("{score:.1}")}</span>
                <span class="font-normal text-muted-foreground">{format!("({count})")}</span>
            </span>
        }
        .into_any(),
    }
}
pub fn stars(score: i64) -> AnyView {
    view! {
        <span class="inline-flex gap-0.5" role="img" aria-label=format!("{score}/5")>
            {(1..=5)
                .map(|n| icon("star", if n <= score { "size-4 fill-highlight text-highlight" } else { "size-4 text-border" }))
                .collect_view()}
        </span>
    }
    .into_any()
}
pub fn service_icon(id: &str) -> &'static str {
    match id {
        "banking" => "landmark",
        "sim" => "smartphone",
        "transport" => "bus-front",
        "shopping" => "shopping-basket",
        "healthcare" => "stethoscope",
        "accommodation" => "house",
        "academic" => "graduation-cap",
        _ => "map-pinned",
    }
}
pub fn price(pence: i64, t: &Dict) -> AnyView {
    if pence == 0 {
        return view! {
            <span class="rounded-full bg-highlight px-2.5 py-0.5 text-sm font-semibold text-highlight-foreground">{t.common.free}</span>
        }
        .into_any();
    }
    view! {
        <span class="shrink-0 font-semibold tabular-nums">
            {money(pence)} <span class="text-sm font-normal text-muted-foreground">{t.common.per_hour}</span>
        </span>
    }
    .into_any()
}

pub fn ambassador_card(p: Ambassador, lang: Lang) -> AnyView {
    let t = lang.t();
    let languages = p.languages.iter().map(|id| label(LANGUAGES, id, lang.zh())).collect::<Vec<_>>().join(" · ");
    view! {
        <a
            href=format!("/user/find/{}", p.id)
            class="flex h-full flex-col gap-4 rounded-xl bg-card p-5 ring-1 ring-foreground/10 transition-shadow hover:shadow-md"
        >
            <div class="flex items-start gap-3">
                {avatar(&p.name, p.verified, "size-12 text-base", t)}
                <div class="min-w-0 flex-1">
                    <p class="truncate font-heading text-base font-semibold">{p.name.clone()}</p>
                    <p class="text-sm text-muted-foreground text-pretty">
                        {format!("{} · {}", label(LEVELS, &p.level, lang.zh()), p.course)}
                    </p>
                </div>
                {rating(p.rating, p.reviews, t)}
            </div>
            <p class="text-pretty">{p.headline.clone()}</p>
            <ul class="flex flex-wrap gap-1.5">
                {p
                    .services
                    .iter()
                    .map(|id| view! { <li>{pill_icon("", Some(service_icon(id)), label(SERVICES, id, lang.zh()))}</li> })
                    .collect_view()}
            </ul>
            <div class="mt-auto flex items-center justify-between gap-3 border-t pt-4">
                <p class="truncate text-sm text-muted-foreground">{languages}</p>
                {price(p.rate, t)}
            </div>
        </a>
    }
    .into_any()
}

// ---------- Forms ----------

/// A labelled control. `hint` is linked to the control by id.
pub fn field(id: &'static str, text: &str, hint: &str, control: AnyView) -> AnyView {
    view! {
        <div class="space-y-1.5">
            <label for=id class="block text-sm font-medium">{text.to_owned()}</label>
            {control}
            {(!hint.is_empty())
                .then(|| view! { <p id=format!("{id}-hint") class="text-sm text-muted-foreground">{hint.to_owned()}</p> })}
        </div>
    }
    .into_any()
}
pub fn select(id: &'static str, name: String, value: &str, options: Vec<(String, String)>) -> AnyView {
    let value = value.to_owned();
    view! {
        <select id=id name=name class=format!("{INPUT} pr-8")>
            {options
                .into_iter()
                .map(|(key, text)| {
                    let selected = key == value;
                    view! { <option value=key selected=selected class="bg-[Canvas] text-[CanvasText]">{text}</option> }
                })
                .collect_view()}
        </select>
    }
    .into_any()
}
pub fn options(list: List, lang: Lang) -> Vec<(String, String)> {
    list.iter().map(|&(id, en, zh)| (id.into(), if lang.zh() { zh } else { en }.into())).collect()
}

/// Submit button that is disabled and shows a spinner while its form is being sent.
#[component]
pub fn Submit(
    #[prop(into)] class: String,
    #[prop(into)] pending: Signal<bool>,
    #[prop(optional, into)] disabled: Signal<bool>,
    children: Children,
) -> impl IntoView {
    view! {
        <button type="submit" class=class disabled=move || pending.get() || disabled.get()>
            {move || pending.get().then(|| icon("loader-circle", "size-4 animate-spin motion-reduce:animate-none"))}
            {children()}
        </button>
    }
}

/// The error from the last submission, if it failed.
pub fn problem<S, T>(action: ServerAction<S>) -> AnyView
where
    S: ServerFn<Output = T, Error = ServerFnError> + Clone + Send + Sync + 'static,
    T: Clone + Send + Sync + 'static,
{
    let value = action.value();
    let error = move || value.with(|v| v.as_ref().and_then(|r| r.as_ref().err().map(api::message)));
    (move || error().map(|m| notice("danger", &m, "", none()))).into_any()
}

/// A form that is just one button plus hidden fields.
pub fn button_form<S, T>(
    action: ServerAction<S>,
    fields: Vec<(&'static str, String)>,
    class: String,
    text: String,
    disabled: bool,
) -> AnyView
where
    S: ServerFn<Client = BrowserClient, Protocol = Http<PostUrl, Json>, Output = T, Error = ServerFnError>
        + serde::de::DeserializeOwned
        + Clone
        + Send
        + Sync
        + 'static,
    T: Clone + Send + Sync + 'static,
{
    view! {
        <ActionForm action=action>
            {fields.into_iter().map(|(k, v)| view! { <input type="hidden" name=k value=v /> }).collect_view()}
            <Submit class=class pending=action.pending() disabled=Signal::stored(disabled)>
                {text}
            </Submit>
        </ActionForm>
    }
    .into_any()
}

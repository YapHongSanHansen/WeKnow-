use crate::{api, bridge::Bridge, catalog::*, components::*, model::*};
use leptos::prelude::*;
use leptos_meta::Title;

/// "Welcome" in some of the languages new students speak.
const GREETINGS: &[(&str, &str)] = &[
    ("en", "Welcome"),
    ("zh-Hans", "欢迎"),
    ("ar", "أهلاً وسهلاً"),
    ("hi", "स्वागत है"),
    ("es", "Te damos la bienvenida"),
    ("ko", "환영합니다"),
    ("sw", "Karibu"),
    ("ur", "خوش آمدید"),
    ("fr", "Bienvenue"),
    ("ja", "ようこそ"),
    ("yo", "Ẹ káàbọ̀"),
    ("ms", "Selamat datang"),
];

#[component]
pub fn Landing() -> impl IntoView {
    let refresh = expect_context::<Refresh>().0;
    let data = Resource::new(move || refresh.get(), |_| api::get_featured());
    view! {
        <Title text="" />
        <Transition fallback=skeleton>
            {move || Suspend::new(async move {
                match data.await {
                    Ok(p) => draw(p.data, p.lang),
                    Err(e) => failed(&e),
                }
            })}
        </Transition>
    }
}

fn draw(featured: Vec<Ambassador>, lang: Lang) -> AnyView {
    let l = lang.t().landing;
    let services = SERVICES
        .iter()
        .map(|&(id, ..)| {
            view! {
                <li>
                    <a href=format!("/user?service={id}") class="group flex h-full gap-3 rounded-xl p-3 transition-colors hover:bg-accent/60">
                        <span class="flex size-10 shrink-0 items-center justify-center rounded-full bg-accent text-accent-foreground">
                            {icon(service_icon(id), "size-5")}
                        </span>
                        <span>
                            <span class="block font-medium group-hover:underline">{label(SERVICES, id, lang.zh())}</span>
                            <span class="block text-sm text-muted-foreground text-pretty">{label(DESCRIPTIONS, id, lang.zh())}</span>
                        </span>
                    </a>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="welcome -mb-px flex flex-col">
            <div class="mx-auto max-w-3xl px-4 pt-10 text-center sm:px-6 lg:pt-12">
                <h1 class="text-4xl leading-[1.08] font-semibold sm:text-5xl lg:text-6xl">{l.title}</h1>
                <p class="mx-auto mt-4 max-w-2xl text-pretty sm:text-lg">{l.subtitle}</p>
                <div class="mt-6 flex flex-wrap justify-center gap-3">
                    <a href="/user" class=btn("primary", "lg")>{l.cta_user} {icon("arrow-right", "size-4")}</a>
                    <a href="/provider" class=btn("outline", "lg")>{l.cta_provider}</a>
                </div>
            </div>
            <Bridge label=l.bridge_label again=l.bridge_again />
        </section>
        <ul class="mx-auto flex max-w-5xl flex-wrap justify-center gap-x-7 gap-y-2 px-4 py-8 text-lg text-muted-foreground sm:px-6">
            {GREETINGS
                .iter()
                .map(|&(code, word)| view! { <li lang=code dir="auto">{word}</li> })
                .collect_view()}
        </ul>
        <div class="mx-auto max-w-6xl space-y-20 px-4 py-12 sm:px-6">
            <section>
                <h2 class="mb-8 text-3xl font-semibold">{l.how_title}</h2>
                <ol class="grid gap-8 md:grid-cols-3">
                    {l
                        .how
                        .iter()
                        .enumerate()
                        .map(|(i, step)| {
                            view! {
                                <li>
                                    <span class="mb-3 flex size-9 items-center justify-center rounded-full bg-highlight font-heading font-semibold text-highlight-foreground">
                                        {i + 1}
                                    </span>
                                    <h3 class="mb-1 text-lg font-semibold">{step.title}</h3>
                                    <p class="text-muted-foreground text-pretty">{step.body}</p>
                                </li>
                            }
                        })
                        .collect_view()}
                </ol>
            </section>
            <section>
                <div class="mb-6 flex flex-wrap items-end justify-between gap-x-6 gap-y-2">
                    <h2 class="text-3xl font-semibold">{l.people_title}</h2>
                    <a href="/user" class="inline-flex h-10 items-center gap-1.5 font-medium text-primary hover:underline">
                        {l.people_all} {icon("arrow-right", "size-4")}
                    </a>
                </div>
                <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
                    {featured.into_iter().map(|p| ambassador_card(p, lang)).collect_view()}
                </div>
                <ul class="mt-5 flex flex-wrap gap-x-6 gap-y-2 text-sm text-muted-foreground">
                    {l
                        .trust
                        .iter()
                        .map(|&item| {
                            view! { <li class="flex items-center gap-2">{icon("shield-check", "size-4 text-primary")} {item}</li> }
                        })
                        .collect_view()}
                </ul>
            </section>
            <section>
                <h2 class="mb-5 text-3xl font-semibold">{l.services_title}</h2>
                <ul class="-mx-3 grid gap-2 sm:grid-cols-2 lg:grid-cols-3">{services}</ul>
            </section>
            <section class="grid gap-10 rounded-3xl bg-accent/60 p-6 sm:p-10 lg:grid-cols-2">
                <div>
                    <h2 class="mb-4 text-2xl font-semibold">{l.never_title}</h2>
                    <ul class="space-y-2.5">
                        {l
                            .never
                            .iter()
                            .map(|&item| view! { <li class="flex gap-2.5">{icon("x", "mt-1 size-4 text-destructive")} {item}</li> })
                            .collect_view()}
                    </ul>
                    <p class="mt-4 flex gap-2.5 font-medium">{icon("check", "mt-1 size-4 text-success")} {l.never_note}</p>
                </div>
                <div class="space-y-4">
                    <h2 class="text-2xl font-semibold">{l.consult_title}</h2>
                    <p class="text-pretty">{l.consult_body}</p>
                    <div class="flex flex-wrap gap-3">
                        <a href="/user/consult" class=btn("primary", "")>{icon("message-circle", "size-4")} {l.cta_consult}</a>
                        <a href="/user/safety" class=btn("outline", "")>{l.safety_link}</a>
                    </div>
                </div>
            </section>
        </div>
    }
    .into_any()
}

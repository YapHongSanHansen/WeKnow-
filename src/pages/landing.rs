use crate::{api, catalog::*, components::*, model::*};
use leptos::prelude::*;
use leptos_meta::Title;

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
                    <a
                        href=format!("/user?service={id}")
                        class="flex h-full flex-col gap-2 rounded-xl bg-card p-4 ring-1 ring-foreground/10 transition-shadow hover:shadow-md"
                    >
                        {icon(service_icon(id), "size-6 text-primary")}
                        <span class="font-medium">{label(SERVICES, id, lang.zh())}</span>
                        <span class="text-sm text-muted-foreground text-pretty">{label(DESCRIPTIONS, id, lang.zh())}</span>
                    </a>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="border-b bg-gradient-to-b from-accent/70 to-background">
            <div class="mx-auto grid max-w-6xl gap-10 px-4 py-14 sm:px-6 lg:grid-cols-[1.15fr_1fr] lg:items-center lg:py-20">
                <div class="space-y-6">
                    <p class="text-sm font-medium text-accent-foreground">{l.eyebrow}</p>
                    <h1 class="text-4xl leading-[1.1] font-semibold sm:text-5xl">{l.title}</h1>
                    <p class="max-w-xl text-lg text-muted-foreground text-pretty">{l.subtitle}</p>
                    <div class="flex flex-wrap gap-3">
                        <a href="/user" class=btn("primary", "lg")>{l.cta_user} {icon("arrow-right", "size-4")}</a>
                        <a href="/provider" class=btn("outline", "lg")>{l.cta_provider}</a>
                    </div>
                    <ul class="grid gap-2 pt-2 text-sm sm:grid-cols-2">
                        {l
                            .trust
                            .iter()
                            .map(|&item| {
                                view! { <li class="flex items-center gap-2">{icon("shield-check", "size-4 text-primary")} {item}</li> }
                            })
                            .collect_view()}
                    </ul>
                </div>
                <div class="grid grid-cols-1 gap-4">{featured.into_iter().map(|p| ambassador_card(p, lang)).collect_view()}</div>
            </div>
        </section>
        <div class="mx-auto max-w-6xl space-y-16 px-4 py-14 sm:px-6">
            <section>
                <h2 class="mb-6 text-2xl font-semibold">{l.how_title}</h2>
                <ol class="grid gap-4 md:grid-cols-3">
                    {l
                        .how
                        .iter()
                        .enumerate()
                        .map(|(i, step)| {
                            view! {
                                <li class=CARD>
                                    <span class="mb-3 flex size-8 items-center justify-center rounded-full bg-primary font-heading text-sm font-semibold text-primary-foreground">
                                        {i + 1}
                                    </span>
                                    <h3 class="mb-1 font-semibold">{step.title}</h3>
                                    <p class="text-sm text-muted-foreground text-pretty">{step.body}</p>
                                </li>
                            }
                        })
                        .collect_view()}
                </ol>
            </section>
            <section>
                <h2 class="mb-6 text-2xl font-semibold">{l.services_title}</h2>
                <ul class="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">{services}</ul>
            </section>
            <section class="grid gap-6 lg:grid-cols-2">
                <div class="rounded-xl bg-card p-6 ring-1 ring-foreground/10">
                    <h2 class="mb-4 text-xl font-semibold">{l.never_title}</h2>
                    <ul class="space-y-2.5">
                        {l
                            .never
                            .iter()
                            .map(|&item| view! { <li class="flex gap-2.5 text-sm">{icon("x", "mt-0.5 size-4 text-destructive")} {item}</li> })
                            .collect_view()}
                    </ul>
                    <p class="mt-4 flex gap-2.5 text-sm text-muted-foreground">
                        {icon("check", "mt-0.5 size-4 text-success")} {l.never_note}
                    </p>
                </div>
                <div class="flex flex-col justify-between gap-6 rounded-xl bg-primary p-6 text-primary-foreground">
                    <div class="space-y-2">
                        {icon("message-circle", "size-7")} <h2 class="text-xl font-semibold">{l.consult_title}</h2>
                        <p class="text-primary-foreground/85 text-pretty">{l.consult_body}</p>
                    </div>
                    <div class="flex flex-wrap gap-3">
                        <a href="/user/consult" class=btn("secondary", "")>{l.cta_consult}</a>
                        <a href="/user/safety" class="inline-flex h-10 items-center rounded-lg px-4 text-sm font-medium hover:bg-primary-foreground/15">
                            {l.safety_link}
                        </a>
                    </div>
                </div>
            </section>
        </div>
    }
    .into_any()
}

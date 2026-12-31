//! Sign in and registration. Nothing links here: the page only appears when someone goes to /signin.
use crate::{api, components::*, model::*};
use leptos::{form::ActionForm, prelude::*};
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;

#[component]
pub fn SignInPage() -> impl IntoView {
    let query = use_query_map();
    let refresh = expect_context::<Refresh>().0;
    let data = Resource::new(move || refresh.get(), |_| api::get_sign_in());
    // Kept outside the loaded content so a failed attempt stays on the same tab.
    let creating = RwSignal::new(query.with_untracked(|q| q.get("mode").as_deref() == Some("register")));
    view! {
        <Title text="Sign in" />
        <div class="mx-auto w-full max-w-md px-4 py-10 sm:py-16">
            <Transition fallback=skeleton>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(p) => draw(p.data, p.lang, creating),
                        Err(e) => failed(&e),
                    }
                })}
            </Transition>
        </div>
    }
}

fn draw(info: Welcome, lang: Lang, creating: RwSignal<bool>) -> AnyView {
    let t = lang.t();
    let a = t.auth;
    if let Some(me) = info.me {
        let home = if me.role == "provider" { "/provider" } else { "/user" };
        return view! {
            <div class="space-y-5 rounded-2xl bg-card p-6 text-center ring-1 ring-foreground/10 sm:p-8">
                {avatar(&me.name, me.verified(), "size-16 text-xl", t)}
                <div class="space-y-1">
                    <h1 class="text-2xl font-semibold">{fmt(a.already_title, &[("name", &me.name)])}</h1>
                    <p class="text-muted-foreground">{a.already_body}</p>
                </div>
                <div class="flex flex-col gap-2">
                    <a href=home class=btn("primary", "lg")>{a.continue_}</a>
                    {button_form(
                        action::<api::SignOut, _>(),
                        vec![],
                        format!("{} w-full", btn("outline", "lg")),
                        t.account.sign_out.into(),
                        false,
                    )}
                </div>
            </div>
        }
        .into_any();
    }
    let sign_in = action::<api::SignIn, _>();
    let register = action::<api::Register, _>();
    let tab = move |register: bool, text: &'static str| {
        view! {
            <button
                type="button"
                role="tab"
                aria-selected=move || (creating.get() == register).to_string()
                on:click=move |_| creating.set(register)
                class=move || {
                    format!(
                        "h-10 rounded-lg text-sm font-medium transition-colors outline-none focus-visible:ring-3 focus-visible:ring-ring/50 {}",
                        if creating.get() == register {
                            "bg-card text-foreground shadow-sm"
                        } else {
                            "text-muted-foreground hover:text-foreground"
                        },
                    )
                }
            >
                {text}
            </button>
        }
    };
    let role = move |value: &'static str,
                     name: &'static str,
                     title: &'static str,
                     hint: &'static str,
                     checked: bool| {
        view! {
            <label class="flex h-full cursor-pointer flex-col gap-1 rounded-lg border border-input bg-card p-3 transition-colors hover:bg-muted has-[:checked]:border-primary has-[:checked]:bg-accent has-[:focus-visible]:ring-3 has-[:focus-visible]:ring-ring/50">
                <input type="radio" name="role" value=value checked=checked class="sr-only" />
                {icon(name, "size-5 text-primary")}
                <span class="font-medium">{title}</span>
                <span class="text-sm text-muted-foreground">{hint}</span>
            </label>
        }
    };
    view! {
        <div class="rounded-2xl bg-card p-6 ring-1 ring-foreground/10 sm:p-8">
            {info.registration_open.then(|| view! {
            <div role="tablist" class="mb-6 grid grid-cols-2 gap-1 rounded-xl bg-muted p-1">
                {tab(false, a.sign_in_tab)} {tab(true, a.register_tab)}
            </div>
            })}
            // Both forms stay on the page; the inactive one is hidden, so typed text survives switching tabs.
            <div role="tabpanel" class="space-y-6" hidden=move || info.registration_open && creating.get()>
                <div class="space-y-1">
                    <h1 class="text-2xl font-semibold">{a.sign_in_title}</h1>
                    <p class="text-muted-foreground">{a.sign_in_subtitle}</p>
                </div>
                <ActionForm action=sign_in attr:class="space-y-5">
                    {field(
                        "signin-email",
                        a.email,
                        "",
                        view! {
                            <input id="signin-email" name="email" type="email" autocomplete="username" spellcheck="false" autocapitalize="none" required class=INPUT />
                        }
                            .into_any(),
                    )} {password("signin-password", "", "current-password", lang)} {problem(sign_in)}
                    <Submit class=format!("{} w-full", btn("primary", "lg")) pending=sign_in.pending()>
                        {a.sign_in_submit}
                    </Submit>
                </ActionForm>
            </div>
            {info.registration_open.then(|| view! {
            <div role="tabpanel" class="space-y-6" hidden=move || !creating.get()>
                <div class="space-y-1">
                    <h1 class="text-2xl font-semibold">{a.register_title}</h1>
                    <p class="text-muted-foreground">{a.register_subtitle}</p>
                </div>
                <ActionForm action=register attr:class="space-y-5">
                    <fieldset class="space-y-2">
                        <legend class="text-sm font-medium">{a.role}</legend>
                        <div class="grid grid-cols-2 gap-2">
                            {role("student", "graduation-cap", a.role_student, a.role_student_hint, true)}
                            {role("provider", "hand-helping", a.role_provider, a.role_provider_hint, false)}
                        </div>
                    </fieldset>
                    {field(
                        "register-name",
                        a.name,
                        a.name_hint,
                        view! { <input id="register-name" name="name" autocomplete="name" required minlength="2" maxlength="80" class=INPUT /> }
                            .into_any(),
                    )}
                    {field(
                        "register-email",
                        a.email,
                        &fmt(a.email_hint, &[("domains", &info.domains)]),
                        view! {
                            <input id="register-email" name="email" type="email" autocomplete="username" spellcheck="false" autocapitalize="none" required maxlength="120" class=INPUT />
                        }
                            .into_any(),
                    )} {password("register-password", a.password_hint, "new-password", lang)}
                    <label class="flex cursor-pointer items-start gap-3 text-sm">
                        <input type="checkbox" name="consent" required class=CHECK />
                        <span class="text-pretty text-muted-foreground">{a.consent}</span>
                    </label>
                    {problem(register)}
                    <Submit class=format!("{} w-full", btn("primary", "lg")) pending=register.pending()>
                        {a.register_submit}
                    </Submit>
                    <div class="rounded-lg bg-muted p-4">
                        <p class="mb-2 text-sm font-medium">{a.next_title}</p>
                        <ol class="list-decimal space-y-1 pl-5 text-sm text-muted-foreground">
                            {a.next.iter().map(|&step| view! { <li>{step}</li> }).collect_view()}
                        </ol>
                    </div>
                </ActionForm>
            </div>
            })}
        </div>
    }
    .into_any()
}

fn password(id: &'static str, hint: &str, autocomplete: &'static str, lang: Lang) -> AnyView {
    let a = lang.t().auth;
    let shown = RwSignal::new(false);
    let min = (autocomplete == "new-password").then_some("8");
    let control = view! {
        <div class="relative">
            <input
                id=id
                name="password"
                type=move || if shown.get() { "text" } else { "password" }
                autocomplete=autocomplete
                required
                minlength=min
                maxlength="200"
                class=format!("{INPUT} pr-16")
            />
            <button
                type="button"
                aria-pressed=move || shown.get().to_string()
                on:click=move |_| shown.update(|v| *v = !*v)
                class="absolute inset-y-0 right-0 flex min-w-14 items-center justify-center rounded-r-lg px-3 text-sm font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                {move || if shown.get() { a.hide_password } else { a.show_password }}
            </button>
        </div>
    };
    field(id, a.password, hint, control.into_any())
}

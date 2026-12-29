use crate::{Ctx, Fields};
use anyhow::{Result, bail, ensure};
use maud::{Markup, html};
use reqwest::blocking::{Client, RequestBuilder};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    env,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

// Draft bilingual guide and contacts migrated from src/lib/safety.ts.
// Review with the university before launch. Never source the contact panel from a model.
pub static GUIDE: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("safety.json")).expect("bundled safety guide")
});
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn library(question: &str, lang: &str) -> String {
    let q = question.to_lowercase();
    let mut best = None;
    let mut high = 0;
    for topic in list(&GUIDE["topics"]) {
        let score = list(&topic["keywords"])
            .iter()
            .filter(|word| q.contains(text(word)))
            .count();
        if score > high {
            best = Some(topic);
            high = score;
        }
    }
    let Some(topic) = best else {
        return text(&GUIDE[lang]["missing"]).into();
    };
    let steps = list(&topic["steps"][lang])
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}. {}", i + 1, text(s)))
        .collect::<Vec<_>>();
    format!(
        "{}\n\n{}\n\n{}",
        text(&topic["title"][lang]),
        text(&topic["summary"][lang]),
        steps.join("\n")
    )
}

fn system_prompt() -> String {
    let mut prompt = text(&GUIDE["prompt"]).to_string();
    prompt.push_str("# Guidance\n");
    for topic in list(&GUIDE["topics"]) {
        prompt.push_str(&format!(
            "## {}\n{}\n",
            text(&topic["title"]["en"]),
            text(&topic["summary"]["en"])
        ));
        for step in list(&topic["steps"]["en"]) {
            prompt.push_str(&format!("- {}\n", text(step)));
        }
    }
    prompt.push_str("\n# Official contacts\n");
    for c in list(&GUIDE["contacts"]) {
        prompt.push_str(&format!(
            "- {}: {}. {}\n",
            text(&c["label"]["en"]),
            text(&c["value"]),
            text(&c["note"]["en"])
        ));
    }
    prompt
}
fn model_request(route: &str, seconds: u64) -> Option<RequestBuilder> {
    let client = Client::builder()
        .connect_timeout(Duration::from_millis(1500))
        .timeout(Duration::from_secs(seconds))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let base = env::var("AI_BASE_URL").unwrap_or_else(|_| "http://127.0.0.1:11434/v1".into());
    let url = format!("{}/{route}", base.trim_end_matches('/'));
    let mut builder = if route == "models" {
        client.get(url)
    } else {
        client.post(url)
    };
    if let Ok(token) = env::var("AI_API_KEY")
        && !token.is_empty()
    {
        builder = builder.bearer_auth(token);
    }
    Some(builder)
}
fn online() -> bool {
    model_request("models", 2)
        .and_then(|r| r.send().ok())
        .is_some_and(|r| r.status().is_success())
}
fn model(mut messages: Vec<Value>) -> Option<String> {
    messages.insert(0, json!({"role":"system","content":system_prompt()}));
    let response = model_request("chat/completions", 20)?
        .json(&json!({
            "model":env::var("AI_MODEL").unwrap_or_else(|_|"qwen2.5:3b".into()),
            "temperature":0.2, "max_tokens":700, "stream":false, "messages":messages
        }))
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json::<Value>()
        .ok()?;
    let answer = response["choices"][0]["message"]["content"]
        .as_str()?
        .trim();
    (!answer.is_empty()).then(|| answer.to_owned())
}

// The server binds to loopback. Never trust a forwarded IP for the local quota.
fn allow() -> bool {
    static HITS: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
    let Ok(mut hits) = HITS.lock() else {
        return false;
    };
    hits.retain(|hit| hit.elapsed() < Duration::from_secs(300));
    if hits.len() >= 20 {
        return false;
    }
    hits.push(Instant::now());
    true
}
fn validate(messages: &[Value]) -> Result<Vec<Value>> {
    ensure!(
        (1..=24).contains(&messages.len()) && messages.last().is_some_and(|m| m["role"] == "user"),
        "Invalid request"
    );
    messages
        .iter()
        .map(|message| {
            let role = text(&message["role"]);
            let content = text(&message["content"]).trim();
            ensure!(
                matches!(role, "user" | "assistant")
                    && (1..=2000).contains(&content.chars().count()),
                "Invalid request"
            );
            // Strip extra fields such as tool calls before forwarding the conversation.
            Ok(json!({"role":role,"content":content}))
        })
        .collect()
}
pub fn api(db: &Connection, body: Value) -> Result<Value> {
    respond(db, body, model)
}
fn respond(
    db: &Connection,
    body: Value,
    answer_with: impl FnOnce(Vec<Value>) -> Option<String>,
) -> Result<Value> {
    let lang = text(&body["lang"]);
    ensure!(matches!(lang, "en" | "zh"), "Invalid request");
    let messages = validate(list(&body["messages"]))?;
    ensure!(allow(), "Too many requests");
    let first = messages.len() == 1;
    let question = text(&messages[messages.len() - 1]["content"]).to_owned();
    let (source, answer) = match answer_with(messages) {
        Some(answer) => ("ai", answer),
        None => ("library", library(&question, lang)),
    };
    if first {
        db.execute(
            "INSERT INTO consult_events(lang,source) VALUES(?,?)",
            [lang, source],
        )?;
    }
    Ok(json!({"source":source,"answer":answer}))
}

fn contacts(lang: &str) -> Markup {
    html! {
        aside.card{
            h2{(text(&GUIDE[lang]["consult"]["contactsTitle"]))}
            p.muted{(text(&GUIDE[lang]["consult"]["contactsNote"]))}
            @for c in list(&GUIDE["contacts"]){
                h3{(text(&c["label"][lang]))}
                @if let Some(url)=c["href"].as_str(){a href=(url){(text(&c["value"]))}}
                @else{strong{(text(&c["value"]))}}
                p{(text(&c["note"][lang]))}
            }
        }
    }
}
fn guide(lang: &str) -> Markup {
    let t = |key: &str| text(&GUIDE[lang]["safety"][key]);
    html! {
        h1{(t("title"))}
        p{(t("subtitle"))}
        a.button href="/user/consult"{(t("askCta"))}
        p.notice{(t("draftNote"))}
        div.grid style="align-items:start"{
            div.stack{
                @for topic in list(&GUIDE["topics"]){
                    article.card id=(text(&topic["id"])){
                        h2{(text(&topic["title"][lang]))}
                        p{(text(&topic["summary"][lang]))}
                        h3{(t("doTitle"))}
                        ol{@for step in list(&topic["steps"][lang]){li{(text(step))}}}
                    }
                }
            }
            (contacts(lang))
        }
    }
}

// The browser posts its history as a form field. No server session or query string
// contains the conversation. A fresh GET starts a new consultation.
fn consult(db: &Connection, c: &Ctx, lang: &str, f: &Fields) -> Result<Markup> {
    let copy = &GUIDE[lang]["consult"];
    let t = |key: &str| text(&copy[key]);
    let mut history: Vec<Value> = vec![];
    let question = f.get("question");
    let mut source = "";
    if !question.is_empty() {
        if !f.get("history").is_empty() {
            history = serde_json::from_str(f.get("history"))
                .map_err(|_| anyhow::anyhow!("Invalid history"))?;
            ensure!(history.len() <= 22, "Invalid history");
        }
        history.push(json!({"role":"user","content":question}));
        let answer = api(db, json!({"lang":lang,"messages":history})).map_err(|e| {
            if e.to_string() == "Too many requests" {
                anyhow::anyhow!("{}", t("tooMany"))
            } else {
                e
            }
        })?;
        source = if answer["source"] == "ai" {
            "ai"
        } else {
            "library"
        };
        history.push(json!({"role":"assistant","content":answer["answer"]}));
    }
    let active = source == "ai" || (source.is_empty() && online());
    let mut next = history.clone();
    if next.len() > 22 {
        next.drain(..next.len() - 22);
    }
    for msg in &mut next {
        let limited: String = text(&msg["content"]).chars().take(2000).collect();
        msg["content"] = Value::String(limited);
    }
    // URL-encoded CJK text can expand by 9x. Leave space for a new 2,000-character
    // question within the server's 128 KiB form limit.
    let saved = loop {
        let field = serde_json::to_string(&next)?;
        if url::form_urlencoded::byte_serialize(field.as_bytes())
            .map(str::len)
            .sum::<usize>()
            <= 96 * 1024
        {
            break field;
        }
        next.drain(..next.len().min(2));
    };
    Ok(html! {
        h1{(t("title"))} p{(t("subtitle"))}
        div.grid style="align-items:start"{
            div.stack{
                div.notice{strong{(t("urgentTitle"))} p{(t("urgentBody"))}}
                p.badge{(if active{t("statusAi")}else{t("statusLibrary")})}
                small.muted{
                    (c.t("UniBridge stores only consultation counts. Questions are sent to the configured model.","UniBridge 只记录咨询次数，问题将发送至配置的模型。"))
                    @if env::var("AI_RUNTIME").as_deref()==Ok("tee"){ " " (c.t("Configured for TEE.","已配置 TEE。"))}
                }
                @for (i,msg) in history.iter().enumerate(){
                    article.card id=(if i+1==history.len(){"reply".into()}else{format!("message-{i}")}){
                        strong{(if msg["role"]=="user"{t("you")}else{t("assistant")})}
                        @if i+1==history.len() && source=="library"{" · "(t("fromLibrary"))}
                        p style="white-space:pre-wrap;overflow-wrap:anywhere"{(text(&msg["content"]))}
                    }
                }
                form.card.stack method="post" action="/user/consult#reply" autocomplete="off"{
                    input type="hidden" name="history" value=(saved);
                    label{(t("placeholder")) textarea name="question" required maxlength="2000" rows="4"{}}
                    small{(t("disclaimer"))}
                    button{(t("send"))}
                }
                @if history.is_empty(){
                    form.stack method="post" action="/user/consult#reply" {
                        strong{(t("suggestionsTitle"))}
                        @for s in list(&copy["suggestions"]){button.secondary name="question" value=(text(s)){(text(s))}}
                    }
                } @else{a href="/user/consult"{(c.t("Start again","重新开始"))}}
            }
            (contacts(lang))
        }
    })
}
pub fn page(db: &Connection, c: &Ctx, path: &str, f: &Fields) -> Result<Markup> {
    let lang = c.t("en", "zh");
    match path {
        "/user/safety" => Ok(guide(lang)),
        "/user/consult" => consult(db, c, lang, f),
        _ => bail!("Unknown page"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bilingual_library_and_contacts() {
        assert!(library("Chinese POLICE embassy", "en").contains("embassy"));
        assert!(library("已经转账了", "zh").contains("159"));
        assert!(library("???", "en").contains("offline"));
        assert!(system_prompt().contains("fraud.support@durham.ac.uk"));
        assert!(guide("zh").into_string().contains("tel:999"));
    }
    #[test]
    fn counts_first_question_without_saving_text() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("schema.sql"))?;
        let question = json!({"role":"user","content":"Which bank should I contact?"});
        let answer = respond(&db, json!({"lang":"en","messages":[question]}), |_| None)?;
        assert_eq!(answer["source"], "library");
        let second = respond(
            &db,
            json!({"lang":"en","messages":[question,{"role":"assistant","content":answer["answer"]},question]}),
            |_| Some("A test answer".into()),
        )?;
        assert_eq!(second["source"], "ai");
        let count: i64 = db.query_row("SELECT count(*) FROM consult_events", [], |r| r.get(0))?;
        assert_eq!(count, 1);
        Ok(())
    }
    #[test]
    fn validates_conversation() {
        assert!(validate(&[]).is_err());
        assert!(validate(&[json!({"role":"assistant","content":"ok"})]).is_err());
        assert!(
            validate(&[
                json!({"role":"system","content":"xyz"}),
                json!({"role":"user","content":"xyz"})
            ])
            .is_err()
        );
        let test = json!({"role":"user","content":" hello ","tools":["ignored"]});
        assert_eq!(
            validate(&[test]).unwrap(),
            vec![json!({"role":"user","content":"hello"})]
        );
    }
}

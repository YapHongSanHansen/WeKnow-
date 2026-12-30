use super::Ctx;
use crate::model::{Answer, ConsultInfo, Contact, Guide, Message, Topic};
use anyhow::{Result, ensure};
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
pub static GUIDE: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("safety.json")).expect("bundled safety guide"));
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
        let score = list(&topic["keywords"]).iter().filter(|word| q.contains(text(word))).count();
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
    format!("{}\n\n{}\n\n{}", text(&topic["title"][lang]), text(&topic["summary"][lang]), steps.join("\n"))
}

fn system_prompt() -> String {
    let mut prompt = text(&GUIDE["prompt"]).to_string();
    prompt.push_str("# Guidance\n");
    for topic in list(&GUIDE["topics"]) {
        prompt.push_str(&format!("## {}\n{}\n", text(&topic["title"]["en"]), text(&topic["summary"]["en"])));
        for step in list(&topic["steps"]["en"]) {
            prompt.push_str(&format!("- {}\n", text(step)));
        }
    }
    prompt.push_str("\n# Official contacts\n");
    for c in list(&GUIDE["contacts"]) {
        prompt.push_str(&format!("- {}: {}. {}\n", text(&c["label"]["en"]), text(&c["value"]), text(&c["note"]["en"])));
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
    let mut builder = if route == "models" { client.get(url) } else { client.post(url) };
    if let Ok(token) = env::var("AI_API_KEY")
        && !token.is_empty()
    {
        builder = builder.bearer_auth(token);
    }
    Some(builder)
}
fn online() -> bool {
    model_request("models", 2).and_then(|r| r.send().ok()).is_some_and(|r| r.status().is_success())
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
    let answer = response["choices"][0]["message"]["content"].as_str()?.trim();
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
                matches!(role, "user" | "assistant") && (1..=2000).contains(&content.chars().count()),
                "Invalid request"
            );
            // Strip extra fields such as tool calls before forwarding the conversation.
            Ok(json!({"role":role,"content":content}))
        })
        .collect()
}
fn respond(db: &Connection, body: Value, answer_with: impl FnOnce(Vec<Value>) -> Option<String>) -> Result<Value> {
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
        db.execute("INSERT INTO consult_events(lang,source) VALUES(?,?)", [lang, source])?;
    }
    Ok(json!({"source":source,"answer":answer}))
}

fn contacts(lang: &str) -> Vec<Contact> {
    list(&GUIDE["contacts"])
        .iter()
        .map(|c| Contact {
            label: text(&c["label"][lang]).into(),
            value: text(&c["value"]).into(),
            href: c["href"].as_str().map(Into::into),
            note: text(&c["note"][lang]).into(),
        })
        .collect()
}
pub fn guide(c: &Ctx) -> Guide {
    let lang = c.t("en", "zh");
    let topics = list(&GUIDE["topics"])
        .iter()
        .map(|topic| Topic {
            id: text(&topic["id"]).into(),
            title: text(&topic["title"][lang]).into(),
            summary: text(&topic["summary"][lang]).into(),
            steps: list(&topic["steps"][lang]).iter().map(|s| text(s).into()).collect(),
        })
        .collect();
    Guide { topics, contacts: contacts(lang) }
}
pub fn consult_info(c: &Ctx) -> ConsultInfo {
    ConsultInfo {
        contacts: contacts(c.t("en", "zh")),
        online: online(),
        tee: env::var("AI_RUNTIME").as_deref() == Ok("tee"),
    }
}
/// Answers the last question. The conversation itself is never stored.
pub fn ask(db: &Connection, c: &Ctx, messages: &[Message]) -> Result<Answer> {
    let lang = c.t("en", "zh");
    let reply = respond(db, json!({"lang": lang, "messages": messages}), model).map_err(|e| {
        if e.to_string() == "Too many requests" { anyhow::anyhow!("{}", c.lang().t().consult.too_many) } else { e }
    })?;
    Ok(Answer { source: text(&reply["source"]).into(), answer: text(&reply["answer"]).into() })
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
        assert!(contacts("zh").iter().any(|c| c.href.as_deref() == Some("tel:999")));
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
        assert!(validate(&[json!({"role":"system","content":"xyz"}), json!({"role":"user","content":"xyz"})]).is_err());
        let test = json!({"role":"user","content":" hello ","tools":["ignored"]});
        assert_eq!(validate(&[test]).unwrap(), vec![json!({"role":"user","content":"hello"})]);
    }
}

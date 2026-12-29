use anyhow::Result;
use reqwest::{blocking::Client, redirect};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    time::Duration,
};

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn pilot_over_http() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut server = Server(
        Command::new(env!("CARGO_BIN_EXE_unibridge"))
            .current_dir(dir.path())
            .env("PORT", "0")
            .env_remove("UNIBRIDGE_DB")
            .env_remove("UNIBRIDGE_ADMIN_PASSWORD")
            .env_remove("AI_API_KEY")
            .env("ALLOWED_EMAIL_DOMAINS", "durham.ac.uk")
            .env("AI_BASE_URL", "http://127.0.0.1:0")
            .stdout(Stdio::piped())
            .spawn()?,
    );
    let mut line = String::new();
    BufReader::new(server.0.stdout.take().unwrap()).read_line(&mut line)?;
    let url = line.split_whitespace().nth(3).unwrap();
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .redirect(redirect::Policy::none())
        .build()?;
    let get = |path: &str| client.get(format!("{url}{path}"));
    let post = |path: &str| client.post(format!("{url}{path}"));
    for path in [
        "/",
        "/user",
        "/user/bookings",
        "/user/setup",
        "/user/safety",
        "/user/consult",
        "/user/report",
        "/provider",
        "/provider/setup",
        "/admin",
        "/admin/verifications",
        "/admin/providers",
        "/admin/reports",
        "/admin/bookings",
        "/signin",
    ] {
        let reply = get(path).send()?;
        assert_eq!(reply.status(), 200, "{path}");
        assert!(reply.text()?.contains("UniBridge"), "{path}");
    }
    assert!(get("/").send()?.text()?.contains("data-exact-layout"));
    assert!(
        get("/language/zh").send()?.headers()["set-cookie"]
            .to_str()?
            .starts_with("ub_lang=zh")
    );
    assert!(
        get("/")
            .header("cookie", "ub_lang=zh")
            .send()?
            .text()?
            .contains("lang=\"zh\"")
    );
    assert!(
        get("/user")
            .header("cookie", "ub_lang=zh")
            .send()?
            .text()?
            .contains("寻找向导")
    );
    assert!(
        !get("/user?degree=impossible")
            .send()?
            .text()?
            .contains("/user/find/")
    );
    assert!(
        get(
            "/user?level=masters&language=cmn&degree=finance&service=banking&gender=female&max=1800"
        )
        .send()?
        .text()?
        .contains("/user/find/prov-xinyi")
    );
    let page = get("/user/find/prov-xinyi")
        .send()?
        .error_for_status()?
        .text()?;
    let slot = page
        .split("name=\"slot\"")
        .nth(1)
        .unwrap()
        .split("value=\"")
        .nth(2)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let request = [
        ("provider", "prov-xinyi"),
        ("rate", "1800"),
        ("location", "su"),
        ("service", "banking"),
        ("slot", slot),
    ];
    let res = post("/book/request").form(&request).send()?;
    assert_eq!(res.status(), 303);
    let location = res.headers()["location"].to_str()?;
    let id = location.rsplit('/').next().unwrap();
    assert_eq!(post("/book/request").form(&request).send()?.status(), 400);
    assert_eq!(get(location).send()?.status(), 200);
    assert!(
        get(location)
            .header("cookie", "ub_user=stu-jing")
            .send()?
            .status()
            .is_client_error()
    );
    for action in ["accept", "pay", "complete", "review"] {
        let r = post(&format!("/book/{action}"))
            .form(&[
                ("id", id),
                ("rating", "5"),
                ("comment", "Clear and helpful"),
            ])
            .send()?;
        assert_eq!(r.status(), 303, "{action}");
    }
    assert!(
        get("/user/find/prov-xinyi")
            .send()?
            .text()?
            .contains("Clear and helpful")
    );
    assert_eq!(
        post("/admin/payout").form(&[("id", id)]).send()?.status(),
        303
    );
    assert_eq!(
        post("/admin/reset")
            .header("origin", "https://example.org")
            .form(&[("confirm", "1")])
            .send()?
            .status(),
        403
    );
    let response = post("/api/consult")
        .json(&serde_json::json!({"lang":"en","messages":[{"role":"user","content":"bank scam"}]}))
        .send()?;
    assert_eq!(response.headers()["x-consult-source"], "library");
    let auth = post("/auth/register")
        .form(&[
            ("role", "student"),
            ("email", "pilot@durham.ac.uk"),
            ("name", "Test Student"),
            ("password", "sample test password"),
            ("consent", "on"),
        ])
        .send()?;
    assert_eq!(auth.status(), 303);
    let cookie = auth.headers()["set-cookie"]
        .to_str()?
        .split(';')
        .next()
        .unwrap();
    assert!(
        get("/user/setup")
            .header("cookie", cookie)
            .send()?
            .text()?
            .contains("Test Student")
    );
    assert_eq!(
        get("/provider").header("cookie", cookie).send()?.status(),
        403
    );
    assert_eq!(
        post("/auth/signout")
            .header("cookie", cookie)
            .send()?
            .status(),
        303
    );
    assert!(
        !get("/user/setup")
            .header("cookie", cookie)
            .send()?
            .text()?
            .contains("Test Student")
    );
    Ok(())
}

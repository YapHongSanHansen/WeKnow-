use exact_static_web::{Build, build};
use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let app = PathBuf::from(args.next().expect("app folder"));
    let destination = PathBuf::from(args.next().expect("HTML destination"));
    let scratch = tempfile::tempdir()?;
    let out = scratch.path().join("site");
    let document = out.join("index.html");
    let result = std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            build(&Build {
                app,
                out,
                development: false,
                fragment: None,
            })
        })?
        .join()
        .expect("Exact renderer");
    let report = serde_json::to_value(result)?;
    if report["verdict"] != "pass" {
        return Err(std::io::Error::other(report.to_string()));
    }
    let html = std::fs::read_to_string(document)?;
    assert!(html.contains("data-exact-layout") && html.contains("UniBridge"));
    std::fs::write(destination, html)
}

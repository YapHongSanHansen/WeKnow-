# UniBridge

A bilingual Durham pilot where new international students book one-to-one help from verified senior students and university staff.

The whole app is Rust: [Leptos](https://github.com/leptos-rs/leptos) 0.8 draws every screen on the server and then runs it in the browser as WebAssembly, on top of an Axum server and a SQLite database. There is no Node.js server and no external database.

## Run it

You need stable Rust, a C toolchain for SQLite (on Windows, the Visual Studio C++ build tools), the WebAssembly target and `cargo-leptos`:

```powershell
rustup target add wasm32-unknown-unknown
cargo install cargo-leptos --locked
cargo leptos watch
```

Open http://127.0.0.1:3200. Pages rebuild and reload as you edit. The first run creates a demo database at `.data/demo.sqlite`. Set `PORT` to use another port.

For an optimised build, run `cargo leptos build --release`. It needs two things to run: `target/release/unibridge.exe` and the `target/site` folder (set `LEPTOS_SITE_ROOT` if it is not at that path).

## The areas

| Address | What is there |
| --- | --- |
| `/` | Overview, services and safety promises |
| `/user` | Every ambassador, filtered by study level, language, degree, service, gender, day and rate. Also bookings, consultation, safety guide, reports and account setup |
| `/provider` | Ambassador requests, sessions, earnings and profile. Services and weekly times are posted at `/provider/offer` |
| `/admin` | Verifications, ambassador approvals, bookings and payouts, reports, key numbers. English only |
| `/signin` | Sign in or create an account. Nothing links here on purpose; type the address |

Signing in is optional. Anyone not signed in browses as a demo account chosen with **Viewing as**. Every demo account can also be signed into with its email (shown in `/admin/verifications`) and the password `bridge-demo-2026`, for example `mei.lin@durham.example`.

### A booking, start to finish

As Lin Mei, pick Wang Xinyi, choose a length, day and time, and send the request. In `/provider`, accept it as Wang Xinyi. Pay in `/user/bookings`, mark it done in `/provider`, then leave a review. `/admin/bookings` shows the 75/25 split and the payout.

## What is real and what is a stand-in

- **Working:** booking rules, availability, double-booking protection, the fee split, reviews, reports, approvals, accounts, sessions and the sign-in lockout. Every rule is enforced on the server.
- **Stand-ins:** payments, payouts and refunds are only recorded, no confirmation email is sent, and no ID photo is uploaded.
- **Draft:** the safety guide needs review by the university's anti-fraud team.
- **Local by default:** the server only listens on this computer unless public demo mode is enabled. Local admin is open unless you set a password.

## Vercel demo

Use the repository root with the Container preset and no custom build command. `vercel.json` selects the container runtime. `Dockerfile.vercel` runs `cargo leptos build --release --cargo-locked` to build the server with `ssr` and the browser with `hydrate`, then packages both the executable and the site files. A plain Cargo build misses the browser assets.

The container enables `UNIBRIDGE_PUBLIC_DEMO=1` and listens on Vercel's `PORT`. Registration and imported databases are disabled. Admin pages and admin API calls return 403 unless you set `UNIBRIDGE_ADMIN_PASSWORD` (at least 16 ASCII characters) in the project's environment and redeploy.

Use fictional data only. Visitors can switch between shared demo accounts. Each running instance keeps its own temporary SQLite database under `/tmp`. Data can disappear on restart or differ between requests served by different instances.

## Settings

Copy `.env.example` to `.env.local`. Every setting is optional.

- `ALLOWED_EMAIL_DOMAINS`: who can register, comma separated. Default `durham.ac.uk`.
- `UNIBRIDGE_ADMIN_PASSWORD`: locks `/admin` behind this password (username `admin`).
- `UNIBRIDGE_DB`: use an imported database. It must have an admin password set to open `/admin`, and it cannot be reset.
- `AI_BASE_URL`, `AI_MODEL`, `AI_API_KEY`, `AI_RUNTIME`: the consultation model, any OpenAI-compatible endpoint. Default is Ollama on this machine. Without a model, answers come from the safety guide and say so. Conversations are never stored, only counted.

## Where things are

- `src/app.rs`: document, header, navigation and routes.
- `src/pages/`: the screens, one file per area.
- `src/components.rs`: shared building blocks.
- `src/api.rs`: server functions, the only way screens read or change data.
- `src/server/`: the rules, database, accounts and AI connection. Never sent to the browser.
- `src/i18n.rs`: all student and ambassador text. English and Chinese share one type, so a missing translation does not compile.
- `src/catalog.rs`: services, languages, study levels and public meeting points.
- `style/main.css`: Tailwind theme. `brand.md` explains it.

Forms such as sign-in work before the browser code loads. Choosing another booking length or day, and the consultation chat, need it.

## Tests

```powershell
cargo test --features ssr           # rules, plus the real server over HTTP
cargo leptos build
cd end2end; npm install; npm test   # the built app in real Chrome
```

The browser tests are the only part that uses Node. They run against temporary databases and never touch `.data`. Name suites to run a few, such as `node run.mjs booking accounts`.

Debug and release builds both write to `target/site`, and a server only works with browser files from its own kind of build. To test a release build while `cargo leptos watch` is running, give it its own folder:

```powershell
$env:LEPTOS_SITE_ROOT = 'target/site-release'; cargo leptos build --release; Remove-Item Env:LEPTOS_SITE_ROOT
$env:BIN = "$PWD/target/release/unibridge.exe"; $env:SITE = "$PWD/target/site-release"
cd end2end; node run.mjs
```

## Bring data from the Next.js version

```powershell
.\import.ps1 -Name pilot.sqlite -Legacy ..\unibridge
$env:UNIBRIDGE_DB = '.data/pilot.sqlite'
$env:UNIBRIDGE_ADMIN_PASSWORD = '<choose one>'
cargo leptos serve
```

Stop the Next.js server first. The script reads a copy of its database, checks every record, skips sessions and never overwrites a file.

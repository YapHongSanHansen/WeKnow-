# UniBridge

A bilingual Durham pilot for international students to book help with settling in. The web application runs in one Rust process and binds to loopback. It needs no Next.js server, JavaScript runtime or external database.

## Run locally

Install stable Rust and a C toolchain for bundled SQLite. On Windows, use the Visual Studio C++ build tools.

```powershell
cargo run --locked
```

Open [UniBridge](http://127.0.0.1:3100). The first run seeds a separate demo database at `.data/demo.sqlite`. Set `PORT` to change the port. Run from this repository's root so relative paths stay consistent.

| Route | What to try |
| --- | --- |
| `/` | English or Chinese overview, service links and safety guidance |
| `/user` | Filter ambassadors by study level, degree, language, service, gender, London date and price |
| `/user/bookings` | Pay for an accepted request, cancel a booking or review a completed session |
| `/user/consult`, `/user/safety`, `/user/report` | Free consultation, safety guide and incident reporting |
| `/provider`, `/provider/setup` | Review requests, manage availability and view earnings |
| `/admin` | Check accounts, approve ambassadors, handle reports, record refunds and payouts |
| `/signin`, `/user/setup` | Register, sign in and complete a student profile |

### Walk through a booking

Use the demo switcher as Lin Mei. Choose Wang Xinyi, a service, an open slot and a public meeting point. Send the request. Open the ambassador area as Wang Xinyi and accept. Return to student bookings to pay, mark the session complete as the ambassador and leave a review as the student. Admin bookings shows the 75% ambassador share and 25% platform share.

The seeded student can also sign in as `mei.lin@durham.example` with `bridge-demo-2026`. This shared credential is for generated demo fixtures only. Sign out to switch roles. Approval of a new ambassador requires both account verification and confirmation of university approval.

## Architecture

- Expo Exact compiles the English and Chinese landing pages from `exact/{en,zh}/app.contract`. The generated HTML is checked in under `src/web` and embedded in the executable.
- Axum handles HTTP. Rust and Maud render the dynamic dashboard, directory, account, safety and booking pages. Forms use standard browser requests. This repository targets web only.
- SQLite stores pence as integers, timestamps as UTC seconds and recurring availability as Europe/London wall time. Requests run inside immediate write transactions to recheck availability and the quoted rate.
- Authentication uses scrypt with legacy password compatibility, expiring server sessions, hashed session tokens and failed-attempt limits.
- The consultation route returns complete replies. It falls back to the local guide if the configured model is unavailable. The database records counts and sources, without conversation text. An external inference service receives the submitted messages if enabled.

## Configuration

Set environment variables or use a local, ignored `.env.local` file. The default email domain is `durham.ac.uk`. Configure `ALLOWED_EMAIL_DOMAINS` with a comma-separated list. Optional model variables are `AI_BASE_URL` (default `http://127.0.0.1:11434/v1`), `AI_MODEL` (default `qwen2.5:3b`), `AI_API_KEY` and `AI_RUNTIME`. The runtime label does not verify remote attestation.

**Local demo only.** Demo accounts can be selected without signing in. Admin access is open on the default demo database unless you set `UNIBRIDGE_ADMIN_PASSWORD`. Imported databases require this password for admin access, with the username `admin`. Reset is disabled on imported databases. Payments, payouts, email checks and ID checks are simulated. No ID photo is uploaded. Safety content needs university review before deployment. Do not expose this server through a public tunnel.

## Import a legacy pilot

Keep the legacy project intact. Place this repository in its `rust` subdirectory, stop the legacy server and ensure the old project's Node dependencies are installed. Only this optional conversion needs Node and the original PGlite package. The PowerShell helper opens a temporary copy of `../.data/pg` and pipes the seven application tables to the Rust importer. The importer validates the records and foreign keys, skips sessions and refuses to overwrite an existing file. Accounts without a password hash stay passwordless.

```powershell
.\import.ps1 -Name pilot.sqlite
$env:UNIBRIDGE_DB = '.data/pilot.sqlite'
cargo run --locked
```

Set the admin password separately before starting if you want admin access. To return to the demo, unset `UNIBRIDGE_DB`. No database is shipped in Git.

## Rebuild the Exact pages

This is optional unless editing Contract. Use a dedicated toolchain checkout. The helper adds the small Rust build driver from `tools/build_web.rs` to that checkout's `web/src/bin` and runs the web renderer without building the full mobile CLI.

```powershell
git clone https://github.com/expo/exact.git ../exact-toolchain
git -C ../exact-toolchain checkout 6684510f00639c0dca3ff64871ca51b7f718bff8
Push-Location ../exact-toolchain
bun install --frozen-lockfile
Pop-Location
.\tools\build-exact.ps1 -ExactRoot ../exact-toolchain
cargo build --locked
```

## Check the app

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The HTTP test runs the binary on an ephemeral loopback port with a temporary database. It checks page rendering, language switching, filters, booking conflicts, ownership, payment, completion, review, payout, consultation fallback, registration and logout.

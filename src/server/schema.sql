-- Amounts in integer pence. Times in UTC seconds. Availability uses London wall time.
CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    email TEXT NOT NULL COLLATE NOCASE UNIQUE,
    role TEXT NOT NULL CHECK(role IN ('student','provider','admin')),
    gender TEXT NOT NULL DEFAULT 'other',
    college TEXT,
    verification TEXT NOT NULL DEFAULT 'unverified',
    email_confirmed INTEGER NOT NULL DEFAULT 0,
    id_card_submitted INTEGER NOT NULL DEFAULT 0,
    verification_note TEXT,
    password_hash TEXT,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX IF NOT EXISTS sessions_user_idx ON sessions(user_id);
CREATE TABLE IF NOT EXISTS login_failures (
    email_hash TEXT NOT NULL,
    attempted_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX IF NOT EXISTS failure_times ON login_failures(attempted_at);
CREATE TABLE IF NOT EXISTS providers (
    user_id TEXT PRIMARY KEY NOT NULL REFERENCES users(id),
    status TEXT NOT NULL DEFAULT 'pending',
    provider_type TEXT NOT NULL DEFAULT 'student',
    study_level TEXT NOT NULL DEFAULT 'undergraduate',
    university_approved INTEGER NOT NULL DEFAULT 0,
    training_completed INTEGER NOT NULL DEFAULT 0,
    course TEXT NOT NULL DEFAULT '',
    headline_en TEXT NOT NULL DEFAULT '',
    headline_zh TEXT NOT NULL DEFAULT '',
    bio_en TEXT NOT NULL DEFAULT '',
    bio_zh TEXT NOT NULL DEFAULT '',
    languages TEXT NOT NULL CHECK(json_type(languages)='array'),
    services TEXT NOT NULL CHECK(json_type(services)='array'),
    hourly_rate_pence INTEGER NOT NULL CHECK(hourly_rate_pence>=0),
    status_note TEXT,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TABLE IF NOT EXISTS availability (
    id INTEGER PRIMARY KEY,
    provider_id TEXT NOT NULL REFERENCES users(id),
    weekday INTEGER NOT NULL CHECK(weekday BETWEEN 0 AND 6),
    start_hour INTEGER NOT NULL,
    end_hour INTEGER NOT NULL CHECK(end_hour>start_hour)
);
CREATE INDEX IF NOT EXISTS availability_provider_idx ON availability(provider_id);
CREATE TABLE IF NOT EXISTS bookings (
    id TEXT PRIMARY KEY NOT NULL,
    student_id TEXT NOT NULL REFERENCES users(id),
    provider_id TEXT NOT NULL REFERENCES users(id),
    service TEXT NOT NULL,
    starts_at INTEGER NOT NULL,
    duration_minutes INTEGER NOT NULL CHECK(duration_minutes>0),
    location_id TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    hourly_rate_pence INTEGER NOT NULL,
    total_pence INTEGER NOT NULL,
    platform_fee_pence INTEGER NOT NULL,
    provider_payout_pence INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'requested',
    payment_status TEXT NOT NULL DEFAULT 'unpaid',
    payout_status TEXT NOT NULL DEFAULT 'none',
    paid_at INTEGER,
    completed_at INTEGER,
    cancelled_by TEXT,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    CHECK(total_pence=platform_fee_pence+provider_payout_pence)
);
CREATE INDEX IF NOT EXISTS bookings_student_idx ON bookings(student_id);
CREATE INDEX IF NOT EXISTS bookings_provider_idx ON bookings(provider_id,starts_at);
CREATE TABLE IF NOT EXISTS reviews (
    id INTEGER PRIMARY KEY,
    booking_id TEXT NOT NULL UNIQUE REFERENCES bookings(id),
    student_id TEXT NOT NULL REFERENCES users(id),
    provider_id TEXT NOT NULL REFERENCES users(id),
    rating INTEGER NOT NULL CHECK(rating BETWEEN 1 AND 5),
    comment TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TABLE IF NOT EXISTS reports (
    id TEXT PRIMARY KEY NOT NULL,
    reporter_id TEXT NOT NULL REFERENCES users(id),
    provider_id TEXT REFERENCES users(id),
    booking_id TEXT REFERENCES bookings(id),
    category TEXT NOT NULL,
    description TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open',
    admin_note TEXT,
    acknowledged_at INTEGER,
    resolved_at INTEGER,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TABLE IF NOT EXISTS consult_events (
    id INTEGER PRIMARY KEY,
    lang TEXT NOT NULL,
    source TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);

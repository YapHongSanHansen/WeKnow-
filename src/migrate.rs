//! Import the local Next.js pilot once. Only trusted local schema identifiers are
//! interpolated. Every exported value is a bound parameter, including password hashes.
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, params_from_iter, types::Value as Sql};
use serde_json::Value;
use std::{fs, io, path::PathBuf};

const TABLES: [&str; 7] = [
    "users",
    "providers",
    "availability",
    "bookings",
    "reviews",
    "reports",
    "consult_events",
];

fn convert(column: &str, v: &Value) -> Result<Sql> {
    Ok(match v {
        Value::Null => Sql::Null,
        Value::Bool(x) => Sql::Integer(i64::from(*x)),
        Value::Number(x) => Sql::Integer(x.as_i64().context("Expected integer")?),
        Value::String(s) if column.ends_with("_at") => {
            Sql::Integer(chrono::DateTime::parse_from_rfc3339(s)?.timestamp())
        }
        Value::String(s) => Sql::Text(s.clone()),
        Value::Array(a)
            if matches!(column, "services" | "languages") && a.iter().all(Value::is_string) =>
        {
            Sql::Text(v.to_string())
        }
        _ => bail!("Invalid value for {column}"),
    })
}

fn populate(db: &mut Connection, snapshot: &Value) -> Result<Vec<usize>> {
    db.pragma_update(None, "foreign_keys", true)?;
    let tx = db.transaction()?;
    tx.execute_batch(include_str!("schema.sql"))?;
    let mut counts = Vec::new();
    for table in TABLES {
        let rows = snapshot[table]
            .as_array()
            .with_context(|| format!("Missing table {table}"))?;
        ensure!(table != "users" || !rows.is_empty(), "No users to import");
        let columns = tx
            .prepare(&format!("PRAGMA table_info({table})"))?
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let placeholders = vec!["?"; columns.len()].join(",");
        let mut insert = tx.prepare(&format!(
            "INSERT INTO {table} ({}) VALUES ({placeholders})",
            columns.join(",")
        ))?;
        for (index, row) in rows.iter().enumerate() {
            let values = columns
                .iter()
                .map(|column| {
                    let v = row
                        .get(column)
                        .with_context(|| format!("Missing {table}.{column}"))?;
                    convert(column, v)
                })
                .collect::<Result<Vec<_>>>()?;
            insert
                .execute(params_from_iter(values))
                .with_context(|| format!("Failed to import {table} row {}", index + 1))?;
        }
        let count: usize =
            tx.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?;
        ensure!(count == rows.len(), "Record count mismatch in {table}");
        counts.push(count);
    }
    ensure!(
        !tx.prepare("PRAGMA foreign_key_check")?.exists([])?,
        "Foreign key mismatch"
    );
    ensure!(
        tx.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))? == "ok",
        "Integrity check failed"
    );
    tx.commit()?;
    Ok(counts)
}

pub fn import(file: PathBuf) -> Result<()> {
    ensure!(!file.try_exists()?, "Destination already exists");
    let snapshot: Value =
        serde_json::from_reader(io::stdin().lock()).context("Cannot read exported snapshot")?;
    let mut db = Connection::open_in_memory()?;
    let counts = populate(&mut db, &snapshot)?;
    // Reserve the output only after validation. create_new also rejects a racing
    // process creating the destination while we were reading the snapshot.
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let destination = file.to_str().context("Expected UTF-8 destination")?;
    fs::File::create_new(&file).context("Cannot create destination. Choose a new path")?;
    if let Err(e) = db.execute("VACUUM INTO ?1", [destination]) {
        let _ = fs::remove_file(&file);
        return Err(e.into());
    }
    for (table, count) in TABLES.into_iter().zip(counts) {
        println!("{table} {count}");
    }
    println!("sessions 0 (sign in again)");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timestamps_and_arrays() -> Result<()> {
        assert_eq!(
            convert(
                "starts_at",
                &serde_json::json!("1970-01-01T01:00:01.500+01:00")
            )?,
            Sql::Integer(1)
        );
        assert_eq!(
            convert("languages", &serde_json::json!(["cmn", "en"]))?,
            Sql::Text(r#"["cmn","en"]"#.into())
        );
        Ok(())
    }
    #[test]
    fn truncated_snapshot_does_not_seed_demo_data() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        assert!(populate(&mut db, &serde_json::json!({})).is_err());
        assert!(
            !db.prepare("SELECT 1 FROM sqlite_master WHERE name='users'")?
                .exists([])?
        );
        Ok(())
    }
}

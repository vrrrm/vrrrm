use crate::StoreError;
use rusqlite::Connection;

/// 並び順が版の番号になる。公開した後は既存の項目を書き換えず、後ろに足す
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_init.sql"),
    include_str!("../migrations/0002_collector.sql"),
    include_str!("../migrations/0003_player_memos.sql"),
    include_str!("../migrations/0004_alerts.sql"),
    include_str!("../migrations/0005_warnings.sql"),
    include_str!("../migrations/0006_voided.sql"),
];

pub(crate) fn run(conn: &mut Connection) -> Result<(), StoreError> {
    apply(conn, MIGRATIONS)
}

fn apply(conn: &mut Connection, migrations: &[&str]) -> Result<(), StoreError> {
    let found: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let supported = migrations.len() as i64;
    if found > supported {
        return Err(StoreError::TooNew { found, supported });
    }
    for (version, sql) in (1i64..).zip(migrations).skip(found as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(conn: &Connection) -> i64 {
        conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap()
    }

    #[test]
    fn only_missing_steps_are_applied() {
        let mut conn = Connection::open_in_memory().unwrap();
        let steps = ["CREATE TABLE a (x)", "ALTER TABLE a ADD COLUMN y"];
        apply(&mut conn, &steps[..1]).unwrap();
        conn.execute("INSERT INTO a VALUES (1)", []).unwrap();
        apply(&mut conn, &steps).unwrap();
        apply(&mut conn, &steps).unwrap();
        assert_eq!(version(&conn), 2);
        let kept: i64 = conn.query_row("SELECT COUNT(*) FROM a WHERE y IS NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 1);
    }

    #[test]
    fn a_failed_step_leaves_the_old_version_intact() {
        let mut conn = Connection::open_in_memory().unwrap();
        let steps = ["CREATE TABLE a (x)", "CREATE TABLE b (x); BROKEN SQL"];
        assert!(apply(&mut conn, &steps).is_err());
        assert_eq!(version(&conn), 1);
        assert!(conn.prepare("SELECT * FROM b").is_err());
    }

    #[test]
    fn a_newer_database_is_refused() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        assert!(matches!(run(&mut conn), Err(StoreError::TooNew { found: 99, .. })));
    }
}

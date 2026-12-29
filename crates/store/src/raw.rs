use crate::{StoreError, clock::stamp};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use jiff::civil::DateTime;
use parse::Resource;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

pub(crate) struct SavedRaw {
    pub id: i64,
    /// この内容を最初に取得した時刻
    pub fetched_at: String,
    pub is_new: bool,
}

/// 直前と同じ内容なら行を増やさず、確認した時刻だけ更新する
pub(crate) fn save(
    conn: &Connection,
    resource: &Resource,
    body: &Value,
    now: DateTime,
) -> Result<SavedRaw, StoreError> {
    let name = resource.to_string();
    let now = stamp(now);
    let hash = fingerprint(resource, body)?;
    let last: Option<(i64, String, Vec<u8>)> = conn
        .query_row(
            "SELECT raw_id, fetched_at, body_sha256 FROM raw_responses
              WHERE resource = ?1 ORDER BY raw_id DESC LIMIT 1",
            [&name],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    if let Some((id, fetched_at, last_hash)) = last
        && last_hash == hash
    {
        conn.execute("UPDATE raw_responses SET last_seen_at = ?2 WHERE raw_id = ?1", (id, &now))?;
        return Ok(SavedRaw { id, fetched_at, is_new: false });
    }
    conn.execute(
        "INSERT INTO raw_responses (resource, fetched_at, last_seen_at, body_sha256, body_z)
         VALUES (?1, ?2, ?2, ?3, ?4)",
        (&name, &now, &hash, pack(body)?),
    )?;
    Ok(SavedRaw { id: conn.last_insert_rowid(), fetched_at: now, is_new: true })
}

pub(crate) fn latest(conn: &Connection, resource: &Resource) -> Result<Option<Value>, StoreError> {
    conn.query_row(
        "SELECT body_z FROM raw_responses WHERE resource = ?1 ORDER BY raw_id DESC LIMIT 1",
        [resource.to_string()],
        |r| r.get::<_, Vec<u8>>(0),
    )
    .optional()?
    .map(|z| unpack(&z))
    .transpose()
}

/// 内容が変わったかを見るための値
fn fingerprint(resource: &Resource, body: &Value) -> Result<Vec<u8>, StoreError> {
    let bytes = match resource {
        Resource::Odds(_) => {
            // オッズの更新時刻は取得した時刻が入り、中身が同じでも毎回変わる
            let mut body = body.clone();
            if let Some(sales) = body.get_mut("salesInfo").and_then(Value::as_object_mut) {
                sales.remove("updateDate");
            }
            serde_json::to_vec(&body)?
        }
        _ => serde_json::to_vec(body)?,
    };
    Ok(Sha256::digest(&bytes).to_vec())
}

fn pack(body: &Value) -> Result<Vec<u8>, StoreError> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::best());
    z.write_all(&serde_json::to_vec(body)?)?;
    Ok(z.finish()?)
}

pub(crate) fn unpack(z: &[u8]) -> Result<Value, StoreError> {
    let mut bytes = Vec::new();
    ZlibDecoder::new(z).read_to_end(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes)?)
}

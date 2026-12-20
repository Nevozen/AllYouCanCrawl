//! One private cache directory for the anonymous, identity-encoded HTTPS client.

use std::fs;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use aycc_engine::web::{Document, Failure, Validator, strong_tag};
use rusqlite::{Connection, OptionalExtension, params};
use url::Url;

const STORE: Failure = Failure::Invalid("could not access the web snapshot store");
const CORRUPT: Failure = Failure::Invalid("invalid cached representation");
const CAPACITY: usize = 64 * 1024 * 1024;

struct Entry {
    key: [u8; 32],
    tag: String,
    captured_ns: i64,
    media: String,
    follow: bool,
    body: Vec<u8>,
}

impl Entry {
    fn digest(&self) -> [u8; 32] {
        let mut hash = blake3::Hasher::new();
        hash.update(&self.key);
        hash.update(&self.captured_ns.to_le_bytes());
        hash.update(&[u8::from(self.follow)]);
        for field in [self.tag.as_bytes(), self.media.as_bytes(), &self.body] {
            hash.update(&(field.len() as u64).to_le_bytes());
            hash.update(field);
        }
        *hash.finalize().as_bytes()
    }
}

pub struct Snapshots {
    db: Connection,
    pending: Vec<Entry>,
    pending_bytes: usize,
    pub updated: usize,
    pub revalidated: usize,
    pub reused_bytes: u64,
}

impl Snapshots {
    pub fn open(directory: &Path) -> Result<Self, Failure> {
        fs::create_dir_all(directory).map_err(|_| STORE)?;
        let db = Connection::open(directory.join("snapshots-v1.sqlite3")).map_err(|_| STORE)?;
        db.busy_timeout(Duration::ZERO).map_err(|_| STORE)?;
        db.execute_batch(
            "PRAGMA trusted_schema=OFF;
             CREATE TABLE IF NOT EXISTS snapshots (
               key BLOB PRIMARY KEY, tag TEXT NOT NULL, captured_ns INTEGER NOT NULL,
               media TEXT NOT NULL, follow INTEGER NOT NULL, body BLOB NOT NULL, digest BLOB NOT NULL
             ) STRICT;",
        ).map_err(|_| STORE)?;
        Ok(Self {
            db,
            pending: Vec::new(),
            pending_bytes: 0,
            updated: 0,
            revalidated: 0,
            reused_bytes: 0,
        })
    }

    fn load(&self, key: [u8; 32]) -> Result<Option<Document>, Failure> {
        let row = self
            .db
            .query_row(
                "SELECT tag, captured_ns, media, follow, body, digest FROM snapshots
             WHERE key=?1 AND length(body)<=4194304 AND length(tag)<=256 AND length(media)<=256",
                [key],
                |r| {
                    Ok((
                        Entry {
                            key,
                            tag: r.get(0)?,
                            captured_ns: r.get(1)?,
                            media: r.get(2)?,
                            follow: r.get(3)?,
                            body: r.get(4)?,
                        },
                        r.get::<_, [u8; 32]>(5)?,
                    ))
                },
            )
            .optional()
            .map_err(|_| STORE)?;
        let Some((entry, digest)) = row else {
            return Ok(None);
        };
        if !strong_tag(&entry.tag) || digest != entry.digest() {
            return Err(CORRUPT);
        }
        let nanos = u64::try_from(entry.captured_ns).map_err(|_| CORRUPT)?;
        let captured_at = UNIX_EPOCH
            .checked_add(Duration::from_nanos(nanos))
            .ok_or(CORRUPT)?;
        Ok(Some(Document {
            media_type: entry.media,
            body: entry.body,
            follow: entry.follow,
            validator: Some(Validator {
                tag: entry.tag,
                captured_at,
                revalidated: false,
            }),
        }))
    }

    pub fn refresh(
        &mut self,
        url: &Url,
        fetch: impl FnOnce(Option<Document>) -> Result<Document, Failure>,
    ) -> Result<Document, Failure> {
        let key = *blake3::hash(url.as_str().as_bytes()).as_bytes();
        let prior = self.load(key)?;
        let previous = prior.as_ref().map(|page| page.follow);
        let response = fetch(prior);
        let hit = response
            .as_ref()
            .ok()
            .and_then(|doc| doc.validator.as_ref())
            .is_some_and(|v| v.revalidated);
        if previous.is_some() && !hit {
            // A replacement, refusal or revoked retention policy invalidates the old entry
            // even if decoding this response or a later page fails.
            self.db
                .execute("DELETE FROM snapshots WHERE key=?1", [key])
                .map_err(|_| STORE)?;
        }
        let doc = response?;
        if hit {
            self.revalidated += 1;
            self.reused_bytes += doc.body.len() as u64;
        } else if previous.is_some() {
            self.updated += 1;
        }
        if let Some(validator) = &doc.validator
            && (!hit || previous != Some(doc.follow))
            && self.pending_bytes + doc.body.len() <= CAPACITY
            && self.pending.len() < 1000
        {
            let captured_ns = validator
                .captured_at
                .duration_since(UNIX_EPOCH)
                .map_err(|_| STORE)?
                .as_nanos()
                .try_into()
                .map_err(|_| STORE)?;
            self.pending_bytes += doc.body.len();
            self.pending.push(Entry {
                key,
                captured_ns,
                tag: validator.tag.clone(),
                media: doc.media_type.clone(),
                body: doc.body.clone(),
                follow: doc.follow,
            });
        }
        Ok(doc)
    }

    /// Publish only after every page has passed extraction and schema validation.
    pub fn commit(mut self) -> Result<usize, Failure> {
        if self.pending.is_empty() {
            return Ok(0);
        }
        let transaction = self.db.transaction().map_err(|_| STORE)?;
        for entry in &self.pending {
            transaction
                .execute(
                    "INSERT OR REPLACE INTO snapshots VALUES (?1,?2,?3,?4,?5,?6,?7)",
                    params![
                        entry.key,
                        entry.tag,
                        entry.captured_ns,
                        entry.media,
                        entry.follow,
                        entry.body,
                        entry.digest()
                    ],
                )
                .map_err(|_| STORE)?;
        }
        transaction
            .execute(
                "DELETE FROM snapshots WHERE rowid IN (
               SELECT id FROM (SELECT rowid AS id, row_number() OVER recent AS n,
                   sum(length(body)) OVER recent AS bytes
                 FROM snapshots WINDOW recent AS (ORDER BY rowid DESC))
               WHERE n > 1000 OR bytes > ?1)",
                [CAPACITY as i64],
            )
            .map_err(|_| STORE)?;
        transaction.commit().map_err(|_| STORE)?;
        Ok(self.pending.len())
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;

    fn page(tag: &str, body: &str) -> Document {
        Document {
            media_type: "text/plain".into(),
            follow: true,
            body: body.as_bytes().to_vec(),
            validator: Some(Validator {
                tag: tag.into(),
                captured_at: SystemTime::now(),
                revalidated: false,
            }),
        }
    }

    #[test]
    fn new_process_revalidates_exact_query_and_never_serves_a_failed_request() {
        let dir = tempfile::tempdir().unwrap();
        let open = || Snapshots::open(dir.path()).unwrap();
        let url = Url::parse("https://shop.example/?page=1").unwrap();
        let mut first = open();
        first
            .refresh(&url, |prior| {
                assert!(prior.is_none());
                Ok(page("\"v1\"", "original"))
            })
            .unwrap();
        assert_eq!(first.commit().unwrap(), 1);
        let mut second = open();
        second
            .refresh(&url.join("?page=2").unwrap(), |prior| {
                assert!(prior.is_none());
                Ok(page("\"v2\"", "new"))
            })
            .unwrap();
        let doc = second
            .refresh(&url, |prior| {
                let mut doc = prior.unwrap();
                let tag = doc.validator.as_mut().unwrap();
                assert_eq!(tag.tag, "\"v1\"");
                tag.revalidated = true;
                Ok(doc)
            })
            .unwrap();
        assert_eq!(doc.body, b"original");
        assert_eq!((second.revalidated, second.reused_bytes), (1, 8));
        drop(second);
        let mut third = open();
        third
            .refresh(&url.join("?page=2").unwrap(), |prior| {
                assert!(prior.is_none());
                Ok(page("\"v2\"", "uncommitted"))
            })
            .unwrap();
        third
            .refresh(&url, |_| Ok(page("\"v3\"", "changed")))
            .unwrap();
        assert_eq!(third.updated, 1);
        third.commit().unwrap();
        assert!(matches!(
            open().refresh(&url, |prior| {
                assert_eq!(prior.unwrap().body, b"changed");
                Err(Failure::Status(403))
            }),
            Err(Failure::Status(403))
        ));
        open()
            .refresh(&url, |prior| {
                assert!(prior.is_none());
                Ok(page("\"v4\"", "fresh"))
            })
            .unwrap();
    }

    #[test]
    fn corrupted_snapshots_cannot_supply_a_validator() {
        let dir = tempfile::tempdir().unwrap();
        let url = Url::parse("https://shop.example/").unwrap();
        let mut store = Snapshots::open(dir.path()).unwrap();
        store.refresh(&url, |_| Ok(page("\"v1\"", "a"))).unwrap();
        store.commit().unwrap();
        let mut store = Snapshots::open(dir.path()).unwrap();
        store
            .db
            .execute("UPDATE snapshots SET body=?1", [b"b"])
            .unwrap();
        assert!(matches!(
            store.refresh(&url, |_| panic!("invalid snapshot used")),
            Err(CORRUPT)
        ));
    }
}

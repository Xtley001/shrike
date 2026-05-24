// ─────────────────────────────────────────────────────────────────────────────
// SHRIKE — Per-Pair Revert Rate Tracker
//
// §7.1 — Auto-disable a pair if revert rate > 25% over 100 attempts.
//
// §5.1 — Persistent state via SQLite. On startup the tracker loads saved
//        stats so a pair that was auto-disabled survives a bot restart.
//        The presign cache remains ephemeral (bundles are only valid ~10s).
// ─────────────────────────────────────────────────────────────────────────────

use dashmap::DashMap;
use rusqlite::{params, Connection};
use std::sync::{Arc, Mutex};
use tracing::{info, warn};

#[derive(Debug, Default, Clone)]
struct PairStats {
    attempts: u64,
    reverts:  u64,
}

pub struct RevertTracker {
    stats:    Arc<DashMap<String, PairStats>>,
    disabled: Arc<DashMap<String, bool>>,
    /// SQLite connection for persistence (§5.1). Mutex-guarded because
    /// rusqlite::Connection is not Send+Sync by default.
    db:       Arc<Mutex<Option<Connection>>>,
}

impl RevertTracker {
    /// Create a new tracker. If `db_path` is Some, load existing state from
    /// SQLite and persist every update. Pass `None` to disable persistence
    /// (e.g. in tests).
    pub fn new(db_path: Option<&str>) -> Self {
        let db = db_path.and_then(|path| {
            match Self::open_db(path) {
                Ok(conn) => Some(conn),
                Err(e)   => {
                    warn!("RevertTracker: cannot open SQLite at {path}: {e}. Persistence disabled.");
                    None
                }
            }
        });

        let tracker = Self {
            stats:    Arc::new(DashMap::new()),
            disabled: Arc::new(DashMap::new()),
            db:       Arc::new(Mutex::new(db)),
        };

        // §5.1 — Hydrate in-memory state from disk
        tracker.load_from_db();
        tracker
    }

    fn open_db(path: &str) -> eyre::Result<Connection> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS pair_stats (
                pair     TEXT    PRIMARY KEY,
                attempts INTEGER NOT NULL DEFAULT 0,
                reverts  INTEGER NOT NULL DEFAULT 0,
                disabled INTEGER NOT NULL DEFAULT 0
            );"
        )?;
        info!(path, "RevertTracker SQLite database opened");
        Ok(conn)
    }

    fn load_from_db(&self) {
        let guard = self.db.lock().unwrap();
        let conn = match guard.as_ref() {
            Some(c) => c,
            None    => return,
        };

        let mut stmt = match conn.prepare(
            "SELECT pair, attempts, reverts, disabled FROM pair_stats"
        ) {
            Ok(s)  => s,
            Err(e) => { warn!("RevertTracker: load query failed: {e}"); return; }
        };

        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, u64>(1)?,
                row.get::<_, u64>(2)?,
                row.get::<_, bool>(3)?,
            ))
        });

        match rows {
            Ok(iter) => {
                for row in iter.flatten() {
                    let (pair, attempts, reverts, disabled) = row;
                    self.stats.insert(pair.clone(), PairStats { attempts, reverts });
                    if disabled {
                        warn!(pair = %pair, "Restoring auto-disabled pair from persistent state");
                        self.disabled.insert(pair, true);
                    }
                }
            }
            Err(e) => warn!("RevertTracker: failed to read rows: {e}"),
        }
    }

    fn persist(&self, pair: &str, stats: &PairStats, disabled: bool) {
        let guard = self.db.lock().unwrap();
        let conn = match guard.as_ref() {
            Some(c) => c,
            None    => return,
        };
        if let Err(e) = conn.execute(
            "INSERT INTO pair_stats (pair, attempts, reverts, disabled)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(pair) DO UPDATE SET
               attempts = excluded.attempts,
               reverts  = excluded.reverts,
               disabled = excluded.disabled",
            params![pair, stats.attempts, stats.reverts, disabled as i32],
        ) {
            warn!(pair, "RevertTracker: persist failed: {e}");
        }
    }

    pub fn record_attempt(&self, pair: &str) {
        let mut entry = self.stats.entry(pair.to_string()).or_default();
        entry.attempts += 1;
        let stats    = entry.clone();
        let disabled = self.disabled.contains_key(pair);
        drop(entry);
        self.persist(pair, &stats, disabled);
    }

    pub fn record_revert(&self, pair: &str) {
        let mut entry = self.stats.entry(pair.to_string()).or_default();
        entry.reverts += 1;

        let should_disable = entry.attempts >= 100
            && (entry.reverts as f64 / entry.attempts as f64) > 0.25;
        let stats = entry.clone();
        drop(entry);

        if should_disable && !self.disabled.contains_key(pair) {
            warn!(
                pair     = %pair,
                rate_pct = stats.reverts as f64 / stats.attempts as f64 * 100.0,
                attempts = stats.attempts,
                reverts  = stats.reverts,
                "HIGH REVERT RATE — auto-disabling pair (persisted)"
            );
            self.disabled.insert(pair.to_string(), true);
        }

        let disabled = self.disabled.contains_key(pair);
        self.persist(pair, &stats, disabled);
    }

    pub fn is_disabled(&self, pair: &str) -> bool {
        self.disabled.contains_key(pair)
    }

    pub fn revert_rate(&self, pair: &str) -> f64 {
        self.stats.get(pair).map_or(0.0, |s| {
            if s.attempts == 0 { 0.0 }
            else { s.reverts as f64 / s.attempts as f64 }
        })
    }

    pub fn summary(&self) -> Vec<(String, u64, u64, bool)> {
        self.stats.iter().map(|e| {
            let disabled = self.disabled.contains_key(e.key());
            (e.key().clone(), e.attempts, e.reverts, disabled)
        }).collect()
    }

    pub fn global_recent_revert_rate(&self, window: u64) -> f64 {
        let mut total_attempts = 0u64;
        let mut total_reverts  = 0u64;
        for entry in self.stats.iter() {
            let s    = entry.value();
            let used = s.attempts.min(window);
            total_attempts += used;
            total_reverts  += if s.attempts > 0 {
                (s.reverts * used) / s.attempts
            } else { 0 };
        }
        if total_attempts == 0 { 0.0 }
        else { total_reverts as f64 / total_attempts as f64 }
    }
}

impl Default for RevertTracker {
    fn default() -> Self { Self::new(None) }
}

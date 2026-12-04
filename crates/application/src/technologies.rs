//! The end-of-life source and its cache (RFC 0008 §6.3, phase 2): one read
//! per product met and per `eol_refresh`, a failure keeps the last answer
//! and retries spaced out, and an answer older than `eol_max_age` is no
//! answer (`runtime-eol` « inconnu », §6.P.12). In memory: after a restart
//! the source is read again before the first `runtime-eol` is written.

use std::collections::BTreeMap;
use std::future::Future;

use catalog_domain::technologies::EolRelease;
use jiff::{SignedDuration, Timestamp};

/// The source of end-of-life data (endoflife.date). The error is a short
/// cause, never a body (threat T8).
pub trait EolSource {
    fn product(
        &self,
        product: &str,
    ) -> impl Future<Output = Result<Vec<EolRelease>, String>> + Send;
}

/// RFC 0020 §6.3: the port opened by `kind`, a plugin's source as an
/// object.
pub trait DynEolSource: Send + Sync {
    fn product<'a>(
        &'a self,
        product: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<Vec<EolRelease>, String>> + Send + 'a>>;
}

/// A source of the core (`C`) or of a plugin.
pub enum OpenEolSource<C> {
    Core(C),
    Plugin(Box<dyn DynEolSource>),
}

impl<C: EolSource + Sync> EolSource for OpenEolSource<C> {
    async fn product(&self, product: &str) -> Result<Vec<EolRelease>, String> {
        match self {
            Self::Core(c) => c.product(product).await,
            Self::Plugin(p) => p.product(product).await,
        }
    }
}

/// No source: the feature is off.
pub struct NoEol;

impl EolSource for NoEol {
    async fn product(&self, _: &str) -> Result<Vec<EolRelease>, String> {
        Err("no end-of-life source".into())
    }
}

/// `[features.technologies]` once checked.
#[derive(Clone, Copy, Debug)]
pub struct EolSettings {
    pub refresh: SignedDuration,
    pub max_age: SignedDuration,
    pub grace_days: i32,
}

/// First wait after a failed read, doubled up to `refresh`.
const FIRST_RETRY: SignedDuration = SignedDuration::from_mins(5);

struct Entry {
    /// The last answer and when it was read.
    last: Option<(Vec<EolRelease>, Timestamp)>,
    next_try: Timestamp,
    retry: SignedDuration,
}

/// The technologies feature: the source and what it answered.
pub struct Technologies<E> {
    pub source: E,
    pub settings: EolSettings,
    cache: BTreeMap<String, Entry>,
    /// The last read's answer and the last success (RFC 0008 §10.1).
    up: Option<bool>,
    last_sync: Option<Timestamp>,
}

impl<E: EolSource> Technologies<E> {
    pub fn new(source: E, settings: EolSettings) -> Self {
        Self {
            source,
            settings,
            cache: BTreeMap::new(),
            up: None,
            last_sync: None,
        }
    }

    /// Reads `product` if it is due. Returns the error of a failed read.
    pub async fn refresh(&mut self, product: &str, now: Timestamp) -> Option<String> {
        let due = self.cache.get(product).is_none_or(|e| e.next_try <= now);
        if !due {
            return None;
        }
        let answer = self.source.product(product).await;
        self.up = Some(answer.is_ok());
        if answer.is_ok() {
            self.last_sync = Some(now);
        }
        let refresh = self.settings.refresh;
        let entry = self.cache.entry(product.to_owned()).or_insert(Entry {
            last: None,
            next_try: now,
            retry: FIRST_RETRY,
        });
        match answer {
            Ok(releases) => {
                entry.last = Some((releases, now));
                entry.next_try = now.checked_add(refresh).unwrap_or(now);
                entry.retry = FIRST_RETRY;
                None
            }
            Err(e) => {
                entry.next_try = now.checked_add(entry.retry).unwrap_or(now);
                entry.retry = entry
                    .retry
                    .checked_mul(2)
                    .map_or(refresh, |r| r.min(refresh));
                Some(format!("end-of-life source, {product}: {e}"))
            }
        }
    }

    /// `catalog_eol_up` and `catalog_eol_last_sync_seconds` (RFC 0008
    /// §10.1): whether the last read answered, and when one last did.
    /// `None` before any read.
    pub fn health(&self) -> Option<(bool, Option<Timestamp>)> {
        self.up.map(|up| (up, self.last_sync))
    }

    /// The releases of `product`, if read within `eol_max_age`.
    pub fn releases(&self, product: &str, now: Timestamp) -> Option<&[EolRelease]> {
        self.cache
            .get(product)
            .and_then(|e| e.last.as_ref())
            .filter(|(_, at)| now.duration_since(*at) <= self.settings.max_age)
            .map(|(r, _)| r.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// Answers from a list, then fails; counts its calls.
    struct Scripted {
        ok: Mutex<Vec<bool>>,
        calls: Mutex<Vec<()>>,
    }

    impl EolSource for &Scripted {
        async fn product(&self, _: &str) -> Result<Vec<EolRelease>, String> {
            self.calls.lock().unwrap().push(());
            let ok = self.ok.lock().unwrap().pop().unwrap_or(false);
            if ok {
                Ok(vec![EolRelease {
                    name: "1.84".into(),
                    is_eol: true,
                    eol_from: None,
                    is_maintained: false,
                    latest: None,
                }])
            } else {
                Err("HTTP 503".into())
            }
        }
    }

    fn at(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn settings() -> EolSettings {
        EolSettings {
            refresh: SignedDuration::from_hours(24),
            max_age: SignedDuration::from_hours(24 * 7),
            grace_days: 90,
        }
    }

    /// §6.P.12, RFC 0008 §6.3: once a day; a failure keeps the last answer
    /// until `eol_max_age`, retries spaced out, then « no answer ».
    #[test]
    fn a_cut_source_keeps_its_last_answer_until_max_age() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(async {
            let s = Scripted {
                ok: Mutex::new(vec![true]),
                calls: Mutex::new(Vec::new()),
            };
            let mut t = Technologies::new(&s, settings());
            let t0 = at("2026-11-01T00:00:00Z");
            assert_eq!(t.health(), None, "nothing read yet");
            assert_eq!(t.refresh("rust", t0).await, None);
            assert_eq!(t.health(), Some((true, Some(t0))));
            assert!(t.releases("rust", t0).is_some());
            // Not due again within the day: no call.
            t.refresh("rust", at("2026-11-01T23:00:00Z")).await;
            assert_eq!(s.calls.lock().unwrap().len(), 1);
            // The source is cut: the read fails, the answer stays.
            let t1 = at("2026-11-02T00:00:00Z");
            assert!(t.refresh("rust", t1).await.is_some());
            assert_eq!(t.health(), Some((false, Some(t0))), "down, last sync kept");
            assert!(t.releases("rust", t1).is_some());
            // Retried after 5 min, then 10: not before.
            t.refresh("rust", at("2026-11-02T00:04:00Z")).await;
            assert_eq!(s.calls.lock().unwrap().len(), 2);
            t.refresh("rust", at("2026-11-02T00:05:00Z")).await;
            t.refresh("rust", at("2026-11-02T00:14:00Z")).await;
            assert_eq!(s.calls.lock().unwrap().len(), 3);
            assert!(t.releases("rust", at("2026-11-08T00:00:00Z")).is_some());
            assert!(t.releases("rust", at("2026-11-08T00:00:01Z")).is_none());
            assert!(t.releases("nodejs", t0).is_none());
        });
    }
}

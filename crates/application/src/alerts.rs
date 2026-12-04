//! The firing alerts of the supervision (RFC 0019 §6.1): a port, on the
//! model of `EolSource`; each source's shape stays in its adapter. Every
//! source is read in parallel within the projects pass: 10 s each, 15 s
//! for all; one past its time is silent for this pass.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

pub use catalog_api::AlertSeverity;
use catalog_domain::alerts::FiringAlert;

/// Per source.
pub const SOURCE_TIMEOUT: Duration = Duration::from_secs(10);
/// For all of them.
pub const TOTAL_TIMEOUT: Duration = Duration::from_secs(15);

/// One source of alerts. The error is a short cause, never a body, a token
/// nor a URL (threats T8, T10).
pub trait AlertSource: Send + Sync + 'static {
    fn firing(&self) -> impl Future<Output = Result<Vec<FiringAlert>, String>> + Send;
}

/// RFC 0020 §6.3: the port opened by `kind`. A plugin's source, as an
/// object (a list of kinds cannot name each type).
pub trait DynAlertSource: Send + Sync + 'static {
    fn firing(
        &self,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<Vec<FiringAlert>, String>> + Send + '_>>;
}

/// A source of the core (`C`) or of a plugin.
pub enum OpenAlertSource<C> {
    Core(C),
    Plugin(Box<dyn DynAlertSource>),
}

impl<C: AlertSource> AlertSource for OpenAlertSource<C> {
    async fn firing(&self) -> Result<Vec<FiringAlert>, String> {
        match self {
            Self::Core(c) => c.firing().await,
            Self::Plugin(p) => p.firing().await,
        }
    }
}

/// What one source gave this pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRead {
    pub id: String,
    pub outcome: Result<Vec<FiringAlert>, String>,
}

/// Reads every source in parallel, in their order; one not done in time
/// reads `timeout` (threat T7: the pass waits 15 s at most).
pub async fn read_all<S: AlertSource>(sources: &[(String, Arc<S>)]) -> Vec<SourceRead> {
    read_within(sources, SOURCE_TIMEOUT, TOTAL_TIMEOUT).await
}

async fn read_within<S: AlertSource>(
    sources: &[(String, Arc<S>)],
    each: Duration,
    total: Duration,
) -> Vec<SourceRead> {
    let mut set = tokio::task::JoinSet::new();
    for (i, (_, source)) in sources.iter().enumerate() {
        let source = Arc::clone(source);
        set.spawn(async move {
            let outcome = match tokio::time::timeout(each, source.firing()).await {
                Ok(r) => r,
                Err(_) => Err("timeout".to_owned()),
            };
            (i, outcome)
        });
    }
    let mut outcomes: Vec<Option<Result<Vec<FiringAlert>, String>>> = vec![None; sources.len()];
    let collect = async {
        while let Some(joined) = set.join_next().await {
            if let Ok((i, outcome)) = joined
                && let Some(slot) = outcomes.get_mut(i)
            {
                *slot = Some(outcome);
            }
        }
    };
    // Past the total, what is not in is `timeout`; the rest is dropped.
    if tokio::time::timeout(total, collect).await.is_err() {
        tracing::debug!("alert sources: total read time reached");
    }
    set.abort_all();
    sources
        .iter()
        .zip(outcomes)
        .map(|((id, _), outcome)| SourceRead {
            id: id.clone(),
            outcome: outcome.unwrap_or_else(|| Err("timeout".to_owned())),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Slow(Duration, &'static str);

    impl AlertSource for Slow {
        async fn firing(&self) -> Result<Vec<FiringAlert>, String> {
            tokio::time::sleep(self.0).await;
            Ok(vec![FiringAlert {
                name: self.1.into(),
                ..FiringAlert::default()
            }])
        }
    }

    /// T7: a slow source is silent for this pass; the others are read, and
    /// the whole read never outlasts its budget.
    #[tokio::test(start_paused = true)]
    async fn slow_source_does_not_hold_the_pass() {
        let sources = vec![
            (
                "am".to_owned(),
                Arc::new(Slow(Duration::from_millis(10), "a")),
            ),
            (
                "slow".to_owned(),
                Arc::new(Slow(Duration::from_secs(3600), "b")),
            ),
        ];
        let started = tokio::time::Instant::now();
        let reads = read_all(&sources).await;
        assert!(started.elapsed() <= TOTAL_TIMEOUT);
        assert_eq!(reads[0].id, "am");
        assert_eq!(reads[0].outcome.as_ref().map(Vec::len), Ok(1));
        assert_eq!(reads[1].outcome, Err("timeout".to_owned()));
        // Each within 10 s, all within 15 s even when each is under 10 s.
        let reads = read_within(&sources, Duration::from_secs(3600), Duration::from_secs(1)).await;
        assert_eq!(reads[1].outcome, Err("timeout".to_owned()));
    }
}

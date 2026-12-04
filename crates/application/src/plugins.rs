//! RFC 0020 §6.2, §6.5: what a started plugin gives the projects pass.
//! Phase 1: checks of one component, from what the pass already read; a
//! plugin never reads the cluster nor the forges again for them, and never
//! writes: its checks go through the `StatusWriter` like the core's.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use catalog_api::{Check, ComponentStatus};

/// What the pass knows of one component when the plugins are asked.
pub struct ComponentFacts<'a> {
    pub namespace: &'a str,
    pub name: &'a str,
    /// The status as written so far this pass: descriptor, facets.
    pub status: &'a ComponentStatus,
    /// `Some(p)`: the first location answered this pass, `p` being the
    /// forge's `protected` of its default branch; `None`: no answer.
    pub protected: Option<Option<bool>>,
}

/// A started plugin (RFC 0020 §6.2).
pub trait Running: Send + Sync {
    /// A source of a `kind` its manifest declares on the `alerts` port
    /// (§6.3): `url` and the token checked by the operator. `None`: not
    /// one of its kinds.
    fn alert_source(
        &self,
        kind: &str,
        url: &str,
        token: Option<String>,
    ) -> Option<Box<dyn crate::alerts::DynAlertSource>> {
        drop((kind, url, token));
        None
    }

    /// The same on the `eol` port.
    fn eol_source(
        &self,
        kind: &str,
        url: &str,
    ) -> Option<Box<dyn crate::technologies::DynEolSource>> {
        let _ = (kind, url);
        None
    }

    /// The plugin's checks of one component. `None`: no answer, its checks
    /// keep their last value (§6.5).
    fn component_checks(&self, facts: &ComponentFacts<'_>) -> Option<Vec<Check>> {
        let _ = facts;
        Some(Vec::new())
    }
}

/// An enabled plugin, as the pass sees it: its id, the check names its
/// manifest declares, and what it runs.
pub struct PluginChecks {
    pub id: String,
    pub declared: Vec<String>,
    pub running: Box<dyn Running>,
}

/// RFC 0020 §6.9 for one plugin and one pass.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginReport {
    /// No panic this pass.
    pub up: bool,
    /// Refusals by reason (`undeclared-check`, `panic`).
    pub refused: BTreeMap<&'static str, u64>,
}

impl PluginChecks {
    /// The checks to write for one component (T1, T6): those the manifest
    /// declares, the others refused and counted; on no answer or a panic,
    /// the plugin's checks of `old`.
    pub fn checks(
        &self,
        facts: &ComponentFacts<'_>,
        old: &[Check],
        report: &mut PluginReport,
    ) -> Vec<Check> {
        let mine = |c: &&Check| self.declared.contains(&c.name);
        let answer = match catch_unwind(AssertUnwindSafe(|| self.running.component_checks(facts))) {
            Ok(answer) => answer,
            Err(_) => {
                report.up = false;
                bump(report, "panic");
                tracing::error!(plugin = %self.id, "plugin panicked, its last checks stay");
                None
            }
        };
        let Some(checks) = answer else {
            return old.iter().filter(mine).cloned().collect();
        };
        let (kept, refused): (Vec<Check>, Vec<Check>) = checks.into_iter().partition(|c| mine(&c));
        for c in &refused {
            bump(report, "undeclared-check");
            tracing::error!(plugin = %self.id, check = %c.name, "check not in the manifest, refused");
        }
        kept
    }
}

fn bump(report: &mut PluginReport, reason: &'static str) {
    let n = report.refused.entry(reason).or_default();
    *n = n.saturating_add(1);
}

#[cfg(test)]
mod tests {
    use catalog_api::CheckValue;

    use super::*;

    fn check(name: &str) -> Check {
        Check {
            name: name.into(),
            value: CheckValue::Ok,
            reason: "R".into(),
            message: "m".into(),
        }
    }

    struct Says(Option<Vec<&'static str>>);
    impl Running for Says {
        fn component_checks(&self, _: &ComponentFacts<'_>) -> Option<Vec<Check>> {
            self.0
                .as_ref()
                .map(|v| v.iter().map(|n| check(n)).collect())
        }
    }
    struct Panics;
    impl Running for Panics {
        fn component_checks(&self, _: &ComponentFacts<'_>) -> Option<Vec<Check>> {
            panic!("boom")
        }
    }

    fn plugin(running: Box<dyn Running>) -> PluginChecks {
        PluginChecks {
            id: "p".into(),
            declared: vec!["p".into()],
            running,
        }
    }

    #[test]
    fn undeclared_refused_silence_and_panic_keep_the_last() {
        let status = ComponentStatus::default();
        let facts = ComponentFacts {
            namespace: "ns",
            name: "c",
            status: &status,
            protected: None,
        };
        let old = [check("p"), check("argocd")];
        let mut r = PluginReport {
            up: true,
            ..PluginReport::default()
        };

        let got = plugin(Box::new(Says(Some(vec!["p", "argocd"])))).checks(&facts, &old, &mut r);
        assert_eq!(got, vec![check("p")]);
        assert_eq!(r.refused.get("undeclared-check"), Some(&1));

        let got = plugin(Box::new(Says(None))).checks(&facts, &old, &mut r);
        assert_eq!(got, vec![check("p")]);
        assert!(r.up);

        let got = plugin(Box::new(Panics)).checks(&facts, &old, &mut r);
        assert_eq!(got, vec![check("p")]);
        assert!(!r.up);
        assert_eq!(r.refused.get("panic"), Some(&1));
    }
}

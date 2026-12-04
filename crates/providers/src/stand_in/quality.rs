//! The Quality Check stand-in, and the unavailable real one.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use super::{Script, Unavailable, unavailable};
use crate::quality::{QualityChecker, QualityRequest, Verdict};
use crate::{Billed, BoxFuture, Provider, ProviderError};

/// What a passing stand-in verdict says.
pub const PASSED_SUMMARY: &str = "Cocok dengan deskripsi · tanpa cacat";

/// Stands in for Claude vision: every visual passes, unless a test scripts
/// the next checks to find defects ([`StandInQuality::find_defects_next`]).
/// Keeps every request it was sent.
#[derive(Debug, Clone, Default)]
pub struct StandInQuality {
    script: Script,
    defects: Arc<Mutex<VecDeque<Vec<String>>>>,
    requests: Arc<Mutex<Vec<QualityRequest>>>,
}

impl StandInQuality {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    /// The next `times` checks find `defects`; later checks pass again.
    pub fn find_defects_next(&self, times: u32, defects: &[&str]) {
        let mut queue = self.defects();
        for _ in 0..times {
            queue.push_back(defects.iter().map(|d| (*d).to_owned()).collect());
        }
    }

    /// The next `times` checks pass, before any defects queued after this.
    pub fn pass_next(&self, times: u32) {
        let mut queue = self.defects();
        for _ in 0..times {
            queue.push_back(Vec::new());
        }
    }

    /// Every request so far, oldest first, failed ones included.
    pub fn requests(&self) -> Vec<QualityRequest> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn defects(&self) -> std::sync::MutexGuard<'_, VecDeque<Vec<String>>> {
        self.defects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl QualityChecker for StandInQuality {
    fn check<'a>(
        &'a self,
        request: &'a QualityRequest,
    ) -> BoxFuture<'a, Result<Billed<Verdict>, ProviderError>> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.clone());
        let result = self.script.bill(Provider::Anthropic, || {
            let defects = self.defects().pop_front().unwrap_or_default();
            if defects.is_empty() {
                Verdict {
                    passed: true,
                    summary: PASSED_SUMMARY.to_owned(),
                    defects,
                }
            } else {
                Verdict {
                    passed: false,
                    summary: defects.join(" · "),
                    defects,
                }
            }
        });
        Box::pin(std::future::ready(result))
    }
}

impl QualityChecker for Unavailable {
    fn check<'a>(
        &'a self,
        _request: &'a QualityRequest,
    ) -> BoxFuture<'a, Result<Billed<Verdict>, ProviderError>> {
        unavailable("Quality Check")
    }
}

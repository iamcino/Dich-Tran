//! A2/A3 presentation lifecycle for Host-issued analysis jobs.
//! No Host operations, scoring, synthetic runtime data, or playable mode.
use crate::m3_presentation::{analysis_summary, AnalysisSummary, GoalSummary};
use dt_protocol::analysis::{
    AnalysisCancel, AnalysisJob, AnalysisReport, AnalysisSource, ReportState,
};
use dt_protocol::puzzle::{GoalEvidence, GoalStatus};
use dt_protocol::{Id, V1};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AnalysisStanding {
    #[default]
    Idle,
    Running,
    Complete,
    Provisional,
    Cancelled,
}

impl AnalysisStanding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Chưa phân tích",
            Self::Running => "Đang phân tích",
            Self::Complete => "Đã phân tích",
            Self::Provisional => "Phân tích tạm tính",
            Self::Cancelled => "Đã dừng phân tích",
        }
    }
}

/// No percentage: coverage belongs to the actual report, not worker progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisPanel<'a> {
    pub standing: AnalysisStanding,
    pub last_report: Option<&'a AnalysisSummary>,
    /// Last independently proven goal for this exact context. A missing or
    /// provisional later grade does not erase established proof.
    pub verified_goal: Option<&'a GoalSummary>,
}

#[derive(Debug, Default)]
pub struct AnalysisSession {
    active: Option<AnalysisJob>,
    context: Option<AnalysisJob>,
    standing: AnalysisStanding,
    last_report: Option<AnalysisSummary>,
    verified_goal: Option<GoalSummary>,
    seen: HashSet<Id>,
}

fn same_context(a: &AnalysisJob, b: &AnalysisJob) -> bool {
    // Compare the full job except its unique ID, including limits and source.
    a.v == b.v
        && a.source == b.source
        && a.source_sha256 == b.source_sha256
        && a.model == b.model
        && a.eval_version == b.eval_version
        && a.scoring_version == b.scoring_version
        && a.limits == b.limits
}

impl AnalysisSession {
    /// Bind only an actual validated Host-returned job. An earlier active job
    /// must first be cancelled; the caller sends that cancel to Host.
    pub fn start(&mut self, job: AnalysisJob, current: &AnalysisSource) -> bool {
        if self.active.is_some()
            || &job.source != current
            || job.validate().is_err()
            || self.seen.contains(&job.analysis_id)
        {
            return false;
        }
        if !self
            .context
            .as_ref()
            .is_some_and(|old| same_context(old, &job))
        {
            self.last_report = None;
            self.verified_goal = None;
        }
        self.seen.insert(job.analysis_id.clone());
        self.context = Some(job.clone());
        self.active = Some(job);
        self.standing = AnalysisStanding::Running;
        true
    }

    /// Locally invalidate before the transport sends the cancellation. Never
    /// wait for worker acknowledgement; it could race with a late report.
    pub fn cancel(&mut self) -> Option<AnalysisCancel> {
        let job = self.active.take()?;
        self.standing = AnalysisStanding::Cancelled;
        Some(AnalysisCancel {
            v: V1,
            analysis_id: job.analysis_id,
        })
    }

    /// Leave the source or change model/eval/scoring context. The caller sends
    /// the returned cancel if any. Preserve no display data across a reset,
    /// and do not permit reuse of an already observed job ID.
    pub fn reset(&mut self) -> Option<AnalysisCancel> {
        let cancel = self.cancel();
        self.context = None;
        self.last_report = None;
        self.verified_goal = None;
        self.standing = AnalysisStanding::Idle;
        cancel
    }

    /// Return true exactly once for a valid current delivery (including a
    /// worker cancellation). Duplicate/late/stale/malformed reports do not
    /// alter the visible state or trigger a new accessibility announcement.
    pub fn accept(&mut self, report: &AnalysisReport, current: &AnalysisSource) -> bool {
        if self.active.as_ref() != Some(&report.job) || &report.job.source != current {
            return false;
        }
        if report.status == ReportState::Cancelled {
            if report.validate().is_err() {
                return false;
            }
            self.cancel();
            return true;
        }
        let Some(summary) = analysis_summary(report, current, self.active.as_ref()) else {
            return false;
        };
        if report.attempt_assessment.as_ref().is_some_and(|grade| {
            grade.status == GoalStatus::SolvedVerified && grade.evidence == GoalEvidence::Proven
        }) {
            self.verified_goal = summary.goal.clone();
        }
        self.active = None;
        self.standing = match report.status {
            ReportState::Complete => AnalysisStanding::Complete,
            ReportState::Provisional => AnalysisStanding::Provisional,
            ReportState::Cancelled => unreachable!(),
        };
        self.last_report = Some(summary);
        true
    }

    /// Call reset before leaving a context. The additional source equality
    /// guard makes even an accidentally stale renderer selection non-visible.
    pub fn panel(&self, current: &AnalysisSource) -> AnalysisPanel<'_> {
        if !self
            .context
            .as_ref()
            .is_some_and(|job| &job.source == current)
        {
            return AnalysisPanel {
                standing: AnalysisStanding::Idle,
                last_report: None,
                verified_goal: None,
            };
        }
        AnalysisPanel {
            standing: self.standing,
            last_report: self.last_report.as_ref(),
            verified_goal: self.verified_goal.as_ref(),
        }
    }
}

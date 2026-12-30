//! Read-only integration acceptance assessment. No mutation or activation API.

#![forbid(unsafe_code)]

use std::fmt;

use rwin_core::modules::ModuleId;
use rwin_core::target::{CandidateTarget, TargetAssessment, TargetBlock};

/// Evidence must correspond to this exact edition/build. In the initial
/// foundation no such evidence has been gathered on either target.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AcceptanceEvidence {
    pub module: Option<ModuleId>,
    pub target: Option<CandidateTarget>,
    pub direct_entrypoints_verified: bool,
    pub original_not_launched: bool,
    pub parity_verified: bool,
    pub independent_recovery_verified: bool,
    pub installation_plan_approved: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Blocker {
    Target(TargetBlock),
    MissingExactTargetEvidence,
    MissingModuleEvidence,
    DirectEntrypointsUnverified,
    OriginalProcessUnverified,
    FunctionalParityUnverified,
    RecoveryUnverified,
    InstallationPlanNotApproved,
}

impl fmt::Display for Blocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Target(reason) => write!(f, "target: {reason}"),
            Self::MissingExactTargetEvidence => f.write_str("no matching edition/build evidence"),
            Self::MissingModuleEvidence => f.write_str("no matching module evidence"),
            Self::DirectEntrypointsUnverified => f.write_str("direct entrypoints not verified"),
            Self::OriginalProcessUnverified => f.write_str("original process exclusion not verified"),
            Self::FunctionalParityUnverified => f.write_str("functional parity not verified"),
            Self::RecoveryUnverified => f.write_str("independent recovery not verified"),
            Self::InstallationPlanNotApproved => f.write_str("installation plan not approved"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GateAssessment {
    Blocked(Vec<Blocker>),
    /// Evidence is complete enough for human review, never for automatic activation.
    ReadyForReview,
}

pub fn assess_gate(
    module: ModuleId,
    target: TargetAssessment,
    evidence: &AcceptanceEvidence,
) -> GateAssessment {
    let mut blockers = Vec::new();
    if evidence.module != Some(module) {
        blockers.push(Blocker::MissingModuleEvidence);
    }
    match target {
        TargetAssessment::Blocked(reason) => blockers.push(Blocker::Target(reason)),
        TargetAssessment::CandidateUnverified(candidate) => {
            if evidence.target != Some(candidate) {
                blockers.push(Blocker::MissingExactTargetEvidence);
            }
        }
    }
    if !evidence.direct_entrypoints_verified {
        blockers.push(Blocker::DirectEntrypointsUnverified);
    }
    if !evidence.original_not_launched {
        blockers.push(Blocker::OriginalProcessUnverified);
    }
    if !evidence.parity_verified {
        blockers.push(Blocker::FunctionalParityUnverified);
    }
    if !evidence.independent_recovery_verified {
        blockers.push(Blocker::RecoveryUnverified);
    }
    if !evidence.installation_plan_approved {
        blockers.push(Blocker::InstallationPlanNotApproved);
    }
    if blockers.is_empty() {
        GateAssessment::ReadyForReview
    } else {
        GateAssessment::Blocked(blockers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rwin_core::target::WindowsEdition;

    fn candidate() -> CandidateTarget {
        CandidateTarget {
            edition: WindowsEdition::Home,
            build: 26200,
            update_build_revision: 123,
        }
    }

    fn complete_evidence() -> AcceptanceEvidence {
        AcceptanceEvidence {
            module: Some(ModuleId::Shell),
            target: Some(candidate()),
            direct_entrypoints_verified: true,
            original_not_launched: true,
            parity_verified: true,
            independent_recovery_verified: true,
            installation_plan_approved: true,
        }
    }

    #[test]
    fn no_evidence_blocks_candidate() {
        let assessment = assess_gate(
            ModuleId::Shell,
            TargetAssessment::CandidateUnverified(candidate()),
            &AcceptanceEvidence::default(),
        );
        let GateAssessment::Blocked(blockers) = assessment else {
            panic!("must remain blocked");
        };
        assert_eq!(blockers.len(), 7);
    }

    #[test]
    fn different_build_or_edition_invalidates_evidence() {
        for new_target in [
            CandidateTarget {
                update_build_revision: 124,
                ..candidate()
            },
            CandidateTarget {
                edition: WindowsEdition::Pro,
                ..candidate()
            },
        ] {
            let result = assess_gate(
                ModuleId::Shell,
                TargetAssessment::CandidateUnverified(new_target),
                &complete_evidence(),
            );
            assert_eq!(
                result,
                GateAssessment::Blocked(vec![Blocker::MissingExactTargetEvidence])
            );
        }
    }

    #[test]
    fn unsupported_host_is_blocked_even_with_complete_evidence() {
        assert_eq!(
            assess_gate(
                ModuleId::Shell,
                TargetAssessment::Blocked(TargetBlock::NonWindows),
                &complete_evidence()
            ),
            GateAssessment::Blocked(vec![Blocker::Target(TargetBlock::NonWindows)])
        );
    }

    #[test]
    fn evidence_for_another_module_does_not_authorize_review() {
        let result = assess_gate(
            ModuleId::Explorer,
            TargetAssessment::CandidateUnverified(candidate()),
            &complete_evidence(),
        );
        assert_eq!(
            result,
            GateAssessment::Blocked(vec![Blocker::MissingModuleEvidence])
        );
    }

    #[test]
    fn all_evidence_allows_review_only() {
        assert_eq!(
            assess_gate(
                ModuleId::Shell,
                TargetAssessment::CandidateUnverified(candidate()),
                &complete_evidence()
            ),
            GateAssessment::ReadyForReview
        );
    }

    #[test]
    fn missing_recovery_alone_blocks_review() {
        let evidence = AcceptanceEvidence {
            independent_recovery_verified: false,
            ..complete_evidence()
        };
        assert_eq!(
            assess_gate(
                ModuleId::Shell,
                TargetAssessment::CandidateUnverified(candidate()),
                &evidence,
            ),
            GateAssessment::Blocked(vec![Blocker::RecoveryUnverified])
        );
    }
}

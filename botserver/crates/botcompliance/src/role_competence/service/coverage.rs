use super::super::*;

impl RoleCompetenceService {
    pub fn check_handover(&self, request: &HandoverRequest) -> Result<HandoverCheck> {
        self.handover_check(
            &request.role_id,
            request.responsibility,
            &request.outgoing_subject_ref,
            &request.incoming_subject_ref,
            request.effective_at,
        )
    }

    pub fn record_handover(&mut self, request: HandoverRequest) -> Result<HandoverRecord> {
        if request.evidence_ref.trim().is_empty() {
            return Err(anyhow!("handover evidence_ref is required"));
        }
        let check = self.handover_check(
            &request.role_id,
            request.responsibility,
            &request.outgoing_subject_ref,
            &request.incoming_subject_ref,
            request.effective_at,
        )?;

        if !check.ready {
            self.raise_action(
                ActionReason::MissingCoverage,
                request.responsibility,
                Some(&request.incoming_subject_ref),
                request.effective_at,
            );
            return Err(anyhow!(
                "handover blocked for {}: missing evidence {:?}",
                request.responsibility.label(),
                check.missing_evidence
            ));
        }

        let record = HandoverRecord {
            id: Uuid::new_v4(),
            role_id: request.role_id,
            responsibility: request.responsibility,
            outgoing_subject_ref: request.outgoing_subject_ref,
            incoming_subject_ref: request.incoming_subject_ref,
            effective_at: request.effective_at,
            trigger: request.trigger,
            evidence_ref: request.evidence_ref,
            verified: true,
        };
        self.handovers.push(record.clone());
        Ok(record)
    }

    /// Raise one reviewable action per expired assessment. Repeated calls are
    /// idempotent while the previous action is still open.
    pub fn review_expiries(&mut self, now: DateTime<Utc>) -> usize {
        let expired: Vec<(SecurityResponsibility, String)> = self
            .assessments
            .iter()
            .filter(|assessment| assessment.state_at(now) == CompetenceState::Expired)
            .map(|assessment| (assessment.responsibility, assessment.subject_ref.clone()))
            .collect();

        let mut raised = 0;
        for (responsibility, subject_ref) in expired {
            if self.raise_action(
                ActionReason::ExpiredCompetence,
                responsibility,
                Some(&subject_ref),
                now,
            ) {
                raised += 1;
            }
        }
        raised
    }

    pub fn review_action(
        &mut self,
        action_id: Uuid,
        reviewer_role: &str,
        status: ActionStatus,
    ) -> Result<ReviewedAction> {
        if reviewer_role.trim().is_empty() {
            return Err(anyhow!("reviewer_role is required"));
        }
        if status == ActionStatus::Open {
            return Err(anyhow!("a reviewed action must be reviewed or closed"));
        }

        let action = self
            .actions
            .iter_mut()
            .find(|action| action.id == action_id)
            .ok_or_else(|| anyhow!("reviewed action not found: {action_id}"))?;

        if action.status != ActionStatus::Open {
            return Err(anyhow!("action has already been reviewed"));
        }

        action.status = status;
        action.reviewed_at = Some(Utc::now());
        action.reviewed_by_role = Some(reviewer_role.to_string());
        Ok(action.clone())
    }

    pub fn coverage_report(&self, now: DateTime<Utc>) -> CoverageReport {
        let mut responsibilities = Vec::with_capacity(SecurityResponsibility::ALL.len());
        let mut total_expired = 0;
        let mut total_open_actions = 0;

        for responsibility in SecurityResponsibility::ALL {
            let (primary_qualified, alternate_qualified, qualified_subjects) =
                match self.coverage.get(&responsibility) {
                    Some(assignment) => {
                        let primary = self.subject_qualified(
                            &assignment.role_id,
                            responsibility,
                            &assignment.primary_subject_ref,
                            now,
                        );
                        let alternate = self.subject_qualified(
                            &assignment.role_id,
                            responsibility,
                            &assignment.alternate_subject_ref,
                            now,
                        );
                        let mut subjects = HashSet::new();
                        if primary {
                            subjects.insert(assignment.primary_subject_ref.as_str());
                        }
                        if alternate {
                            subjects.insert(assignment.alternate_subject_ref.as_str());
                        }
                        (primary, alternate, subjects.len())
                    }
                    None => (false, false, 0),
                };

            let expired_evidence = self
                .assessments
                .iter()
                .filter(|assessment| {
                    assessment.responsibility == responsibility
                        && assessment.state_at(now) == CompetenceState::Expired
                })
                .count();
            let open_actions = self
                .actions
                .iter()
                .filter(|action| {
                    action.responsibility == responsibility && action.status == ActionStatus::Open
                })
                .count();

            total_expired += expired_evidence;
            total_open_actions += open_actions;
            responsibilities.push(ResponsibilityCoverage {
                responsibility,
                primary_qualified,
                alternate_qualified,
                qualified_subjects,
                expired_evidence,
                open_actions,
            });
        }

        let complete = responsibilities
            .iter()
            .all(|coverage| coverage.primary_qualified && coverage.alternate_qualified);

        CoverageReport {
            generated_at: now,
            review: self.review.clone(),
            complete,
            responsibilities,
            expired_evidence: total_expired,
            open_actions: total_open_actions,
        }
    }

    fn handover_check(
        &self,
        role_id: &str,
        responsibility: SecurityResponsibility,
        outgoing_subject_ref: &str,
        incoming_subject_ref: &str,
        effective_at: DateTime<Utc>,
    ) -> Result<HandoverCheck> {
        if outgoing_subject_ref.trim().is_empty() || incoming_subject_ref.trim().is_empty() {
            return Err(anyhow!("outgoing and incoming subject_ref are required"));
        }
        if outgoing_subject_ref == incoming_subject_ref {
            return Err(anyhow!("handover needs two different subject references"));
        }

        let requirement = self
            .roles
            .get(role_id)
            .ok_or_else(|| anyhow!("unknown role: {role_id}"))?
            .requirement(responsibility)
            .ok_or_else(|| anyhow!("role {role_id} does not own {}", responsibility.label()))?;

        let missing_evidence: Vec<EvidenceKind> = requirement
            .required_evidence
            .iter()
            .filter(|required| {
                !self.assessments.iter().any(|assessment| {
                    assessment.subject_ref.as_str() == incoming_subject_ref
                        && assessment.role_id == role_id
                        && assessment.responsibility == responsibility
                        && assessment.evidence_kind == **required
                        && assessment.is_current(effective_at)
                })
            })
            .copied()
            .collect();

        let ready = missing_evidence.is_empty();
        Ok(HandoverCheck {
            responsibility,
            role_id: role_id.to_string(),
            incoming_subject_ref: incoming_subject_ref.to_string(),
            ready,
            missing_evidence,
            required_action: if ready {
                None
            } else {
                Some(ActionReason::MissingCoverage)
            },
        })
    }

    fn subject_qualified(
        &self,
        role_id: &str,
        responsibility: SecurityResponsibility,
        subject_ref: &str,
        now: DateTime<Utc>,
    ) -> bool {
        let requirement = match self
            .roles
            .get(role_id)
            .and_then(|role| role.requirement(responsibility))
        {
            Some(requirement) => requirement,
            None => return false,
        };

        requirement.required_evidence.iter().all(|required| {
            self.assessments.iter().any(|assessment| {
                assessment.subject_ref.as_str() == subject_ref
                    && assessment.role_id == role_id
                    && assessment.responsibility == responsibility
                    && assessment.evidence_kind == *required
                    && assessment.is_current(now)
            })
        })
    }

    pub(crate) fn raise_action(
        &mut self,
        reason: ActionReason,
        responsibility: SecurityResponsibility,
        subject_ref: Option<&str>,
        raised_at: DateTime<Utc>,
    ) -> bool {
        let already_open = self.actions.iter().any(|action| {
            action.status == ActionStatus::Open
                && action.reason == reason
                && action.responsibility == responsibility
                && action.subject_ref.as_deref() == subject_ref
        });

        if already_open {
            return false;
        }

        self.actions.push(ReviewedAction {
            id: Uuid::new_v4(),
            reason,
            responsibility,
            subject_ref: subject_ref.map(str::to_string),
            raised_at,
            due_at: raised_at + Duration::days(self.review.review_period_days),
            status: ActionStatus::Open,
            reviewed_at: None,
            reviewed_by_role: None,
            restricted_evidence_ref: self.review.restricted_evidence_ref.clone(),
        });
        true
    }
}

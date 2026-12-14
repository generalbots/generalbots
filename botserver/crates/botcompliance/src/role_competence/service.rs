use super::*;

#[derive(Debug, Clone)]
pub struct RoleCompetenceService {
    roles: HashMap<String, RoleProfile>,
    assessments: Vec<CompetenceAssessment>,
    exercises: Vec<PracticalExercise>,
    coverage: HashMap<SecurityResponsibility, CoverageAssignment>,
    handovers: Vec<HandoverRecord>,
    actions: Vec<ReviewedAction>,
    review: ReviewMetadata,
}

impl RoleCompetenceService {
    pub fn new(review: ReviewMetadata) -> Self {
        Self {
            roles: HashMap::new(),
            assessments: Vec::new(),
            exercises: Vec::new(),
            coverage: HashMap::new(),
            handovers: Vec::new(),
            actions: Vec::new(),
            review,
        }
    }

    pub fn review_metadata(&self) -> &ReviewMetadata {
        &self.review
    }

    /// Identifiers only: callers review one action without receiving the
    /// subject-level ledger.
    pub fn open_action_ids(&self) -> Vec<Uuid> {
        self.actions
            .iter()
            .filter(|action| action.status == ActionStatus::Open)
            .map(|action| action.id)
            .collect()
    }

    pub fn register_role(&mut self, role: RoleProfile) -> Result<()> {
        if role.role_id.trim().is_empty() {
            return Err(anyhow!("role_id is required"));
        }
        if role.responsibilities.is_empty() {
            return Err(anyhow!("role must own at least one responsibility"));
        }

        let mut seen = HashSet::new();
        for responsibility in &role.responsibilities {
            if !seen.insert(*responsibility) {
                return Err(anyhow!(
                    "duplicate responsibility: {}",
                    responsibility.label()
                ));
            }
            if role.requirement(*responsibility).is_none() {
                return Err(anyhow!(
                    "missing capability requirement for {}",
                    responsibility.label()
                ));
            }
        }

        for capability in &role.capabilities {
            if !role.responsibilities.contains(&capability.responsibility) {
                return Err(anyhow!(
                    "capability for out-of-scope responsibility: {}",
                    capability.responsibility.label()
                ));
            }
            if capability.required_evidence.is_empty() {
                return Err(anyhow!(
                    "capability for {} has no approved evidence",
                    capability.responsibility.label()
                ));
            }
            if capability.validity_days <= 0 || capability.review_period_days <= 0 {
                return Err(anyhow!(
                    "capability validity and review period must be positive"
                ));
            }
            let mut evidence = HashSet::new();
            for kind in &capability.required_evidence {
                if !evidence.insert(*kind) {
                    return Err(anyhow!(
                        "duplicate evidence kind for {}",
                        capability.responsibility.label()
                    ));
                }
            }
        }

        self.roles.insert(role.role_id.clone(), role);
        Ok(())
    }

    pub fn assign_coverage(&mut self, assignment: CoverageAssignment) -> Result<()> {
        if assignment.primary_subject_ref.trim().is_empty()
            || assignment.alternate_subject_ref.trim().is_empty()
        {
            return Err(anyhow!("primary and alternate subject_ref are required"));
        }
        if assignment.primary_subject_ref == assignment.alternate_subject_ref {
            return Err(anyhow!(
                "primary and alternate must hold different subject references"
            ));
        }
        let role = self
            .roles
            .get(&assignment.role_id)
            .ok_or_else(|| anyhow!("unknown role: {}", assignment.role_id))?;
        if role.requirement(assignment.responsibility).is_none() {
            return Err(anyhow!(
                "role {} does not own {}",
                assignment.role_id,
                assignment.responsibility.label()
            ));
        }
        self.coverage.insert(assignment.responsibility, assignment);
        Ok(())
    }

    pub fn record_assessment(
        &mut self,
        request: AssessmentRequest,
    ) -> Result<CompetenceAssessment> {
        let AssessmentRequest {
            subject_ref,
            role_id,
            responsibility,
            evidence_kind,
            assessed_at,
            evidence_ref,
            assessor_role,
            appointment,
        } = request;

        if subject_ref.trim().is_empty() {
            return Err(anyhow!("subject_ref is required"));
        }
        if evidence_ref.trim().is_empty() {
            return Err(anyhow!("restricted evidence_ref is required"));
        }
        if assessor_role.trim().is_empty() {
            return Err(anyhow!("assessor_role is required"));
        }

        let requirement = self
            .roles
            .get(&role_id)
            .ok_or_else(|| anyhow!("unknown role: {role_id}"))?
            .requirement(responsibility)
            .ok_or_else(|| anyhow!("role {role_id} does not own {}", responsibility.label()))?;

        if !requirement.required_evidence.contains(&evidence_kind) {
            return Err(anyhow!(
                "{:?} is not approved evidence for {}",
                evidence_kind,
                responsibility.label()
            ));
        }

        let assessment = CompetenceAssessment {
            id: Uuid::new_v4(),
            subject_ref,
            role_id,
            responsibility,
            evidence_kind,
            assessed_at,
            expires_at: assessed_at + Duration::days(requirement.validity_days),
            evidence_ref,
            assessor_role,
            appointment,
        };

        self.assessments.push(assessment.clone());
        Ok(assessment)
    }

    pub fn record_exercise(&mut self, request: ExerciseRequest) -> Result<PracticalExercise> {
        let ExerciseRequest {
            subject_ref,
            responsibility,
            procedure_ref,
            performed_at,
            outcome,
            gaps,
            coaching,
            reassessment_due,
            private_record_ref,
        } = request;

        if subject_ref.trim().is_empty() || procedure_ref.trim().is_empty() {
            return Err(anyhow!("subject_ref and procedure_ref are required"));
        }
        if private_record_ref.trim().is_empty() {
            return Err(anyhow!("a restricted private record reference is required"));
        }
        if outcome == ExerciseOutcome::Pass && !gaps.is_empty() {
            return Err(anyhow!("a passing exercise cannot record gaps"));
        }
        if outcome == ExerciseOutcome::ReassessmentRequired && reassessment_due.is_none() {
            return Err(anyhow!("reassessment requires a due date"));
        }

        let exercise = PracticalExercise {
            id: Uuid::new_v4(),
            subject_ref: subject_ref.clone(),
            responsibility,
            procedure_ref,
            performed_at,
            outcome,
            gaps,
            coaching,
            reassessment_due,
            private_record_ref,
        };

        if exercise.outcome != ExerciseOutcome::Pass || !exercise.gaps.is_empty() {
            self.raise_action(
                ActionReason::ExerciseReassessment,
                responsibility,
                Some(&subject_ref),
                performed_at,
            );
        }

        self.exercises.push(exercise.clone());
        Ok(exercise)
    }
}

impl Default for RoleCompetenceService {
    fn default() -> Self {
        Self::new(ReviewMetadata {
            owner_role: "security-lead".to_string(),
            review_period_days: 90,
            restricted_evidence_ref: "restricted://compliance/role-competence".to_string(),
            status: TrackerStatus::Draft,
        })
    }
}

mod coverage;

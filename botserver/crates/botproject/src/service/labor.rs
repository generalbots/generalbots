use super::*;

impl ProjectService {
    pub(crate) async fn update_assignment_labor(
        &self,
        task_id: Uuid,
        assignment_id: Uuid,
        labor: AssignmentLabor,
    ) -> Option<ResourceAssignment> {
        let updated = {
            let mut assignments = self.assignments.write().await;
            let assignment = assignments.get_mut(&assignment_id)?;
            if assignment.task_id != task_id {
                return None;
            }
            assignment.labor = Some(labor);
            assignment.clone()
        };
        self.persist_all().await;
        Some(updated)
    }

    pub(crate) async fn update_labor_rates(
        &self,
        resource_id: Uuid,
        standard_rate: Option<f64>,
        overtime_rate: Option<f64>,
        currency: String,
    ) -> Option<Resource> {
        let updated = {
            let mut resources = self.resources.write().await;
            let resource = resources.get_mut(&resource_id)?;
            resource.standard_rate = standard_rate;
            resource.overtime_rate = overtime_rate;
            resource.rate_currency = Some(currency);
            resource.clone()
        };
        self.persist_all().await;
        Some(updated)
    }
}

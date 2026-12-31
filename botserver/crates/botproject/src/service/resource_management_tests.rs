use super::durability_test_support::{project, resource, task};
use super::*;

#[tokio::test]
async fn assigning_same_resource_updates_instead_of_duplicating() -> Result<(), String> {
    let service = ProjectService::new();
    let project = service.create_project(project(0x5001, 0x51, "resource-management")).await;
    let task = service.create_task(task(project.id, 0x5002, "1")).await;
    let resource = service.create_resource(resource(project.id, 0x5003, "Alice")).await;

    let first = service
        .assign_resource_durable(task.id, resource.id, 50.0, 20.0, None)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "first assignment missing".to_string())?;
    let second = service
        .assign_resource_durable(task.id, resource.id, 100.0, 40.0, None)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "second assignment missing".to_string())?;
    assert_eq!(first.id, second.id);
    assert!((second.units - 100.0).abs() < f32::EPSILON);
    assert!((second.work_hours - 40.0).abs() < f32::EPSILON);
    let assignments = service.get_assignments_for_task(task.id).await;
    assert_eq!(assignments.len(), 1);
    let stored_task = service
        .get_task(task.id)
        .await
        .ok_or_else(|| "task missing".to_string())?;
    assert_eq!(stored_task.assigned_to, vec![resource.id]);
    Ok(())
}

#[tokio::test]
async fn removing_last_assignment_clears_task_assignee() -> Result<(), String> {
    let service = ProjectService::new();
    let project = service.create_project(project(0x5101, 0x52, "remove-assignment")).await;
    let task = service.create_task(task(project.id, 0x5102, "1")).await;
    let resource = service.create_resource(resource(project.id, 0x5103, "Bruno")).await;
    let assignment = service
        .assign_resource_durable(task.id, resource.id, 100.0, 8.0, None)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "assignment missing".to_string())?;

    let removed = service
        .remove_assignment_durable(task.id, assignment.id, None)
        .await
        .map_err(|error| error.to_string())?;
    assert!(removed.is_some());
    assert!(service.get_assignments_for_task(task.id).await.is_empty());
    let stored_task = service
        .get_task(task.id)
        .await
        .ok_or_else(|| "task missing".to_string())?;
    assert!(stored_task.assigned_to.is_empty());

    let again = service
        .remove_assignment_durable(task.id, assignment.id, None)
        .await
        .map_err(|error| error.to_string())?;
    assert!(again.is_none());
    Ok(())
}

#[tokio::test]
async fn deleting_resource_cleans_assignments_and_task_assignees() -> Result<(), String> {
    let service = ProjectService::new();
    let project = service.create_project(project(0x5201, 0x53, "delete-resource")).await;
    let task = service.create_task(task(project.id, 0x5202, "1")).await;
    let resource = service.create_resource(resource(project.id, 0x5203, "Carla")).await;
    let _ = service
        .assign_resource_durable(task.id, resource.id, 75.0, 12.0, None)
        .await
        .map_err(|error| error.to_string())?;

    let deleted = service
        .delete_resource_durable(resource.id, None)
        .await
        .map_err(|error| error.to_string())?;
    assert!(deleted);
    assert!(service
        .get_assignments_for_project(project.id)
        .await
        .is_empty());
    let stored_task = service
        .get_task(task.id)
        .await
        .ok_or_else(|| "task missing".to_string())?;
    assert!(stored_task.assigned_to.is_empty());
    Ok(())
}

#[tokio::test]
async fn updating_resource_persists_requested_fields() -> Result<(), String> {
    let service = ProjectService::new();
    let project = service.create_project(project(0x5301, 0x54, "update-resource")).await;
    let mut resource = service
        .create_resource(resource(project.id, 0x5302, "Dora"))
        .await;
    resource.name = "Dora Updated".to_string();
    resource.max_units = 60.0;
    resource.standard_rate = Some(88.5);
    let updated = service
        .update_resource_durable(resource.clone(), None)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "updated resource missing".to_string())?;
    assert_eq!(updated.name, "Dora Updated");
    assert!((updated.max_units - 60.0).abs() < f32::EPSILON);
    assert_eq!(updated.standard_rate, Some(88.5));
    Ok(())
}

#[test]
fn update_resource_request_deserializes_partial_payload() {
    let raw = r#"{"name":"Alice","max_units":50.0,"email":null,"base_revision":2}"#;
    let parsed = serde_json::from_str::<UpdateResourceRequest>(raw).ok();
    assert!(parsed.is_some(), "partial resource update JSON must parse");
    if let Some(parsed) = parsed {
        assert_eq!(parsed.name.as_deref(), Some("Alice"));
        assert_eq!(parsed.max_units, Some(50.0));
        assert_eq!(parsed.email, Some(None));
        assert_eq!(parsed.base_revision, Some(2));
    }
}

#[test]
fn nullable_project_patches_distinguish_clear_omit_and_replace() {
    use crate::types::{UpdateProjectRequest, UpdateTaskRequest, UpdateTaskTrackingRequest};
    let project: UpdateProjectRequest = serde_json::from_str(r#"{"end_date":null}"#).expect("project patch");
    assert_eq!(project.end_date, Some(None));
    assert_eq!(project.description, None);
    let task: UpdateTaskRequest = serde_json::from_str(r#"{"notes":null,"cost":0}"#).expect("task patch");
    assert_eq!(task.notes, Some(None));
    assert_eq!(task.cost, Some(Some(0.0)));
    assert_eq!(task.estimated_hours, None);
    let tracking: UpdateTaskTrackingRequest = serde_json::from_str(
        r#"{"actual_finish":null,"remaining_work_hours":3.5}"#
    ).expect("tracking patch");
    assert_eq!(tracking.actual_finish, Some(None));
    assert_eq!(tracking.remaining_work_hours, Some(Some(3.5)));
    assert_eq!(tracking.actual_start, None);
    let resource: UpdateResourceRequest = serde_json::from_str(
        r#"{"standard_rate":null,"overtime_rate":0,"cost_per_use":null}"#
    ).expect("resource patch");
    assert_eq!(resource.standard_rate, Some(None));
    assert_eq!(resource.overtime_rate, Some(Some(0.0)));
    assert_eq!(resource.cost_per_use, Some(None));
    assert_eq!(resource.email, None);
}

use super::*;
use crate::ProjectService;
use uuid::Uuid;

fn ids(prefix: u128) -> (Uuid, Uuid, Uuid) {
    (
        Uuid::from_u128(prefix + 1),
        Uuid::from_u128(prefix + 2),
        Uuid::from_u128(prefix + 3),
    )
}

#[test]
fn fixture_builder_is_deterministic_and_rejects_nil_scope() {
    let (org, branch, owner) = ids(0x1000);
    let first = build_demo_fixture(org, branch, owner);
    let second = build_demo_fixture(org, branch, owner);
    match (first, second) {
        (Ok(left), Ok(right)) => {
            assert_eq!(left.project.id, right.project.id);
            assert_eq!(left.tasks.len(), 4);
            assert_eq!(left.resources.len(), 2);
            assert_eq!(left.assignments.len(), 3);
            assert!(left.tasks.iter().any(|task| task.is_milestone));
            assert!(left.tasks.iter().any(|task| !task.dependencies.is_empty()));
            assert_eq!(left.project.name, DEMO_FIXTURE_NAME);
            assert_eq!(left.project.baselines.len(), 1);
            assert_eq!(left.project.baselines[0].revisions[0].tasks.len(), 4);
            assert_eq!(left.project.baselines[0].revisions[0].assignments.len(), 3);
        }
        (left, right) => {
            assert!(left.is_ok(), "first fixture build failed");
            assert!(right.is_ok(), "second fixture build failed");
        }
    }
    assert!(build_demo_fixture(Uuid::nil(), branch, owner).is_err());
    assert!(build_demo_fixture(org, Uuid::nil(), owner).is_err());
    assert!(build_demo_fixture(org, branch, Uuid::nil()).is_err());
}

#[tokio::test]
async fn seed_demo_fixture_is_idempotent_and_tenant_branch_scoped() -> Result<(), String> {
    let service = ProjectService::new();
    let (org, branch, owner) = ids(0x2000);
    let first = service
        .seed_demo_fixture(org, branch, owner)
        .await
        .map_err(|error| error.to_string())?;
    assert!(first.created);
    assert_eq!(first.project.revision, 1);
    assert_eq!(first.tasks.len(), 4);
    assert_eq!(first.resources.len(), 2);
    assert_eq!(first.assignments.len(), 3);
    assert_eq!(first.project.baselines.len(), 1);

    let second = service
        .seed_demo_fixture(org, branch, owner)
        .await
        .map_err(|error| error.to_string())?;
    assert!(!second.created);
    assert_eq!(second.project.id, first.project.id);
    assert_eq!(second.project.revision, first.project.revision);
    assert_eq!(
        service.get_projects_for_organization(org).await.len(),
        1
    );

    let (other_branch_org, other_branch, other_owner) = ids(0x3000);
    let other = service
        .seed_demo_fixture(other_branch_org, other_branch, other_owner)
        .await
        .map_err(|error| error.to_string())?;
    assert!(other.created);
    assert_ne!(other.project.id, first.project.id);
    assert_eq!(other.project.organization_id, other_branch_org);
    assert_eq!(
        service
            .get_projects_for_organization(other_branch_org)
            .await
            .len(),
        1
    );
    assert_eq!(
        service.get_projects_for_organization(org).await.len(),
        1
    );
    Ok(())
}

#[tokio::test]
async fn seeded_fixture_supports_dependencies_and_assignments() -> Result<(), String> {
    let service = ProjectService::new();
    let (org, branch, owner) = ids(0x4000);
    let seed = service
        .seed_demo_fixture(org, branch, owner)
        .await
        .map_err(|error| error.to_string())?;
    let gantt = service
        .get_gantt_chart_data(seed.project.id)
        .await
        .ok_or_else(|| "fixture project missing gantt".to_string())?;
    assert_eq!(gantt.tasks.len(), 3);
    assert_eq!(gantt.milestones.len(), 1);
    let launch = gantt.milestones[0].id;
    assert_eq!(seed.project.settings.contractual_milestone_id, Some(launch));
    assert!(gantt.tasks.iter().all(|task| task.id != launch));
    assert!(gantt
        .tasks
        .iter()
        .any(|task| task.assigned_resources.iter().any(|name| name == "Alice")));
    let analysis = service
        .get_assignments_for_project(seed.project.id)
        .await;
    assert_eq!(analysis.len(), 3);
    Ok(())
}

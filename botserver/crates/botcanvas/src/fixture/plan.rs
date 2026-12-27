use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use super::{canvas_fixture_id, FixtureScope};
use crate::models::{ElementProperties, ElementType};

#[derive(Debug, Clone, Serialize)]
pub struct FixtureBoard {
    pub id: Uuid,
    pub name: &'static str,
    pub description: &'static str,
    pub width: i32,
    pub height: i32,
    pub background_color: &'static str,
    pub is_public: bool,
    pub is_template: bool,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixtureElement {
    pub id: Uuid,
    pub element_type: ElementType,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rotation: f64,
    pub z_index: i32,
    pub locked: bool,
    pub properties: ElementProperties,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixtureVersion {
    pub id: Uuid,
    pub version_number: i32,
    pub name: &'static str,
    pub elements_snapshot: serde_json::Value,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixtureComment {
    pub id: Uuid,
    pub element_id: Uuid,
    pub author_id: Uuid,
    pub content: &'static str,
    pub x_position: f64,
    pub y_position: f64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixtureCollaborator {
    pub id: Uuid,
    pub user_id: Uuid,
    pub permission: &'static str,
    pub added_by: Uuid,
    pub added_at: DateTime<Utc>,
}

/// The full deterministic plan for one tenant/branch. Built without touching
/// the database so the shape, scoping and idempotency keys are unit-testable
/// offline.
#[derive(Debug, Clone)]
pub struct FixturePlan {
    pub scope: FixtureScope,
    pub board: FixtureBoard,
    pub elements: Vec<FixtureElement>,
    pub version: FixtureVersion,
    pub comment: FixtureComment,
    pub collaborator: FixtureCollaborator,
}

fn element(
    scope: &FixtureScope,
    key: &str,
    element_type: ElementType,
    geometry: (f64, f64, f64, f64),
    z_index: i32,
    properties: ElementProperties,
) -> FixtureElement {
    FixtureElement {
        id: canvas_fixture_id(scope, key),
        element_type,
        x: geometry.0,
        y: geometry.1,
        width: geometry.2,
        height: geometry.3,
        rotation: 0.0,
        z_index,
        locked: false,
        properties,
    }
}

impl FixturePlan {
    pub fn build(scope: FixtureScope, now: DateTime<Utc>) -> Self {
        let board_id = canvas_fixture_id(&scope, "board");
        let board = FixtureBoard {
            id: board_id,
            name: "Sample Flowchart Board",
            description: "Deterministic Canvas sample board",
            width: 1200,
            height: 800,
            background_color: "#ffffff",
            is_public: false,
            is_template: false,
            created_by: scope.actor_id,
            created_at: now,
            updated_at: now,
        };

        let elements = vec![
            element(
                &scope,
                "element-start",
                ElementType::Ellipse,
                (80.0, 60.0, 180.0, 70.0),
                1,
                ElementProperties {
                    fill_color: Some("#dcfce7".to_string()),
                    stroke_color: Some("#15803d".to_string()),
                    stroke_width: Some(2.0),
                    opacity: Some(1.0),
                    text: Some("Start".to_string()),
                    font_size: Some(18.0),
                    ..ElementProperties::default()
                },
            ),
            element(
                &scope,
                "element-process",
                ElementType::Rectangle,
                (80.0, 220.0, 220.0, 90.0),
                2,
                ElementProperties {
                    fill_color: Some("#dbeafe".to_string()),
                    stroke_color: Some("#1d4ed8".to_string()),
                    stroke_width: Some(2.0),
                    opacity: Some(1.0),
                    text: Some("Process".to_string()),
                    corner_radius: Some(8.0),
                    ..ElementProperties::default()
                },
            ),
            element(
                &scope,
                "element-title",
                ElementType::Text,
                (420.0, 60.0, 260.0, 34.0),
                3,
                ElementProperties {
                    stroke_color: Some("#111827".to_string()),
                    fill_color: Some("#111827".to_string()),
                    opacity: Some(1.0),
                    text: Some("Canvas MVP Flowchart".to_string()),
                    font_size: Some(24.0),
                    font_family: Some("Inter".to_string()),
                    ..ElementProperties::default()
                },
            ),
            element(
                &scope,
                "element-arrow",
                ElementType::Arrow,
                (170.0, 130.0, 0.0, 90.0),
                4,
                ElementProperties {
                    stroke_color: Some("#334155".to_string()),
                    stroke_width: Some(2.0),
                    opacity: Some(1.0),
                    ..ElementProperties::default()
                },
            ),
            element(
                &scope,
                "element-connector",
                ElementType::Connector,
                (300.0, 265.0, 180.0, 0.0),
                5,
                ElementProperties {
                    stroke_color: Some("#334155".to_string()),
                    stroke_width: Some(2.0),
                    opacity: Some(1.0),
                    end_arrow: Some("triangle".to_string()),
                    ..ElementProperties::default()
                },
            ),
        ];

        let snapshot = serde_json::to_value(&elements).unwrap_or_else(|_| serde_json::json!([]));
        let version = FixtureVersion {
            id: canvas_fixture_id(&scope, "version-1"),
            version_number: 1,
            name: "Initial draft",
            elements_snapshot: snapshot,
            created_by: scope.actor_id,
            created_at: now,
        };

        let comment = FixtureComment {
            id: canvas_fixture_id(&scope, "comment-1"),
            element_id: canvas_fixture_id(&scope, "element-title"),
            author_id: scope.actor_id,
            content: "Sample review: keep the connector label readable.",
            x_position: 420.0,
            y_position: 60.0,
            created_at: now,
        };

        let collaborator = FixtureCollaborator {
            id: canvas_fixture_id(&scope, "collaborator-1"),
            user_id: canvas_fixture_id(&scope, "collaborator-user"),
            permission: "edit",
            added_by: scope.actor_id,
            added_at: now,
        };

        Self {
            scope,
            board,
            elements,
            version,
            comment,
            collaborator,
        }
    }

    /// Every seeded row as `(table, id)` in insertion order.
    pub fn rows(&self) -> Vec<(&'static str, Uuid)> {
        let mut rows = Vec::with_capacity(2 + self.elements.len() + 3);
        rows.push(("canvases", self.board.id));
        for element in &self.elements {
            rows.push(("canvas_elements", element.id));
        }
        rows.push(("canvas_versions", self.version.id));
        rows.push(("canvas_comments", self.comment.id));
        rows.push(("canvas_collaborators", self.collaborator.id));
        rows
    }
}

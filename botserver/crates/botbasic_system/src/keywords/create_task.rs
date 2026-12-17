use botbasic_types::UserSession;
use botbasic_types::BasicRuntime;
use chrono::Utc;
use log::trace;
use rhai::{Dynamic, Engine};


pub fn create_task_keyword(state: Arc<dyn BasicRuntime>, user: UserSession, engine: &mut Engine) {
    let state_clone = Arc::clone(&state);
    let user_clone = user.clone();

    if let Err(e) = engine
        .register_custom_syntax(
            [
                "CREATE_TASK",
                "$expr$",
                ",",
                "$expr$",
                ",",
                "$expr$",
                ",",
                "$expr$",
            ],
            false,
            move |context, inputs| {
                let title = context.eval_expression_tree(&inputs[0])?.to_string();
                let assignee = context.eval_expression_tree(&inputs[1])?.to_string();
                let due_date = context.eval_expression_tree(&inputs[2])?.to_string();
                let project_id_input = context.eval_expression_tree(&inputs[3])?;

                let project_id =
                    if project_id_input.is_unit() || project_id_input.to_string() == "null" {
                        None
                    } else {
                        Some(project_id_input.to_string())
                    };

                trace!(
                    "CREATE_TASK: title={}, assignee={}, due_date={}, project_id={:?} for user={}",
                    title,
                    assignee,
                    due_date,
                    project_id,
                    user_clone.user_id
                );

                let state_for_task = Arc::clone(&state_clone);
                let user_for_task = user_clone.clone();

                let (tx, rx) = std::sync::mpsc::channel();

                std::thread::spawn(move || {
                    let rt = tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(2)
                        .enable_all()
                        .build();

                    let send_err = if let Ok(_rt) = rt {
                        let result = execute_create_task(
                            &state_for_task,
                            &user_for_task,
                            &title,
                            &assignee,
                            &due_date,
                            project_id.as_deref(),
                        );
                        tx.send(result).err()
                    } else {
                        tx.send(Err("Failed to build tokio runtime".to_string()))
                            .err()
                    };

                    if send_err.is_some() {
                        log::error!("Failed to send CREATE_TASK result from thread");
                    }
                });

                match rx.recv_timeout(std::time::Duration::from_secs(10)) {
                    Ok(Ok(task_id)) => Ok(Dynamic::from(task_id)),
                    Ok(Err(e)) => Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                        format!("CREATE_TASK failed: {}", e).into(),
                        rhai::Position::NONE,
                    ))),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                            "CREATE_TASK timed out".into(),
                            rhai::Position::NONE,
                        )))
                    }
                    Err(e) => Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                        format!("CREATE_TASK thread failed: {}", e).into(),
                        rhai::Position::NONE,
                    ))),
                }
            },
        )
    {
        log::error!("Failed to register the custom syntax: {e}");
    }

    let state_clone2 = Arc::clone(&state);
    let user_clone2 = user;

    if let Err(e) = engine
        .register_custom_syntax(
            ["ASSIGN_SMART", "$expr$", ",", "$expr$", ",", "$expr$"],
            false,
            move |context, inputs| {
                let task_id = context.eval_expression_tree(&inputs[0])?.to_string();
                let team_input = context.eval_expression_tree(&inputs[1])?;
                let load_balance = context
                    .eval_expression_tree(&inputs[2])?
                    .as_bool()
                    .unwrap_or(true);

                let mut team = Vec::new();
                if team_input.is_array() {
                    let arr = team_input.cast::<rhai::Array>();
                    for item in arr.iter() {
                        team.push(item.to_string());
                    }
                } else {
                    team.push(team_input.to_string());
                }

                trace!(
                    "ASSIGN_SMART: task={}, team={:?}, load_balance={} for user={}",
                    task_id,
                    team,
                    load_balance,
                    user_clone2.user_id
                );

                let state_for_task = Arc::clone(&state_clone2);
                let user_for_task = user_clone2.clone();

                let (tx, rx) = std::sync::mpsc::channel();

                std::thread::spawn(move || {
                    let rt = tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(2)
                        .enable_all()
                        .build();

                    let send_err = if let Ok(_rt) = rt {
                        let result = smart_assign_task(
                            &state_for_task,
                            &user_for_task,
                            &task_id,
                            team,
                            load_balance,
                        );
                        tx.send(result).err()
                    } else {
                        tx.send(Err("Failed to build tokio runtime".to_string()))
                            .err()
                    };

                    if send_err.is_some() {
                        log::error!("Failed to send ASSIGN_SMART result from thread");
                    }
                });

                match rx.recv_timeout(std::time::Duration::from_secs(10)) {
                    Ok(Ok(assignee)) => Ok(Dynamic::from(assignee)),
                    Ok(Err(e)) => Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                        format!("ASSIGN_SMART failed: {}", e).into(),
                        rhai::Position::NONE,
                    ))),
                    Err(_) => Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                        "ASSIGN_SMART timed out".into(),
                        rhai::Position::NONE,
                    ))),
                }
            },
        )
    {
        log::error!("Failed to register the custom syntax: {e}");
    }
}

fn execute_create_task(
    state: &Arc<dyn BasicRuntime>,
    user: &UserSession,
    title: &str,
    assignee: &str,
    due_date: &str,
    project_id: Option<&str>,
) -> Result<String, String> {
    let task_uuid = Uuid::new_v4();
    let task_id = task_uuid.to_string();

    let due_datetime = parse_due_date(due_date)?;

    let actual_assignee = if assignee == "auto" {
        auto_assign_task(state, project_id)?
    } else {
        assignee.to_string()
    };

    let priority = determine_priority(due_datetime);

    let mut conn = state.db_pool().get().map_err(|e| format!("DB error: {}", e))?;

    // `tasks` stores a typed assignee/reporter and a mandatory branch. The
    // historical insert bound `assignee`/`created_by`, columns this schema does
    // not have, so every CREATE_TASK failed. Resolve an email (or a UUID) to
    // `assignee_id`, keep the caller as reporter, and scope the row to the
    // session's branch.
    let assignee_id = resolve_user_id(&mut conn, &actual_assignee);
    let project_uuid = project_id.and_then(|value| Uuid::parse_str(value).ok());
    let branch_id = user.branch_id;
    // `UserSession.user_id` is the canonical string form; `tasks.reporter_id`
    // is a nullable UUID.
    let reporter_id = Uuid::parse_str(&user.user_id).ok();

    let query = diesel::sql_query(
        "INSERT INTO tasks (id, title, assignee_id, reporter_id, due_date, project_id, priority, status, branch_id, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'todo', $8, $9, $10)",
    )
    .bind::<diesel::sql_types::Uuid, _>(task_uuid)
    .bind::<diesel::sql_types::Text, _>(title)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(assignee_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(reporter_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(&due_datetime)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(project_uuid)
    .bind::<diesel::sql_types::Text, _>(&priority)
    .bind::<diesel::sql_types::Uuid, _>(branch_id);

    let now = Utc::now();
    query
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .execute(&mut *conn).map_err(|e| {
        log::error!("Failed to create task: {}", e);
        format!("Failed to create task: {}", e)
    })?;

    match send_task_notification(state, &mut conn, task_uuid, title, assignee_id) {
        Ok(true) => trace!("Task '{}' notification stored for assignee (ID: {})", title, task_id),
        Ok(false) => trace!("Task '{}' created unassigned; no notification stored (ID: {})", title, task_id),
        Err(error) => log::warn!(
            "Task '{}' created (ID: {}) but notification was not stored: {}",
            title,
            task_id,
            error
        ),
    }

    trace!(
        "Created task '{}' assigned to {} (ID: {})",
        title,
        actual_assignee,
        task_id
    );

    Ok(task_id)
}


use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

mod create_task_helpers;

use create_task_helpers::{
    auto_assign_task, determine_priority, parse_due_date, resolve_user_id, send_task_notification,
    smart_assign_task,
};

#[cfg(test)]
#[path = "create_task_tests.rs"]
mod create_task_tests;

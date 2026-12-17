use serde_json::{json, Value};

pub fn make_tasks(count: usize) -> Vec<Value> {
    let now = 1;
    let statuses = ["todo", "inprogress", "review", "done"];
    let priorities = ["low", "medium", "high", "urgent"];
    let mut tasks = Vec::new();
    for index in 0..count {
        tasks.push(json!({
            "id": format!("t-{}", index + 1),
            "title": format!("Task {}", index + 1),
            "status": statuses[index % 4],
            "priority": priorities[index % 4],
            "start": now + (index as i64) * 86_400_000,
            "end": now + ((index as i64) + 2) * 86_400_000,
            "progress": 10 * index,
            "assignee": "Ana",
            "tags": ["tag"],
            "depends": []
        }));
    }
    tasks
}

pub fn seed_plan(count: usize) -> Value {
    json!({
        "id": "11111111-1111-1111-1111-111111111111",
        "title": "Release plan",
        "tasks": make_tasks(count),
        "members": [],
        "createdAt": 1
    })
}

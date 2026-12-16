use super::*;
use serde_json::json;

#[tokio::test]
async fn registry_checks_the_published_harness_contract() -> Result<(), String> {
    let registry = ToolRegistry::new();
    registry.validate_arguments("git/diff", &json!({"project":"fixture","cached":true})).await?;
    registry.validate_arguments("logs/read", &json!({"project":"fixture","path":"logs/app.log","lines":2})).await?;
    for (tool, arguments) in [
        ("git/diff", json!({"project":"fixture","cached":"true"})),
        ("git/init", json!({"project":"fixture","clone_url":"fixture"})),
        ("logs/read", json!({"project":"fixture","lines":2})),
        ("logs/read", json!({"project":"fixture","path":"logs/app.log","lines":2001})),
        ("logs/read", json!({"project":"fixture","path":"logs/app.log","limit":2})),
        ("deploy_app", json!({"app_name":"fixture","org":"test","project_type":"site","files":{"index.html":"fixture"}})),
    ] {
        assert!(registry.validate_arguments(tool, &arguments).await.is_err(), "{tool}");
    }
    Ok(())
}

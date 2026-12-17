use super::*;

pub async fn handle_disable_mcp_server(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Query(params): Query<BotQuery>,
) -> impl IntoResponse {
    let bot_id = safe_bot_id(params.bot_id.as_deref());
    let work_path = get_work_path_or_default(&state.get_work_path);

    match set_mcp_server_enabled(&work_path, &bot_id, &name, false) {
        Ok(()) => {
            crate::mcp_discovery::invalidate_server(&bot_id, &name);
            Json(ApiResponse::success(format!("MCP server '{}' disabled", name)))
        }
        Err(e) => Json(ApiResponse::<String>::error(&e)),
    }
}
pub async fn handle_list_mcp_server_tools(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Query(params): Query<BotQuery>,
) -> impl IntoResponse {
    let bot_id = safe_bot_id(params.bot_id.as_deref());
    let work_path = get_work_path_or_default(&state.get_work_path);

    let loader = make_mcp_loader(&state.mcp_loader, &work_path, &bot_id);

    match loader.load_server(&name) {
        Some(server) => {
            let discovery = crate::mcp_discovery::snapshot(&bot_id, &server);
            if !discovery.tools_active {
                return (
                    StatusCode::CONFLICT,
                    Json(ApiResponse::<Vec<McpToolResponse>>::error(&format!(
                        "MCP server '{}' has no verified tool discovery ({})",
                        name, discovery.health
                    ))),
                )
                    .into_response();
            }
            let tools: Vec<McpToolResponse> = discovery
                .tools
                .iter()
                .map(|tool| McpToolResponse {
                    name: tool.name.clone(),
                    description: tool.description.clone(),
                    server_name: server.name.clone(),
                    risk_level: "medium".to_string(),
                    requires_approval: server.tools.iter().any(|item| item.requires_approval),
                    source: "mcp".to_string(),
                })
                .collect();
            Json(ApiResponse::success(tools)).into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            Json(ApiResponse::<Vec<McpToolResponse>>::error(&format!(
                "MCP server '{}' not found", name
            ))),
        )
            .into_response(),
    }
}
pub async fn handle_test_mcp_server(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Query(params): Query<BotQuery>,
) -> impl IntoResponse {
    let bot_id = safe_bot_id(params.bot_id.as_deref());
    let work_path = get_work_path_or_default(&state.get_work_path);
    let loader = make_mcp_loader(&state.mcp_loader, &work_path, &bot_id);

    let Some(server) = loader.load_server(&name) else {
        return (
            StatusCode::NOT_FOUND,
            Json(ApiResponse::<serde_json::Value>::error(&format!(
                "MCP server '{}' not found", name
            ))),
        )
            .into_response();
    };
    if !server.enabled {
        let disabled = crate::mcp_discovery::snapshot(&bot_id, &server);
        return Json(ApiResponse {
            success: false,
            data: Some(serde_json::json!({
                "name": server.name,
                "enabled": false,
                "status": "disabled",
                "health": disabled.health,
                "reachable": null,
                "stale": false,
                "message": "MCP server is disabled; no probe was sent",
                "last_checked": disabled.last_checked,
                "response_time_ms": null,
                "tools": [],
                "tools_count": null,
                "tools_active": false,
                "error": null,
            })),
            error: Some(format!("MCP server '{}' is disabled; no probe was sent", name)),
        })
        .into_response();
    }
    let snapshot = crate::mcp_discovery::probe_and_record(&bot_id, &server).await;
    let status = if snapshot.health == "connected" {
        "ok"
    } else {
        "error"
    };
    let message = if snapshot.health == "connected" {
        let count = snapshot
            .tools_count
            .map(|count| count.to_string())
            .unwrap_or_else(|| "unknown".to_string());
        format!("MCP server '{}' connected — discovered {} tool(s)", name, count)
    } else {
        format!(
            "MCP server '{}' {}: {}",
            name,
            snapshot.health,
            snapshot
                .error
                .as_deref()
                .unwrap_or("discovery did not complete")
        )
    };
    let data = serde_json::json!({
        "name": server.name,
        "enabled": true,
        "status": status,
        "message": message,
        "health": snapshot.health,
        "reachable": snapshot.reachable.unwrap_or(false),
        "stale": snapshot.stale,
        "response_time_ms": snapshot.response_time_ms,
        "last_checked": snapshot.last_checked,
        "tools_count": snapshot.tools_count,
        "tools": snapshot.tools.clone(),
        "tools_active": snapshot.tools_active,
        "error": snapshot.error.clone(),
    });
    if snapshot.health == "connected" {
        Json(ApiResponse {
            success: true,
            data: Some(data),
            error: None,
        })
        .into_response()
    } else {
        let error = snapshot
            .error
            .clone()
            .unwrap_or_else(|| "MCP discovery did not complete".to_string());
        Json(ApiResponse {
            success: false,
            data: Some(data),
            error: Some(error),
        })
        .into_response()
    }
}
pub async fn handle_scan_mcp_directory(
    State(state): State<Arc<AppState>>,
    Query(params): Query<BotQuery>,
) -> impl IntoResponse {
    let bot_id = safe_bot_id(params.bot_id.as_deref());
    let work_path = get_work_path_or_default(&state.get_work_path);

    let loader = make_mcp_loader(&state.mcp_loader, &work_path, &bot_id);
    let result = loader.load();

    Json(ApiResponse::success(serde_json::json!({
        "file": result.file_path.to_string_lossy(),
        "servers_found": result.servers.len(),
        "lines_processed": result.lines_processed,
        "errors": result.errors.iter().map(|e| serde_json::json!({
            "line": e.line,
            "message": e.message,
            "recoverable": e.recoverable
        })).collect::<Vec<_>>(),
        "servers": result.servers.iter().map(|s| {
            let snapshot = crate::mcp_discovery::snapshot(&bot_id, s);
            serde_json::json!({
                "name": s.name,
                "type": s.server_type,
                "enabled": s.enabled,
                "tools_count": snapshot.tools_count,
                "health": snapshot.health,
                "stale": snapshot.stale,
                "tools_active": snapshot.tools_active,
                "last_checked": snapshot.last_checked
            })
        }).collect::<Vec<_>>()
    })))
}
pub async fn handle_get_mcp_examples(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let examples = match &state.get_keywords {
        Some(_) => Vec::<serde_json::Value>::new(),
        None => Vec::new(),
    };
    Json(ApiResponse::success(examples))
}
pub async fn handle_list_all_tools(
    State(state): State<Arc<AppState>>,
    Query(params): Query<BotQuery>,
) -> impl IntoResponse {
    let bot_id = safe_bot_id(params.bot_id.as_deref());
    let work_path = get_work_path_or_default(&state.get_work_path);

    let mut all_tools: Vec<McpToolResponse> = Vec::new();

    let keywords = crate::state::get_keywords_or_default(&state.get_keywords);
    for keyword in keywords {
        all_tools.push(McpToolResponse {
            name: keyword.clone(),
            description: format!("BASIC keyword: {}", keyword),
            server_name: "builtin".to_string(),
            risk_level: "Safe".to_string(),
            requires_approval: false,
            source: "basic".to_string(),
        });
    }

    let loader = make_mcp_loader(&state.mcp_loader, &work_path, &bot_id);
    let scan_result = loader.load();

    for server in scan_result.servers {
        if !server.enabled {
            continue;
        }
        let discovery = crate::mcp_discovery::snapshot(&bot_id, &server);
        if !discovery.tools_active {
            continue;
        }
        for tool in discovery.tools {
            all_tools.push(McpToolResponse {
                name: format!("{}.{}", server.name, tool.name),
                description: tool.description,
                server_name: server.name.clone(),
                risk_level: "medium".to_string(),
                requires_approval: server.tools.iter().any(|item| item.requires_approval),
                source: "mcp".to_string(),
            });
        }
    }

    Json(ApiResponse::success(all_tools))
}
pub async fn handle_mcp_servers(
    State(state): State<Arc<AppState>>,
    Query(params): Query<BotQuery>,
) -> impl IntoResponse {
    let bot_id = safe_bot_id(params.bot_id.as_deref());
    let work_path = get_work_path_or_default(&state.get_work_path);

    let loader = make_mcp_loader(&state.mcp_loader, &work_path, &bot_id);
    let scan_result = loader.load();

    let catalog = load_mcp_servers_catalog();

    let mut html = String::new();
    html.push_str("<div class=\"mcp-container\" style=\"padding:1rem;\">");

    html.push_str("<div style=\"display:flex;justify-content:space-between;align-items:center;margin-bottom:1.5rem;\">");
    html.push_str("<div><h3 style=\"margin:0;\">MCP Servers</h3>");
    html.push_str("<p style=\"margin:0.25rem 0 0;color:#666;\">Model Context Protocol servers extend your bot's capabilities</p></div>");
    html.push_str("<div style=\"display:flex;gap:0.5rem;\">");
    html.push_str("<button style=\"padding:0.5rem 1rem;border:1px solid #ddd;border-radius:0.25rem;background:#f5f5f5;cursor:pointer;\" hx-post=\"/api/sources/mcp/scan\" hx-target=\"#mcp-grid\" hx-swap=\"innerHTML\">🔄 Reload</button>");
    html.push_str("<button style=\"padding:0.5rem 1rem;border:none;border-radius:0.25rem;background:#2196F3;color:white;cursor:pointer;\" onclick=\"showAddMcpModal()\">+ Add Server</button>");
    html.push_str("</div></div>");

    html.push_str("<div style=\"margin-bottom:2rem;\">");
    html.push_str("<h4 style=\"font-size:1.1rem;margin-bottom:0.75rem;\">🔧 Configured Servers</h4>");
    if let Err(e) = write!(
        html,
        "<div style=\"font-size:0.85rem);color:#666;margin-bottom:0.75rem;\"><span>Config:</span> <code style=\"background:#f5f5f5;padding:0.2rem 0.4rem;border-radius:0.25rem;\">{}</code>{}</div>",
        scan_result.file_path.to_string_lossy(),
        if loader.csv_exists() { "" } else { " <span style=\"background:#fff3cd;color:#856404;padding:0.2rem 0.4rem;border-radius:0.25rem;font-size:0.75rem;\">Not Found</span>" }
    ) {
        log::warn!("MCP server HTML write failed: {e}");
    }

    html.push_str("<div style=\"display:grid;grid-template-columns:repeat(auto-fill,minmax(300px,1fr));gap:1rem;\" id=\"mcp-grid\">");

    if scan_result.servers.is_empty() {
        html.push_str("<div style=\"display:flex;align-items:center;gap:0.5rem;padding:1rem;background:#f9f9f9;border-radius:0.5rem;color:#666;font-size:0.9rem;grid-column:1/-1;\"><span>🔌</span><span>No servers configured. Add from catalog below or create <code>mcp.csv</code>.</span></div>");
    } else {
        for server in &scan_result.servers {
            let discovery = crate::mcp_discovery::snapshot(&bot_id, server);
            let (status_text, status_bg, status_color) = match discovery.health.as_str() {
                "connected" => ("Connected", "#e8f5e9", "#2e7d32"),
                "unavailable" => ("Unavailable", "#ffebee", "#c62828"),
                "stale" => ("Stale", "#fff8e1", "#ef6c00"),
                "disabled" => ("Disabled", "#ffebee", "#c62828"),
                _ => ("Not checked", "#f5f5f5", "#666666"),
            };
            let tools_text = discovery
                .tools_count
                .map(|count| format!("{} tools", count))
                .unwrap_or_else(|| "tools unknown".to_string());

            if let Err(e) = write!(
                html,
                "<div style=\"background:#fff);border:1px solid #e0e0e0;border-left:3px solid #2196F3;border-radius:0.5rem;padding:1rem;\">
                <div style=\"display:flex;align-items:center;gap:0.75rem;margin-bottom:0.5rem;\">
                <div style=\"font-size:1.25rem;\">{}</div>
                <div style=\"flex:1;\"><h4 style=\"margin:0;font-size:0.95rem;\">{}</h4><span style=\"font-size:0.75rem;color:#888;\">{}</span></div>
                <span style=\"font-size:0.7rem;padding:0.2rem 0.5rem;border-radius:0.25rem;background:{};color:{};\">{}</span>
                </div>
                <p style=\"font-size:0.85rem;color:#666;margin:0.5rem 0;\">{}</p>
                <div style=\"display:flex;justify-content:space-between;align-items:center;margin-top:0.75rem;\">
                <span style=\"font-size:0.75rem;background:#e3f2fd;color:#1565c0;padding:0.2rem 0.5rem;border-radius:0.25rem;\">{}</span>
                <button style=\"padding:0.3rem 0.6rem;font-size:0.75rem;border:1px solid #ddd;border-radius:0.25rem;background:#f5f5f5;cursor:pointer;\" hx-post=\"/api/sources/mcp/{}/test\">Test</button>
                </div></div>",
                get_server_type_icon(&server.server_type),
                html_escape(&server.name),
                server.server_type,
                status_bg, status_color, status_text,
                if server.description.is_empty() { "<em>No description</em>".to_string() } else { html_escape(&server.description) },
                tools_text,
                html_escape(&server.name)
            ) {
                log::warn!("MCP server HTML write failed: {e}");
            }
        }
    }
    html.push_str("</div></div>");

    if let Some(ref catalog) = catalog {
        html.push_str("<div style=\"margin-bottom:2rem;\">");
        html.push_str("<h4 style=\"font-size:1.1rem;margin-bottom:0.75rem;\">📦 Available MCP Servers</h4>");
        html.push_str("<p style=\"color:#666;font-size:0.9rem;margin-bottom:1rem;\">Browse and add MCP servers from the catalog</p>");

        html.push_str("<div style=\"display:flex;flex-wrap:wrap;gap:0.5rem;margin-bottom:1rem;\" id=\"mcp-category-filter\">");
        html.push_str("<button class=\"category-btn active\" style=\"padding:0.4rem 0.8rem;border:1px solid #ddd;border-radius:1rem;background:#f5f5f5;cursor:pointer;font-size:0.8rem;\" onclick=\"filterMcpCategory(this, 'all')\">All</button>");
        for category in &catalog.categories {
            if let Err(e) = write!(
                html,
                "<button class=\"category-btn\" style=\"padding:0.4rem 0.8rem);border:1px solid #ddd;border-radius:1rem;background:#f5f5f5;cursor:pointer;font-size:0.8rem;\" onclick=\"filterMcpCategory(this, '{}')\"> {}</button>",
                html_escape(category),
                html_escape(category)
            ) {
                log::warn!("MCP server HTML write failed: {e}");
            }
        }
        html.push_str("</div>");

        html.push_str("<div style=\"display:grid;grid-template-columns:repeat(auto-fill,minmax(320px,1fr));gap:1rem;\" id=\"mcp-catalog-grid\">");
        for server in &catalog.mcp_servers {
            let badge_bg = match server.server_type.as_str() {
                "Local" => "#e3f2fd",
                "Remote" => "#e8f5e9",
                "Custom" => "#fff3e0",
                _ => "#f5f5f5",
            };
            let badge_color = match server.server_type.as_str() {
                "Local" => "#1565c0",
                "Remote" => "#2e7d32",
                "Custom" => "#ef6c00",
                _ => "#333",
            };
            let category_icon = get_category_icon(&server.category);

            if let Err(e) = write!(
                html,
                "<div class=\"server-card\" data-category=\"{}\" data-id=\"{}\" style=\"background:#fff;border:1px solid #e0e0e0;border-radius:0.75rem;padding:1rem;\">
                <div style=\"display:flex;align-items:flex-start;gap:0.75rem;margin-bottom:0.75rem;\">
                <div style=\"font-size:1.5rem;\">{}</div>
                <div style=\"flex:1;min-width:0;\">
                <h4 style=\"font-size:0.95rem;font-weight:600;margin:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;\">{}</h4>
                <span style=\"font-size:0.75rem;color:#888;\">{}</span>
                </div>
                <span style=\"font-size:0.65rem;padding:0.2rem 0.5rem;border-radius:0.25rem;white-space:nowrap;background:{};color:{};\">MCP: {}</span>
                </div>
                <p style=\"font-size:0.85rem;color:#666;margin-bottom:0.75rem;overflow:hidden;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;\">{}</p>
                <div style=\"display:flex;justify-content:space-between;align-items:center;\">
                <span style=\"font-size:0.75rem;color:#999;\">{} {}</span>
                <button style=\"padding:0.3rem 0.6rem;font-size:0.75rem;background:#4CAF50;color:white;border:none;border-radius:0.25rem;cursor:pointer;\" onclick=\"addCatalogServer('{}', '{}')\">+ Add</button>
                </div></div>",
                html_escape(&server.category),
                html_escape(&server.id),
                category_icon,
                html_escape(&server.name),
                html_escape(&server.provider),
                badge_bg, badge_color,
                html_escape(&server.server_type),
                html_escape(&server.description),
                category_icon,
                html_escape(&server.category),
                html_escape(&server.id),
                html_escape(&server.name)
            ) {
                log::warn!("MCP server HTML write failed: {e}");
            }
        }
        html.push_str("</div></div>");
    } else {
        html.push_str("<div style=\"margin-bottom:2rem;\">");
        html.push_str("<div style=\"text-align:center;padding:2rem;background:#f9f9f9;border-radius:0.5rem;\"><div style=\"font-size:2rem;\">📦</div><h4>MCP Catalog Not Found</h4><p style=\"color:#666;\">Create <code>3rdparty/mcp_servers.json</code> to browse available servers.</p></div>");
        html.push_str("</div>");
    }

    html.push_str("</div>");

    axum::response::Html(html)
}

//! i18n, security, settings, admin, editor, database, git, desktop, system,
//! chat, task, analytics, docs, paper, research and search routers merged
//! into the sub router.

use axum::Router;
use botcore::shared::state::AppState;
use std::sync::Arc;

pub(super) async fn merge_office_sub_routes(
    app_state: &Arc<AppState>,
    sub_router: &mut Router<()>,
) {
    *sub_router = sub_router
        .clone()
        .merge(crate::core::i18n::configure_i18n_routes().with_state(app_state.clone()));
    *sub_router = sub_router.clone().merge(
        crate::security::protection::configure_protection_routes().with_state(app_state.clone()),
    );
    *sub_router = sub_router
        .clone()
        .merge(crate::settings::configure_settings_routes().with_state(app_state.clone()));
    *sub_router = sub_router
        .clone()
        .merge(crate::jukebox::configure_jukebox_routes());
    *sub_router = sub_router
        .clone()
        .merge(crate::botmodels_gateway::configure_botmodels_gateway_routes());
    *sub_router = sub_router
        .clone()
        .merge(botcore::shared::admin::configure().with_state(app_state.clone()));
    *sub_router = sub_router
        .clone()
        .merge(botcore::shared::analytics::configure().with_state(app_state.clone()));
    // #2459 — canonical Prometheus scrape endpoint (text/plain; version=0.0.4)
    // alongside the legacy /api/metrics JSON/text route.
    *sub_router = sub_router
        .clone()
        .merge(botcore::shared::analytics::configure_canonical().with_state(app_state.clone()));
    *sub_router = sub_router
        .clone()
        .merge(botcore::organization_invitations::configure().with_state(app_state.clone()));

    // BotCoder IDE APIs
    #[cfg(feature = "editor")]
    {
        *sub_router = sub_router
            .clone()
            .merge(boteditor::configure().with_state(app_state.clone()));
    }
    #[cfg(feature = "database")]
    {
        *sub_router = sub_router
            .clone()
            .merge(botdatabase::configure().with_state(app_state.clone()));
    }
    #[cfg(feature = "git")]
    {
        *sub_router = sub_router
            .clone()
            .merge(botgit::configure().with_state(app_state.clone()));
    }
    #[cfg(feature = "desktop")]
    {
        *sub_router = sub_router
            .clone()
            .merge(botdesktop::routes::configure_routes(Some(
                app_state.conn.clone(),
            )));
    }
    *sub_router = sub_router
        .clone()
        .merge(crate::api::system::configure_system_routes().with_state(app_state.clone()));
    #[cfg(feature = "meet")]
    {
        *sub_router = sub_router
            .clone()
            .merge(crate::meet::configure().with_state(app_state.clone()));
    }

    #[cfg(feature = "chat")]
    {
        *sub_router = sub_router.clone().merge(
            crate::main_module::routes::chat_handlers::configure_chat_routes()
                .with_state(app_state.clone()),
        );
        *sub_router = sub_router.clone().merge(
            crate::main_module::routes::chat_history::configure_chat_history_routes()
                .with_state(app_state.clone()),
        );
    }

    *sub_router = sub_router.clone().merge(
        crate::main_module::routes::misc_handlers::configure_misc_routes()
            .with_state(app_state.clone()),
    );
    *sub_router = sub_router.clone().merge(
        crate::main_module::routes::bot_tree::configure_bot_tree_routes()
            .with_state(app_state.clone()),
    );
    *sub_router = sub_router.clone().merge(
        crate::main_module::routes::unified_search::configure_unified_search_routes()
            .with_state(app_state.clone()),
    );
    // #3219 — one entity-link resolver and one Related panel for every app.
    *sub_router = sub_router.clone().merge(
        crate::apps::links::configure_links_routes().with_state(app_state.clone()),
    );
    #[cfg(feature = "tasks")]
    {
        *sub_router = sub_router
            .clone()
            .merge(crate::tasks::configure_tasks_routes().with_state(Arc::new(
                bottasks::state::TasksState {
                    pool: app_state.conn.clone(),
                    run_command: Arc::new(|_cmd: &str, _args: &[&str]| -> Result<String, String> {
                        Ok(String::new())
                    }),
                    call_llm: Arc::new(|_prompt: &str, _ctx: &str| {
                        Box::pin(async { Ok(String::new()) })
                    }),
                    get_config: Arc::new(|_key: &str| -> Result<String, String> {
                        Ok(String::new())
                    }),
                    cache_get: Arc::new(|_key: String| Box::pin(async { Ok(None) })),
                    cache_set: Arc::new(|_key: String, _val: String, _ttl: Option<u64>| {
                        Box::pin(async { Ok(()) })
                    }),
                },
            )));
    }

    #[cfg(feature = "analytics")]
    {
        *sub_router = sub_router
            .clone()
            .merge(crate::analytics::routes::create_analytics_router(Arc::new(
                app_state.conn.clone(),
            )));
        *sub_router = sub_router.clone().merge(
            crate::analytics::insights::configure_insights_routes()
                .with_state(Arc::new(app_state.conn.clone())),
        );
    }

    #[cfg(feature = "docs")]
    {
        // #2135 — every Docs handler derives its namespace from the verified
        // owner, so the router gets the middleware that turns the platform
        // principal into a `DocUser` (owner resolution is shared with Slides and
        // Paper in `security::office_owner`).
        // #2499 — `with_in_memory_kb_index` installs the real in-memory KB indexer:
        // structured chunks from a save are embedded locally, inserted into a
        // shared `InMemoryKbIndex` and searchable in-process with ACL filtering.
        // No Qdrant or external embedding service is required (and no save is
        // made to depend on one).
        let docs_state = Arc::new(botdocs::state::DocState::with_in_memory_kb_index(
            Arc::new(app_state.conn.clone()),
            app_state
                .drive
                .clone()
                .unwrap_or_else(|| Arc::new(crate::drive::NoopDrive)),
            app_state.bucket_name.clone(),
            // #2459 — shared collector published at boot by state_builder.
            Arc::new(app_state.metrics_collector.clone()),
        ));

        // #2499 — publish the Docs state (and its permission-filtered in-memory
        // KB index) so the chat pipeline can inject citation-only context for
        // an authenticated principal. Never expose document content here.
        app_state.extensions.insert_blocking(docs_state.clone());

        // Pre-#2135 documents live under `users/default-user/docs`, a namespace
        // every account shared. On a single-user install the install owner is
        // provably the only account that wrote them, so they are copied into its
        // namespace (sources kept). A multi-user deployment has no derivable
        // owner, so the objects stay orphaned and are reported once.
        #[cfg(feature = "desktop-local")]
        let legacy_adopter: Option<String> = {
            let no_security = botcore::product::ProductConfig::load()
                .map(|product| product.no_security)
                .unwrap_or_else(|_| {
                    botcore::product::PRODUCT_CONFIG
                        .read()
                        .map(|product| product.no_security)
                        .unwrap_or(false)
                });
            if no_security {
                Some(crate::security::office_owner::office_install_owner())
            } else {
                None
            }
        };
        #[cfg(not(feature = "desktop-local"))]
        let legacy_adopter: Option<String> = None;

        let legacy_state = docs_state.clone();
        let boot_state = app_state.clone();
        tokio::spawn(async move {
            match legacy_adopter {
                Some(owner) => {
                    botdocs::legacy::adopt_legacy_namespace(&legacy_state, &owner).await;
                }
                None => {
                    botdocs::legacy::audit_legacy_namespace(&legacy_state).await;
                }
            }
            // #2499 — the in-memory KB index is empty after every restart.
            // Replay persisted documents into it so chat/search finds them
            // again without waiting for a re-save. Best effort, never fatal.
            let reindexed = legacy_state.reindex_persisted_documents().await;
            if reindexed > 0 {
                log::info!("botdocs: reindexed {reindexed} persisted documents into KB");
            }
            // #4543 — legacy document ingestion persists `kb_documents` rows
            // and projects cited chunks into the same process-local index.
            // Replay those rows too so imported docs stay searchable after a
            // restart/redeploy without re-importing them.
            let kb_reindexed = crate::main_module::migration::reindex_persisted_kb_documents(
                &boot_state,
                &legacy_state,
            )
            .await;
            if kb_reindexed > 0 {
                log::info!(
                    "botdocs: reindexed {kb_reindexed} persisted legacy-import KB documents"
                );
            }
        });

        *sub_router = sub_router.clone().merge(
            crate::docs::configure_docs_routes()
                .layer(axum::middleware::from_fn(
                    crate::docs::user_middleware::docs_user_middleware,
                ))
                .with_state(docs_state),
        );
    }

    #[cfg(feature = "paper")]
    {
        *sub_router = sub_router.clone().merge(
            crate::paper::configure_paper_routes()
                .layer(axum::middleware::from_fn(
                    crate::paper::user_middleware::paper_user_middleware,
                ))
                .with_state(
                    crate::main_module::routes::feature_routers::make_paper_state(app_state),
                ),
        );
    }

    #[cfg(feature = "research")]
    {
        #[derive(Debug, Clone)]
        struct ResearchAppState {
            pool: diesel::r2d2::Pool<diesel::r2d2::ConnectionManager<diesel::PgConnection>>,
            llm: Option<Arc<dyn botlib::traits::LLMProvider>>,
        }
        impl crate::research::ResearchState for ResearchAppState {
            fn db_pool(
                &self,
            ) -> &diesel::r2d2::Pool<diesel::r2d2::ConnectionManager<diesel::PgConnection>>
            {
                &self.pool
            }
            fn llm_provider(&self) -> Option<Arc<dyn botlib::traits::LLMProvider>> {
                self.llm.clone()
            }
        }

        // #2880 — scope comes from the caller's verified JWT branch claim via
        // `ResearchState::resolve_scope`; there is intentionally no
        // process-global default-bot resolver here.
        let research_state = Arc::new(ResearchAppState {
            pool: app_state.conn.clone(),
            llm: app_state.llm_provider.clone(),
        });
        *sub_router = sub_router
            .clone()
            .merge(crate::research::configure_research_routes().with_state(research_state.clone()));
        *sub_router = sub_router
            .clone()
            .merge(crate::research::ui::configure_research_ui_routes().with_state(research_state));
    }

    #[cfg(feature = "search")]
    {
        let search_state = Arc::new(crate::search::SearchService::new(
            Arc::new(app_state.conn.clone()),
            None,
        ));
        *sub_router = sub_router
            .clone()
            .merge(crate::search::configure_search_routes().with_state(search_state));
    }
}

use super::*;

/// Executes one already-parsed request and returns the response map BASIC
/// receives. Registration owns argument evaluation; the runner owns transport,
/// so the offline tests can replace the runner with a recorder and exercise the
/// exact registered form without opening a socket (#3560).
pub(crate) type RequestRunner =
    Arc<dyn Fn(Method, String, Option<Value>) -> Result<Value, String> + Send + Sync>;

/// The registered form for a request with a body: `KEYWORD "url", data`.
///
/// There is no `KEYWORD HTTP "url" WITH data` syntax and no compiler transform
/// that rewrites it, so the keyword, the comma and the argument order here are
/// the whole calling convention (#3560).
pub(super) fn register_body_request(
    engine: &mut Engine,
    keyword: &'static str,
    method: Method,
    runner: RequestRunner,
) {
    if let Err(e) = engine.register_custom_syntax(
        [keyword, "$expr$", ",", "$expr$"],
        false,
        move |context, inputs| {
            let url = context.eval_expression_tree(&inputs[0])?.to_string();
            let data = context.eval_expression_tree(&inputs[1])?;

            trace!("{keyword} request to: {url}");

            match runner(method.clone(), url, Some(dynamic_to_json(&data))) {
                Ok(response) => Ok(json_to_dynamic(&response)),
                Err(e) => Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                    format!("{keyword} failed: {e}").into(),
                    rhai::Position::NONE,
                ))),
            }
        },
    ) {
        log::error!("Failed to register the {keyword} custom syntax: {e}");
    }
}

/// The registered form for a request without a body: `DELETE HTTP "url"`.
pub(super) fn register_url_request(
    engine: &mut Engine,
    keyword: &'static str,
    method: Method,
    runner: RequestRunner,
) {
    if let Err(e) = engine.register_custom_syntax(
        ["DELETE", "HTTP", "$expr$"],
        false,
        move |context, inputs| {
            let url = context.eval_expression_tree(&inputs[0])?.to_string();

            trace!("{keyword} request to: {url}");

            match runner(method.clone(), url, None) {
                Ok(response) => Ok(json_to_dynamic(&response)),
                Err(e) => Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                    format!("{keyword} failed: {e}").into(),
                    rhai::Position::NONE,
                ))),
            }
        },
    ) {
        log::error!("Failed to register the {keyword} custom syntax: {e}");
    }
}

/// Blocks the Rhai thread for one request. The 60-second timeout covers the
/// worker runtime; a build failure or a panic-free error is reported as text so
/// BASIC raises a normal runtime error.
fn blocking_runner(method: Method, url: String, body: Option<Value>) -> Result<Value, String> {
    let (tx, rx) = std::sync::mpsc::channel();

    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build();

        let result = match rt {
            Ok(rt) => rt.block_on(async move { execute_http_request(method, &url, body, None).await }),
            Err(e) => Err(Box::new(e) as Box<dyn Error + Send + Sync>),
        };

        if let Err(e) = tx.send(result) {
            log::error!("Failed to send HTTP result from thread: {e}");
        }
    });

    match rx.recv_timeout(std::time::Duration::from_secs(60)) {
        Ok(Ok(response)) => Ok(response),
        Ok(Err(e)) => Err(e.to_string()),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            Err("request timed out".to_string())
        }
        Err(e) => Err(format!("request thread failed: {e}")),
    }
}

pub fn register_http_operations(state: Arc<dyn BasicRuntime>, user: UserSession, engine: &mut Engine) {
    register_post_keyword(Arc::clone(&state), user.clone(), engine);
    register_put_keyword(Arc::clone(&state), user.clone(), engine);
    register_patch_keyword(Arc::clone(&state), user.clone(), engine);
    register_delete_http_keyword(Arc::clone(&state), user.clone(), engine);
    register_set_header_keyword(Arc::clone(&state), user.clone(), engine);
    register_graphql_keyword(Arc::clone(&state), user.clone(), engine);
    register_soap_keyword(Arc::clone(&state), user.clone(), engine);
    register_clear_headers_keyword(state, user, engine);
}

pub fn register_post_keyword(_state: Arc<dyn BasicRuntime>, _user: UserSession, engine: &mut Engine) {
    register_body_request(engine, "POST", Method::POST, Arc::new(blocking_runner));
}

pub fn register_put_keyword(_state: Arc<dyn BasicRuntime>, _user: UserSession, engine: &mut Engine) {
    register_body_request(engine, "PUT", Method::PUT, Arc::new(blocking_runner));
}

pub fn register_patch_keyword(_state: Arc<dyn BasicRuntime>, _user: UserSession, engine: &mut Engine) {
    register_body_request(engine, "PATCH", Method::PATCH, Arc::new(blocking_runner));
}

pub fn register_delete_http_keyword(
    _state: Arc<dyn BasicRuntime>,
    _user: UserSession,
    engine: &mut Engine,
) {
    register_url_request(
        engine,
        "DELETE HTTP",
        Method::DELETE,
        Arc::new(blocking_runner),
    );
}

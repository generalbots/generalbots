use super::*;

/// Locale used for the chat notices: the language the session announced, then
/// the bot/org `locale` configuration, then English (same rule as the
/// suggestion labels).
fn locale_for(runtime: &dyn BasicRuntime, user: &UserSession) -> botlib::i18n::Locale {
    let announced = user
        .context_data
        .get("locale")
        .and_then(serde_json::Value::as_str);
    let configured = runtime.config_value("locale");
    crate::keywords::add_suggestion::pick_locale(announced, configured.as_deref())
}

/// Tells the conversation why the send did not happen. A failed `SEND MAIL`
/// used to be visible only in the log (or replaced by a generic "could not
/// execute"), so the user could not tell a missing relay from a delivery
/// failure (#3083).
fn notify(runtime: &dyn BasicRuntime, user: &UserSession, message: String) {
    let channel = user
        .context_data
        .get("channel")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("web")
        .to_string();
    let recipient = user
        .context_data
        .get("channel_user_id")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| user.user_id.to_string());
    let response = botlib::models::BotResponse::new(
        user.bot_id.to_string(),
        user.id.to_string(),
        recipient,
        message,
        channel,
    );
    if let Err(error) = runtime.send_message(&response) {
        log::error!("SEND MAIL: could not deliver the failure notice: {error}");
    }
}

/// Converts a failed send into the single message the user reads, logs the
/// internal detail, and returns the text as the keyword result so the model
/// also sees why the action did not complete.
fn report_failure(
    runtime: &dyn BasicRuntime,
    user: &UserSession,
    keyword: &str,
    error: SendMailError,
) -> Dynamic {
    log::error!("{keyword} failed: {}", error.detail());
    let message = error.user_message(&locale_for(runtime, user));
    notify(runtime, user, message.clone());
    Dynamic::from(message)
}

pub fn send_mail_keyword(runtime: Arc<dyn BasicRuntime>, user: UserSession, engine: &mut Engine) {
    let runtime_clone = Arc::clone(&runtime);
    let user_clone = user.clone();

    if let Err(e) = engine.register_custom_syntax(
        [
            "SEND", "MAIL", "$expr$", ",", "$expr$", ",", "$expr$", ",", "$expr$",
        ],
        false,
        move |context, inputs| {
            let to = context.eval_expression_tree(&inputs[0])?.to_string();
            let subject = context.eval_expression_tree(&inputs[1])?.to_string();
            let body = context.eval_expression_tree(&inputs[2])?.to_string();
            let attachments_input = context.eval_expression_tree(&inputs[3])?;

            let mut attachments = Vec::new();
            if attachments_input.is_array() {
                let arr = attachments_input.cast::<rhai::Array>();
                for item in arr.iter() {
                    attachments.push(item.to_string());
                }
            } else if !attachments_input.to_string().is_empty() {
                attachments.push(attachments_input.to_string());
            }

            botlog::safe_trace!(
                "SEND MAIL: to={}, subject={}, attachments={:?} for user={}",
                to,
                subject,
                attachments,
                user_clone.user_id
            );

            let runtime_for_task = Arc::clone(&runtime_clone);
            let runtime_for_notice = Arc::clone(&runtime_clone);
            let user_for_task = user_clone.clone();

            let (tx, rx) = std::sync::mpsc::channel();

            std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build();

                let send_err = if let Ok(rt) = rt {
                    let result = rt.block_on(async move {
                        execute_send_mail(
                            &runtime_for_task,
                            &user_for_task,
                            &to,
                            &subject,
                            &body,
                            attachments,
                            None,
                        )
                        .await
                    });
                    tx.send(result).err()
                } else {
                    tx.send(Err(SendMailError::DeliveryFailed {
                        detail: "Failed to build tokio runtime".to_string(),
                    }))
                    .err()
                };

                if send_err.is_some() {
                    log::error!("Failed to send SEND MAIL result from thread");
                }
            });

            match rx.recv_timeout(std::time::Duration::from_secs(30)) {
                Ok(Ok(message_id)) => Ok(Dynamic::from(message_id)),
                Ok(Err(error)) => Ok(report_failure(
                    runtime_for_notice.as_ref(),
                    &user_clone,
                    "SEND MAIL",
                    error,
                )),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Ok(report_failure(
                    runtime_for_notice.as_ref(),
                    &user_clone,
                    "SEND MAIL",
                    SendMailError::DeliveryFailed {
                        detail: "smtp delivery timed out".to_string(),
                    },
                )),
                Err(e) => Ok(report_failure(
                    runtime_for_notice.as_ref(),
                    &user_clone,
                    "SEND MAIL",
                    SendMailError::DeliveryFailed {
                        detail: format!("result channel failed: {e}"),
                    },
                )),
            }
        },
    ) {
        log::error!("Failed to register the custom syntax: {e}");
    }

    let runtime_clone2 = Arc::clone(&runtime);
    let user_clone2 = user.clone();

    if let Err(e) = engine.register_custom_syntax(
        [
            "SEND", "MAIL", "$expr$", ",", "$expr$", ",", "$expr$", "USING", "$expr$",
        ],
        false,
        move |context, inputs| {
            let to = context.eval_expression_tree(&inputs[0])?.to_string();
            let subject = context.eval_expression_tree(&inputs[1])?.to_string();
            let body = context.eval_expression_tree(&inputs[2])?.to_string();
            let using_account = context.eval_expression_tree(&inputs[3])?.to_string();

            botlog::safe_info!(
                "SEND MAIL USING: to={}, subject={}, using={} for user={}",
                to,
                subject,
                using_account,
                user_clone2.user_id
            );

            let runtime_for_task = Arc::clone(&runtime_clone2);
            let runtime_for_notice = Arc::clone(&runtime_clone2);
            let user_for_task = user_clone2.clone();

            let (tx, rx) = std::sync::mpsc::channel();

            std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build();

                let send_err = if let Ok(rt) = rt {
                    let result = rt.block_on(async move {
                        execute_send_mail(
                            &runtime_for_task,
                            &user_for_task,
                            &to,
                            &subject,
                            &body,
                            vec![],
                            Some(using_account),
                        )
                        .await
                    });
                    tx.send(result).err()
                } else {
                    tx.send(Err(SendMailError::DeliveryFailed {
                        detail: "Failed to build tokio runtime".to_string(),
                    }))
                    .err()
                };

                if send_err.is_some() {
                    log::error!("Failed to send SEND MAIL USING result from thread");
                }
            });

            match rx.recv_timeout(std::time::Duration::from_secs(30)) {
                Ok(Ok(message_id)) => Ok(Dynamic::from(message_id)),
                Ok(Err(error)) => Ok(report_failure(
                    runtime_for_notice.as_ref(),
                    &user_clone2,
                    "SEND MAIL USING",
                    error,
                )),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Ok(report_failure(
                    runtime_for_notice.as_ref(),
                    &user_clone2,
                    "SEND MAIL USING",
                    SendMailError::DeliveryFailed {
                        detail: "provider delivery timed out".to_string(),
                    },
                )),
                Err(e) => Ok(report_failure(
                    runtime_for_notice.as_ref(),
                    &user_clone2,
                    "SEND MAIL USING",
                    SendMailError::DeliveryFailed {
                        detail: format!("result channel failed: {e}"),
                    },
                )),
            }
        },
    ) {
        log::error!("Failed to register the custom syntax: {e}");
    }

    let runtime_clone3 = Arc::clone(&runtime);
    let user_clone3 = user.clone();

    if let Err(e) = engine.register_custom_syntax(
        ["SEND_TEMPLATE", "$expr$", ",", "$expr$", ",", "$expr$"],
        false,
        move |context, inputs| {
            let recipients_input = context.eval_expression_tree(&inputs[0])?;
            let template = context.eval_expression_tree(&inputs[1])?.to_string();
            let variables = context.eval_expression_tree(&inputs[2])?;

            let mut recipients = Vec::new();
            if recipients_input.is_array() {
                let arr = recipients_input.cast::<rhai::Array>();
                for item in arr.iter() {
                    recipients.push(item.to_string());
                }
            } else {
                recipients.push(recipients_input.to_string());
            }

            let vars_json = if variables.is_map() {
                json!(variables.to_string())
            } else {
                json!({})
            };

            botlog::safe_trace!(
                "SEND_TEMPLATE: recipients={:?}, template={} for user={}",
                recipients,
                template,
                user_clone3.user_id
            );

            let runtime_for_task = Arc::clone(&runtime_clone3);
            let user_for_task = user_clone3.clone();

            let (tx, rx) = std::sync::mpsc::channel();

            std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build();

                let send_err = if let Ok(rt) = rt {
                    let result = rt.block_on(async move {
                        execute_send_template(
                            &runtime_for_task,
                            &user_for_task,
                            recipients,
                            &template,
                            vars_json,
                        )
                        .await
                    });
                    tx.send(result).err()
                } else {
                    tx.send(Err("Failed to build tokio runtime".to_string()))
                        .err()
                };

                if send_err.is_some() {
                    log::error!("Failed to send SEND_TEMPLATE result from thread");
                }
            });

            match rx.recv_timeout(std::time::Duration::from_secs(60)) {
                Ok(Ok(count)) => Ok(Dynamic::from(count)),
                Ok(Err(e)) => Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                    format!("SEND_TEMPLATE failed: {}", e).into(),
                    rhai::Position::NONE,
                ))),
                Err(_) => Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                    "SEND_TEMPLATE timed out".into(),
                    rhai::Position::NONE,
                ))),
            }
        },
    ) {
        log::error!("Failed to register the custom syntax: {e}");
    }

    // Register send_mail as a regular function (for function call style: send_mail(to, subject, body, []))
    let runtime_fn = Arc::clone(&runtime);
    let user_fn = user.clone();
    engine.register_fn(
        "send_mail",
        move |to: Dynamic, subject: Dynamic, body: Dynamic, attachments: Dynamic| -> String {
            let to_str = to.to_string();
            let subject_str = subject.to_string();
            let body_str = body.to_string();

            let mut atts = Vec::new();
            if attachments.is_array() {
                let arr = attachments.cast::<rhai::Array>();
                for item in arr.iter() {
                    atts.push(item.to_string());
                }
            } else if !attachments.to_string().is_empty() {
                atts.push(attachments.to_string());
            }

            let runtime_for_task = Arc::clone(&runtime_fn);
            let runtime_for_notice = Arc::clone(&runtime_fn);
            let user_for_task = user_fn.clone();
            let (tx, rx) = std::sync::mpsc::channel();

            std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build();

                let result = if let Ok(rt) = rt {
                    rt.block_on(async {
                        execute_send_mail(
                            &runtime_for_task,
                            &user_for_task,
                            &to_str,
                            &subject_str,
                            &body_str,
                            atts,
                            None,
                        )
                        .await
                    })
                } else {
                    Err(SendMailError::DeliveryFailed {
                        detail: "Failed to build tokio runtime".to_string(),
                    })
                };

                if let Err(e) = tx.send(result) {
                    log::warn!("SEND_MAIL keyword: result channel send failed: {e}");
                }
            });

            match rx.recv_timeout(std::time::Duration::from_secs(30)) {
                Ok(Ok(message_id)) => message_id,
                Ok(Err(error)) => {
                    report_failure(runtime_for_notice.as_ref(), &user_fn, "send_mail", error)
                        .to_string()
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => report_failure(
                    runtime_for_notice.as_ref(),
                    &user_fn,
                    "send_mail",
                    SendMailError::DeliveryFailed {
                        detail: "smtp delivery timed out".to_string(),
                    },
                )
                .to_string(),
                Err(e) => report_failure(
                    runtime_for_notice.as_ref(),
                    &user_fn,
                    "send_mail",
                    SendMailError::DeliveryFailed {
                        detail: format!("result channel failed: {e}"),
                    },
                )
                .to_string(),
            }
        },
    );
}

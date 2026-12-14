use super::*;
use std::time::Duration;

/// Shapes a successful provider result as the map every caller sees.
fn sms_result_map(result: SmsSendResult) -> rhai::Map {
    let mut map = rhai::Map::new();
    map.insert("success".into(), Dynamic::from(result.success));
    map.insert(
        "message_id".into(),
        Dynamic::from(result.message_id.unwrap_or_else(String::new)),
    );
    map.insert("provider".into(), Dynamic::from(result.provider));
    map.insert("to".into(), Dynamic::from(result.to));
    map.insert("priority".into(), Dynamic::from(result.priority));
    if let Some(err) = result.error {
        map.insert("error".into(), Dynamic::from(err));
    }
    map
}

/// Runs the async sender from Rhai's synchronous engine.
fn send_sms_blocking(
    state: Arc<dyn BasicRuntime>,
    user: UserSession,
    phone: String,
    message: String,
    provider: Option<String>,
    priority: Option<String>,
) -> Result<rhai::Map, String> {
    let (tx, rx) = std::sync::mpsc::channel();

    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build();
        let result = match rt {
            Ok(rt) => rt.block_on(async move {
                execute_send_sms(
                    &*state,
                    &user,
                    &phone,
                    &message,
                    provider.as_deref(),
                    priority.as_deref(),
                )
                .await
            }),
            Err(e) => Err(format!("Failed to build tokio runtime: {e}").into()),
        };
        if tx.send(result).is_err() {
            log::error!("Failed to send SEND SMS result from thread");
        }
    });

    match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(Ok(result)) => Ok(sms_result_map(result)),
        Ok(Err(e)) => Err(format!("SEND SMS failed: {e}")),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            Err("SEND SMS timed out".to_string())
        }
        Err(e) => Err(format!("SEND SMS thread failed: {e}")),
    }
}

/// A third argument is either a priority word or a provider override. The
/// positional ambiguity is documented and kept for backwards compatibility.
fn split_third_argument(third: &str) -> (Option<String>, Option<String>) {
    let lowered = third.to_lowercase();
    if matches!(
        lowered.as_str(),
        "low" | "normal" | "high" | "urgent" | "critical"
    ) {
        (None, Some(third.to_string()))
    } else {
        (Some(third.to_string()), None)
    }
}

fn dynamic_sms_result(
    result: Result<rhai::Map, String>,
) -> Dynamic {
    match result {
        Ok(map) => Dynamic::from(map),
        Err(e) => Dynamic::from(format!("ERROR: {e}")),
    }
}

pub fn register_sms_keywords(state: Arc<dyn BasicRuntime>, user: UserSession, engine: &mut Engine) {
    // The four-argument statement form remains a custom syntax; the spaced and
    // underscored spellings are rewritten to `send_sms(...)` by the compiler,
    // because Rhai keeps only one custom syntax per first token (`SEND_SMS`).
    register_send_sms_full_keyword(Arc::clone(&state), user.clone(), engine);
    register_send_sms_functions(state, user, engine);
}

fn register_send_sms_functions(
    state: Arc<dyn BasicRuntime>,
    user: UserSession,
    engine: &mut Engine,
) {
    let state_two = Arc::clone(&state);
    let user_two = user.clone();
    engine.register_fn("send_sms", move |phone: &str, message: &str| -> Dynamic {
        dynamic_sms_result(send_sms_blocking(
            Arc::clone(&state_two),
            user_two.clone(),
            phone.to_string(),
            message.to_string(),
            None,
            None,
        ))
    });

    let state_three = Arc::clone(&state);
    let user_three = user.clone();
    engine.register_fn(
        "send_sms",
        move |phone: &str, message: &str, third: &str| -> Dynamic {
            let (provider, priority) = split_third_argument(third);
            dynamic_sms_result(send_sms_blocking(
                Arc::clone(&state_three),
                user_three.clone(),
                phone.to_string(),
                message.to_string(),
                provider,
                priority,
            ))
        },
    );

    let state_four = Arc::clone(&state);
    let user_four = user.clone();
    engine.register_fn(
        "send_sms",
        move |phone: &str, message: &str, provider: &str, priority: &str| -> Dynamic {
            dynamic_sms_result(send_sms_blocking(
                Arc::clone(&state_four),
                user_four.clone(),
                phone.to_string(),
                message.to_string(),
                Some(provider.to_string()),
                Some(priority.to_string()),
            ))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::split_third_argument;

    #[test]
    fn third_argument_priority_words_are_priorities() {
        for word in ["low", "NORMAL", "High", "urgent", "CRITICAL"] {
            assert_eq!(
                split_third_argument(word),
                (None, Some(word.to_string())),
                "{word}"
            );
        }
    }

    #[test]
    fn third_argument_other_values_are_provider_overrides() {
        for provider in ["twilio", "aws", "vonage", "messagebird", "custom-gateway"] {
            assert_eq!(
                split_third_argument(provider),
                (Some(provider.to_string()), None),
                "{provider}"
            );
        }
    }
}

//! Directory identity stage for resumable signup (#4230).
//!
//! Network calls run outside SQL transactions. A retry reconciles by looking
//! up the email before importing, and a failed password probe removes only an
//! identity created by the current call.

use crate::api::{directory_url_allows_password, signup_email_verified};
use crate::SaasService;

use super::model::VerificationState;
use super::rules::directory_user_id_is_safe;
use super::store::{mark_directory_identity_owned, AttemptRow};

pub(crate) enum DirectoryStageOutcome {
    Provisioned { user_id: String, verified: bool },
    Skipped,
    Failed {
        code: &'static str,
        verification: VerificationState,
    },
}

fn with_dir_headers(
    request: reqwest::RequestBuilder,
    token: &str,
    external_domain: Option<&str>,
) -> reqwest::RequestBuilder {
    let request = request.header("Authorization", format!("Bearer {token}"));
    match external_domain {
        Some(host) => request.header("Host", host),
        None => request,
    }
}

async fn search_directory_user_id(
    client: &reqwest::Client,
    url: &str,
    token: &str,
    external_domain: Option<&str>,
    email: &str,
) -> Result<Option<String>, &'static str> {
    let request = with_dir_headers(
        client.post(format!("{url}/management/v1/users/_search")),
        token,
        external_domain,
    )
    .json(&serde_json::json!({
        "queries": [{
            "emailQuery": {
                "emailAddress": email,
                "method": "TEXT_QUERY_METHOD_EQUALS"
            }
        }]
    }));
    let response = request.send().await.map_err(|_| "directory_unreachable")?;
    if !response.status().is_success() {
        return Err("directory_lookup_failed");
    }
    let data = response.json::<serde_json::Value>().await.map_err(|_| "directory_lookup_failed")?;
    Ok(data
        .get("result")
        .and_then(|result| result.as_array())
        .and_then(|users| users.first())
        .and_then(|user| user.get("id"))
        .and_then(|id| id.as_str())
        .map(str::to_string))
}

async fn probe_directory_password(
    client: &reqwest::Client,
    dir_url: &str,
    token: &str,
    external_domain: Option<&str>,
    email: &str,
    password: &str,
) -> bool {
    let probe = with_dir_headers(
        client.post(format!("{dir_url}/v2/sessions")),
        token,
        external_domain,
    )
    .json(&serde_json::json!({
        "checks": {
            "user": { "loginName": email },
            "password": { "password": password }
        }
    }))
    .send()
    .await;
    matches!(probe, Ok(response) if response.status().is_success())
}

/// Creates or reconciles the directory identity. A retry after a lost
/// response finds the existing user by email before importing, and a failed
/// password probe rolls back only an account created by this call.
pub(crate) async fn provision_directory_identity(
    service: &SaasService,
    attempt: &AttemptRow,
    password: Option<&str>,
) -> DirectoryStageOutcome {
    let (Some(dir_url), Some(dir_token)) = (
        service.config.directory_api_url.as_deref(),
        service.config.directory_service_token.as_deref(),
    ) else {
        return DirectoryStageOutcome::Skipped;
    };
    if !directory_url_allows_password(dir_url, service.config.directory_allow_insecure_http) {
        tracing::error!(
            "signup: directory URL would send identity data over insecure public http; skipping identity creation"
        );
        return DirectoryStageOutcome::Failed {
            code: "identity_insecure_transport",
            verification: VerificationState::Unknown,
        };
    }
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
    {
        Ok(client) => client,
        Err(_) => {
            return DirectoryStageOutcome::Failed {
                code: "directory_unavailable",
                verification: VerificationState::Unknown,
            };
        }
    };
    let external = service.config.directory_external_domain.as_deref();
    let mut user_id = attempt.directory_user_id.clone();
    let mut verified_email: Option<String> = None;
    let mut created_here = false;

    if user_id.is_none() {
        match search_directory_user_id(&client, dir_url, dir_token, external, &attempt.email).await {
            Ok(found) => user_id = found,
            Err(code) => {
                tracing::warn!("signup directory lookup failed for attempt {}: {code}", attempt.id);
                return DirectoryStageOutcome::Failed {
                    code,
                    verification: VerificationState::Unknown,
                };
            }
        }
    }

    if user_id.is_none() {
        let parts: Vec<&str> = attempt.display_name.splitn(2, ' ').collect();
        let first_name = parts.first().copied().unwrap_or("");
        let last_name = parts.get(1).copied().unwrap_or("");
        let request = with_dir_headers(
            client.post(format!("{dir_url}/management/v1/users/human/_import")),
            dir_token,
            external,
        )
        .json(&serde_json::json!({
            "userName": &attempt.email,
            "profile": {
                "firstName": first_name,
                "lastName": last_name,
                "displayName": &attempt.display_name
            },
            // #2811 — never assert a verified address; only the IdP echo counts.
            "email": { "email": &attempt.email, "isEmailVerified": false },
            "password": password.map(str::trim).filter(|p| !p.is_empty()).unwrap_or(""),
        }));
        match request.send().await {
            Ok(response) if response.status().is_success() => {
                match response.json::<serde_json::Value>().await {
                    Ok(data) => {
                        verified_email = data
                            .get("verifiedEmail")
                            .and_then(|value| value.as_str())
                            .map(str::to_string);
                        user_id = data
                            .get("userId")
                            .or_else(|| data.get("id"))
                            .and_then(|value| value.as_str())
                            .map(str::to_string);
                        if user_id.is_none() {
                            return DirectoryStageOutcome::Failed {
                                code: "identity_provisioning_failed",
                                verification: VerificationState::Unknown,
                            };
                        }
                        created_here = true;
                    }
                    Err(_) => {
                        return DirectoryStageOutcome::Failed {
                            code: "identity_lookup_required",
                            verification: VerificationState::Unknown,
                        };
                    }
                }
            }
            Ok(response) => {
                tracing::warn!(
                    "signup: Zitadel user creation returned {} for attempt {}",
                    response.status(),
                    attempt.id
                );
                return DirectoryStageOutcome::Failed {
                    code: "identity_provisioning_failed",
                    verification: VerificationState::Unknown,
                };
            }
            Err(_) => {
                tracing::warn!("signup: Zitadel user creation transport error for attempt {}", attempt.id);
                return DirectoryStageOutcome::Failed {
                    code: "identity_lookup_required",
                    verification: VerificationState::Unknown,
                };
            }
        }
    }

    let Some(user_id) = user_id else {
        return DirectoryStageOutcome::Failed {
            code: "identity_provisioning_failed",
            verification: VerificationState::Unknown,
        };
    };
    if !directory_user_id_is_safe(&user_id) {
        return DirectoryStageOutcome::Failed {
            code: "identity_provisioning_failed",
            verification: VerificationState::Unknown,
        };
    }

    if let Some(password) = password.map(str::trim).filter(|p| !p.is_empty()) {
        let mut pw_ok = false;
        if created_here {
            let pw_request = with_dir_headers(
                client.post(format!("{dir_url}/management/v1/users/{user_id}/password")),
                dir_token,
                external,
            )
            .json(&serde_json::json!({ "password": password }));
            match pw_request.send().await {
                Ok(response) if response.status().is_success() => {
                    pw_ok = probe_directory_password(
                        &client,
                        dir_url,
                        dir_token,
                        external,
                        &attempt.email,
                        password,
                    )
                    .await;
                }
                Ok(response) => {
                    tracing::error!(
                        "signup: Zitadel password set returned {} for attempt {}",
                        response.status(),
                        attempt.id
                    );
                }
                Err(_) => {
                    tracing::error!(
                        "signup: Zitadel password set transport error for attempt {}",
                        attempt.id
                    );
                }
            }
        } else {
            // Never overwrite the credential of an identity that predates this
            // call. A successful probe only proves a retry of an import that
            // already carried this password.
            pw_ok = probe_directory_password(
                &client,
                dir_url,
                dir_token,
                external,
                &attempt.email,
                password,
            )
            .await;
        }
        if !pw_ok {
            if created_here {
                let delete = with_dir_headers(
                    client.delete(format!("{dir_url}/management/v1/users/{user_id}")),
                    dir_token,
                    external,
                )
                .send()
                .await;
                if delete.is_err() {
                    tracing::warn!("signup: rollback delete failed for attempt {}", attempt.id);
                }
            }
            return DirectoryStageOutcome::Failed {
                code: if created_here {
                    "identity_provisioning_failed"
                } else {
                    "identity_reauthentication_required"
                },
                verification: VerificationState::Unknown,
            };
        }
    } else if !created_here {
        return DirectoryStageOutcome::Failed {
            code: "identity_reauthentication_required",
            verification: VerificationState::Unknown,
        };
    }

    if created_here {
        match service.pool().get() {
            Ok(mut conn) => {
                if let Err(error) = mark_directory_identity_owned(&mut conn, attempt.id) {
                    tracing::warn!(
                        "signup: identity ownership mark failed for attempt {}: {error}",
                        attempt.id
                    );
                }
            }
            Err(error) => {
                tracing::warn!(
                    "signup: identity ownership pool error for attempt {}: {error}",
                    attempt.id
                );
            }
        }
    }

    DirectoryStageOutcome::Provisioned {
        user_id,
        verified: verified_email
            .as_deref()
            .is_some_and(|email| signup_email_verified(Some(email), &attempt.email)),
    }
}

/// Best-effort cleanup of a directory identity when an unverified signup is
/// explicitly abandoned via start-over.
pub(crate) async fn delete_directory_identity(service: &SaasService, user_id: &str) {
    let (Some(dir_url), Some(dir_token)) = (
        service.config.directory_api_url.as_deref(),
        service.config.directory_service_token.as_deref(),
    ) else {
        return;
    };
    if !directory_user_id_is_safe(user_id)
        || !directory_url_allows_password(dir_url, service.config.directory_allow_insecure_http)
    {
        tracing::warn!("signup start-over identity cleanup skipped for unsafe target");
        return;
    }
    let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
    else {
        return;
    };
    let request = with_dir_headers(
        client.delete(format!("{dir_url}/management/v1/users/{user_id}")),
        dir_token,
        service.config.directory_external_domain.as_deref(),
    );
    match request.send().await {
        Ok(response) if !response.status().is_success() => {
            tracing::warn!(
                "signup start-over identity cleanup returned {}",
                response.status()
            );
        }
        Ok(_) => {}
        Err(error) => {
            tracing::warn!("signup start-over identity cleanup transport error: {error}");
        }
    }
}

/// Best-effort verification email resend against Zitadel. The persisted
/// cooldown/window check is the caller's idempotency guard.
pub(crate) async fn request_verification_email(service: &SaasService, attempt: &AttemptRow) -> bool {
    let (Some(dir_url), Some(dir_token), Some(user_id)) = (
        service.config.directory_api_url.as_deref(),
        service.config.directory_service_token.as_deref(),
        attempt.directory_user_id.as_deref(),
    ) else {
        return false;
    };
    if !directory_user_id_is_safe(user_id)
        || !directory_url_allows_password(dir_url, service.config.directory_allow_insecure_http)
    {
        tracing::warn!(
            "signup verification resend skipped for unsafe directory target on attempt {}",
            attempt.id
        );
        return false;
    }
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
    {
        Ok(client) => client,
        Err(_) => return false,
    };
    let request = with_dir_headers(
        client.post(format!("{dir_url}/v2/users/{user_id}/email/verification")),
        dir_token,
        service.config.directory_external_domain.as_deref(),
    )
    .json(&serde_json::json!({}));
    match request.send().await {
        Ok(response) if response.status().is_success() => true,
        Ok(response) => {
            tracing::warn!(
                "signup verification resend returned {} for attempt {}",
                response.status(),
                attempt.id
            );
            false
        }
        Err(_) => {
            tracing::warn!("signup verification resend transport error for attempt {}", attempt.id);
            false
        }
    }
}

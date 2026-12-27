//! Directory identity stage for resumable signup (#4230).
//!
//! Network calls run outside SQL transactions. A retry reconciles by looking
//! up the email before importing. Only explicit start-over removes a newly
//! imported identity. A failed session probe does not prove the import failed.

use crate::api::{directory_url_allows_password, signup_email_verified};
use crate::SaasService;
use std::sync::OnceLock;
use tokio::sync::Semaphore;

use super::model::VerificationState;
use super::rules::directory_user_id_is_safe;
use super::store::{mark_directory_identity_owned, AttemptRow};

const DIRECTORY_PROVISIONING_SLOTS: usize = 8;

fn directory_provisioning_slots() -> &'static Semaphore {
    static SLOTS: OnceLock<Semaphore> = OnceLock::new();
    SLOTS.get_or_init(|| Semaphore::new(DIRECTORY_PROVISIONING_SLOTS))
}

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

fn password_probe_request(
    client: &reqwest::Client,
    dir_url: &str,
    token: &str,
    external_domain: Option<&str>,
    email: &str,
    password: &str,
) -> reqwest::RequestBuilder {
    with_dir_headers(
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
}

/// Creates or reconciles the directory identity. A retry after a lost
/// response finds the existing user by email before importing. Keep a new
/// identity bound to its attempt even if the session endpoint is unavailable.
pub(crate) async fn provision_directory_identity(
    service: &SaasService,
    attempt: &AttemptRow,
    password: Option<&str>,
) -> DirectoryStageOutcome {
    let acquired = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        directory_provisioning_slots().acquire(),
    )
    .await;
    let permit = match acquired {
        Ok(Ok(permit)) => permit,
        _ => {
            tracing::warn!(
                "signup directory provisioning busy; deferring attempt {}",
                attempt.id
            );
            return DirectoryStageOutcome::Failed {
                code: "directory_busy",
                verification: VerificationState::Unknown,
            };
        }
    };
    let outcome = provision_directory_identity_inner(service, attempt, password).await;
    drop(permit);
    outcome
}

async fn provision_directory_identity_inner(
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

    if created_here {
        let recorded = service.pool().get().ok().is_some_and(|mut conn| {
            mark_directory_identity_owned(&mut conn, attempt.id, &user_id).is_ok()
        });
        if !recorded {
            tracing::warn!("signup: identity ownership unavailable for attempt {}", attempt.id);
            return DirectoryStageOutcome::Failed {
                code: "identity_lookup_required",
                verification: VerificationState::Unknown,
            };
        }
    }

    if let Some(password) = password.map(str::trim).filter(|p| !p.is_empty()) {
        // ImportHumanUser already stores the supplied password. Zitadel keeps
        // the new identity in INITIAL state, where SetHumanPassword returns
        // FailedPrecondition. Probe the imported credential directly and never
        // issue the redundant password mutation.
        let probe = password_probe_request(
            &client,
            dir_url,
            dir_token,
            external,
            &attempt.email,
            password,
        )
        .send()
        .await;
        if !matches!(probe, Ok(response) if response.status().is_success()) {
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

    DirectoryStageOutcome::Provisioned {
        user_id,
        verified: verified_email
            .as_deref()
            .is_some_and(|email| signup_email_verified(Some(email), &attempt.email)),
    }
}

#[cfg(test)]
#[test]
fn initial_identity_uses_a_session_check_instead_of_a_password_mutation() {
    let request = password_probe_request(
        &reqwest::Client::new(),
        "https://directory.invalid",
        "fixture",
        None,
        "signup@example.invalid",
        "synthetic",
    )
    .build()
    .expect("valid probe");
    assert_eq!(request.method(), reqwest::Method::POST);
    assert_eq!(request.url().path(), "/v2/sessions");
    let body: serde_json::Value = serde_json::from_slice(
        request.body().and_then(reqwest::Body::as_bytes).expect("JSON body"),
    )
    .expect("valid JSON");
    assert_eq!(body["checks"]["user"]["loginName"], "signup@example.invalid");
    assert_eq!(body["checks"]["password"]["password"], "synthetic");
}

/// Best-effort cleanup of a directory identity when an unverified signup is
/// explicitly abandoned via start-over or expires. Returns `true` when the
/// identity is gone (including when no directory is configured or the
/// directory already reports 404).
pub(crate) async fn delete_directory_identity(service: &SaasService, user_id: &str) -> bool {
    let (Some(dir_url), Some(dir_token)) = (
        service.config.directory_api_url.as_deref(),
        service.config.directory_service_token.as_deref(),
    ) else {
        return true;
    };
    if !directory_user_id_is_safe(user_id)
        || !directory_url_allows_password(dir_url, service.config.directory_allow_insecure_http)
    {
        tracing::warn!("signup identity cleanup skipped for unsafe target");
        return false;
    }
    let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
    else {
        return false;
    };
    let request = with_dir_headers(
        client.delete(format!("{dir_url}/management/v1/users/{user_id}")),
        dir_token,
        service.config.directory_external_domain.as_deref(),
    );
    match request.send().await {
        Ok(response) if response.status().is_success() => true,
        Ok(response) if response.status() == reqwest::StatusCode::NOT_FOUND => true,
        Ok(response) => {
            tracing::warn!(
                "signup directory identity cleanup returned {}",
                response.status()
            );
            false
        }
        Err(error) => {
            tracing::warn!("signup directory identity cleanup transport error: {error}");
            false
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

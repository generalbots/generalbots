//! Offline tests of the request budget and limiter (#3252 follow-up): one
//! shared deadline across the structured attempt, the plain fallback and the
//! repair retry, the per-user allowance, and the 60 s timeout budget the
//! refusal reports.

use std::time::{Duration, Instant};

use axum::http::StatusCode;

use super::budget::REQUEST_TIMEOUT;
use super::engine::suggest;
use super::errors::AiSuggestError;
use super::test_support::{
    fresh_cache, fresh_limiter, fresh_shapes, prompt_context, valid_answer, DelayedProvider,
    FakeProvider, SlowProvider,
};

#[tokio::test]
async fn the_limiter_refuses_the_call_after_the_allowance() {
    let existing = super::context::ExistingGoals::default();
    let context = prompt_context("reduce first response time", "q4-2026", &existing);
    let answer = valid_answer("Cut the support first response time");
    let provider = FakeProvider::new(vec![answer.as_str(), answer.as_str()]);
    let cache = fresh_cache();
    let limiter = fresh_limiter(2);
    let shapes = fresh_shapes();
    let user = uuid::Uuid::from_u128(6);
    let now = Instant::now();

    for attempt in 0..2 {
        let allowed = suggest(
            &provider,
            &cache,
            &limiter,
            &shapes,
            user,
            &context,
            Duration::from_millis(500),
            3,
            now,
        )
        .await;
        assert!(
            allowed.is_ok(),
            "allowed call {attempt} must succeed, got {:?}",
            allowed.err().map(|error| error.log_line())
        );
    }

    let error = match suggest(
        &provider,
        &cache,
        &limiter,
        &shapes,
        user,
        &context,
        Duration::from_millis(500),
        3,
        now,
    )
    .await
    {
        Ok(_) => panic!("the third call must be refused"),
        Err(error) => error,
    };
    assert_eq!(error.code(), super::errors::CODE_RATE_LIMITED);
    assert_eq!(error.status(), StatusCode::TOO_MANY_REQUESTS);
    match error {
        AiSuggestError::RateLimited {
            retry_after_seconds,
        } => assert!(retry_after_seconds >= 1),
        other => panic!("unexpected refusal {}", other.log_line()),
    }
    assert_eq!(
        provider.calls(),
        1,
        "the refused call must not spend a call"
    );
}

#[tokio::test]
async fn a_provider_that_never_answers_is_a_typed_timeout() {
    let existing = super::context::ExistingGoals::default();
    let context = prompt_context("reduce first response time", "q4-2026", &existing);
    let error = match suggest(
        &SlowProvider,
        &fresh_cache(),
        &fresh_limiter(5),
        &fresh_shapes(),
        uuid::Uuid::from_u128(7),
        &context,
        Duration::from_millis(20),
        3,
        Instant::now(),
    )
    .await
    {
        Ok(_) => panic!("a slow provider must not succeed"),
        Err(error) => error,
    };
    assert_eq!(error.code(), super::errors::CODE_TIMEOUT);
    assert_eq!(error.status(), StatusCode::GATEWAY_TIMEOUT);
}

#[tokio::test]
async fn a_slow_first_call_leaves_less_budget_for_the_retry() {
    // Two 200 ms calls do not fit a 300 ms shared budget: the first shape burns
    // most of it, so the fallback runs out instead of getting a fresh 300 ms.
    let existing = super::context::ExistingGoals::default();
    let context = prompt_context("reduce first response time", "q4-2026", &existing);
    let answer = valid_answer("Cut the support first response time");
    let provider = DelayedProvider::new(
        Duration::from_millis(200),
        Duration::from_millis(200),
        answer.as_str(),
    );

    let error = match suggest(
        &provider,
        &fresh_cache(),
        &fresh_limiter(5),
        &fresh_shapes(),
        uuid::Uuid::from_u128(10),
        &context,
        Duration::from_millis(300),
        3,
        Instant::now(),
    )
    .await
    {
        Ok(_) => panic!("a shared budget of 300 ms cannot fit two 200 ms calls"),
        Err(error) => error,
    };

    assert_eq!(error.code(), super::errors::CODE_TIMEOUT);
    assert!(error.retryable());
}

#[test]
fn the_timeout_reports_the_real_sixty_second_budget() {
    assert_eq!(REQUEST_TIMEOUT, Duration::from_secs(60));
    let refusal = AiSuggestError::Timeout {
        seconds: REQUEST_TIMEOUT.as_secs(),
    };
    assert_eq!(refusal.code(), super::errors::CODE_TIMEOUT);
    assert!(refusal.retryable(), "ai_timeout stays retryable");
    assert_eq!(refusal.status(), StatusCode::GATEWAY_TIMEOUT);
    assert_eq!(refusal.body()["budget_seconds"], 60);
    assert!(refusal.log_line().contains("budget=60s"));
}

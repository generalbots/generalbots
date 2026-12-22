use super::*;

#[tokio::test]
async fn tracking_settings_apply_to_both_initial_and_rotated_sessions() -> Result<()> {
    for (ip, device) in [(false, false), (true, false), (false, true), (true, true)] {
        let config = SessionConfig {
            enable_ip_tracking: ip,
            enable_device_tracking: device,
            ..SessionConfig::default()
        };
        let manager = SessionManager::new(InMemorySessionStore::new(), config);
        let initial = manager
            .create_session(
                Uuid::new_v4(),
                Some("192.0.2.1".into()),
                Some("fixture-agent"),
                false,
            )
            .await?;
        let rotated = manager
            .regenerate_session(&initial.id, Some("192.0.2.2".into()), Some("fixture-agent"))
            .await?
            .ok_or_else(|| anyhow!("session was not rotated"))?;
        for session in [initial, rotated] {
            assert_eq!(session.ip_address.is_some(), ip);
            assert_eq!(session.device_info.is_some(), device);
        }
    }
    Ok(())
}

#[test]
fn device_diagnostics_omit_user_agent_and_fingerprint() {
    let device =
        DeviceInfo::from_user_agent("fixture-agent").with_fingerprint("fixture-hash".into());
    let diagnostic = format!("{device:?}");
    assert!(!diagnostic.contains("fixture"));
    assert!(diagnostic.contains("has_fingerprint"));
}

#[test]
fn invalid_session_ids_clear_the_cookie_instead_of_adding_attributes() {
    let config = SessionConfig::default();
    let mut session = Session::new(Uuid::new_v4(), &config);
    let manager = SessionManager::new(InMemorySessionStore::new(), config);
    for value in [
        "",
        "sample; Domain=example.invalid",
        "one,two",
        "sample\r\nother",
    ] {
        session.id = value.into();
        assert_eq!(
            manager.build_cookie(&session),
            manager.build_logout_cookie()
        );
    }
}

#[tokio::test]
async fn invalid_cookie_name_rejects_creation_before_storage() {
    let config = SessionConfig {
        cookie_name: "bad;name".into(),
        ..SessionConfig::default()
    };
    let store = InMemorySessionStore::new();
    let manager = SessionManager::new(store.clone(), config);
    assert!(manager
        .create_session(Uuid::new_v4(), None, None, false)
        .await
        .is_err());
    assert!(store.sessions.read().await.is_empty());
    assert!(manager.build_logout_cookie().is_empty());
}

#[test]
fn remember_me_cookie_is_http_only_and_limited_to_one_day() {
    let config = SessionConfig {
        idle_timeout_minutes: 3 * 24 * 60,
        cookie_http_only: false,
        ..SessionConfig::default()
    };
    let mut session = Session::new(Uuid::new_v4(), &config).with_remember_me(true);
    let manager = SessionManager::new(InMemorySessionStore::new(), config);
    let cookie = manager.build_cookie(&session);
    assert!(cookie.contains("; Max-Age=86400;"));
    assert!(cookie.contains("; HttpOnly;"));
    session.revoke();
    assert_eq!(
        manager.build_cookie(&session),
        manager.build_logout_cookie()
    );
    assert!(!manager.build_cookie(&session).contains(&session.id));
}

#[test]
fn cookie_creation_and_deletion_share_transport_and_scope_attributes() {
    for (name, same_site, secure) in [
        ("gb_session", SameSite::Lax, false),
        ("gb_session", SameSite::None, true),
        ("__Host-session", SameSite::Strict, true),
        ("__Secure-session", SameSite::Lax, true),
    ] {
        let config = SessionConfig {
            cookie_name: name.into(),
            cookie_secure: false,
            cookie_same_site: same_site,
            ..SessionConfig::default()
        };
        let session = Session::new(Uuid::new_v4(), &config);
        let manager = SessionManager::new(InMemorySessionStore::new(), config);
        for cookie in [
            manager.build_cookie(&session),
            manager.build_logout_cookie(),
        ] {
            assert!(cookie.starts_with(&format!("{name}=")));
            assert_eq!(cookie.contains("; Secure"), secure);
            assert!(cookie.contains("; Path=/;"));
            assert!(cookie.contains("; HttpOnly;"));
            assert!(cookie.ends_with(same_site.as_str()));
        }
        assert!(manager.build_logout_cookie().contains("; Max-Age=0;"));
    }
}

#[test]
fn touch_never_revives_a_terminal_session_or_exceeds_absolute_expiry() {
    let mut session = Session::new(Uuid::new_v4(), &SessionConfig::default());
    assert!(session.is_expired_at(session.expires_at));
    session.touch(60 * 48);
    assert_eq!(session.expires_at, session.absolute_expires_at);
    assert!(session.is_expired_at(session.absolute_expires_at));
    let access = session.last_accessed_at;
    session.expires_at = session.created_at;
    session.touch(30);
    assert_eq!(session.last_accessed_at, access);
    assert!(session.is_expired());
    session.expires_at = session.absolute_expires_at;
    session.revoke();
    session.touch(15);
    assert_eq!(session.last_accessed_at, access);
    assert_eq!(session.expires_at, session.absolute_expires_at);
}

#[tokio::test]
async fn invalid_session_configuration_cannot_evict_existing_sessions() -> Result<()> {
    let owner = Uuid::new_v4();
    let store = InMemorySessionStore::new();
    let existing = Session::new(owner, &SessionConfig::default());
    store.create(existing.clone()).await?;
    for (idle, absolute, max) in [
        (30, 24, 0),
        (i64::MAX, 24, 1),
        (30, i64::MAX, 1),
        (0, 24, 1),
    ] {
        let config = SessionConfig {
            idle_timeout_minutes: idle,
            absolute_timeout_hours: absolute,
            max_concurrent_sessions: max,
            ..SessionConfig::default()
        };
        let manager = SessionManager::new(store.clone(), config);
        assert!(manager
            .create_session(owner, None, None, true)
            .await
            .is_err());
        assert!(manager.validate_session(&existing.id).await?.is_some());
    }
    assert_eq!(store.get_user_sessions(owner).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn stale_touches_cannot_undo_revocation_invalidation_or_deletion() -> Result<()> {
    let store = InMemorySessionStore::new();
    for status in [
        SessionStatus::Revoked,
        SessionStatus::Invalidated,
        SessionStatus::Expired,
    ] {
        let mut stale = Session::new(Uuid::new_v4(), &SessionConfig::default());
        store.create(stale.clone()).await?;
        let mut terminal = stale.clone();
        terminal.status = status.clone();
        store.update(&terminal).await?;
        stale.touch(30);
        assert!(store.update(&stale).await.is_err());
        assert!(store.create(stale.clone()).await.is_err());
        assert_eq!(store.get(&stale.id).await?.map(|s| s.status), Some(status));
        store.delete(&stale.id).await?;
        assert!(store.update(&stale).await.is_err());
        assert!(store.get(&stale.id).await?.is_none());
    }
    Ok(())
}

#[test]
fn session_updates_preserve_owner_and_absolute_deadline() {
    let original = Session::new(Uuid::new_v4(), &SessionConfig::default());
    let mut update = original.clone();
    update.user_id = Uuid::new_v4();
    assert!(original.check_update(&update).is_err());
    update = original.clone();
    update.absolute_expires_at += Duration::seconds(1);
    assert!(original.check_update(&update).is_err());
    update = original.clone();
    update.last_accessed_at -= Duration::seconds(1);
    assert!(original.check_update(&update).is_err());
    update.revoke();
    assert!(original.check_update(&update).is_ok());
}

#[tokio::test]
async fn regeneration_consumes_the_source_once_without_extending_its_lifetime() -> Result<()> {
    let config = SessionConfig::default();
    let store = InMemorySessionStore::new();
    let manager = SessionManager::new(store.clone(), config.clone());
    let original = Session::new(Uuid::new_v4(), &config)
        .with_metadata("regenerated_from".into(), "older-cookie".into())
        .with_metadata("locale".into(), "en".into());
    store.create(original.clone()).await?;
    let (a, b) = tokio::join!(
        manager.regenerate_session(&original.id, None, None),
        manager.regenerate_session(&original.id, None, None)
    );
    let (a, b) = (a?, b?);
    assert_ne!(a.is_some(), b.is_some());
    let next = a.or(b).ok_or_else(|| anyhow!("missing replacement"))?;
    assert_eq!(next.absolute_expires_at, original.absolute_expires_at);
    assert!(store.get(&original.id).await?.is_none());
    assert!(!next.metadata.contains_key("regenerated_from"));
    assert_eq!(next.metadata.get("locale").map(String::as_str), Some("en"));
    assert_eq!(manager.get_user_sessions(original.user_id).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn replacement_is_refused_after_revocation_or_on_owner_change() -> Result<()> {
    let store = InMemorySessionStore::new();
    let mut original = Session::new(Uuid::new_v4(), &SessionConfig::default());
    store.create(original.clone()).await?;
    let mut next = original.clone();
    next.id = generate_session_id(32);
    next.user_id = Uuid::new_v4();
    assert!(!store.replace_active(&original.id, next.clone()).await?);
    next.user_id = original.user_id;
    original.revoke();
    store.update(&original).await?;
    assert!(!store.replace_active(&original.id, next.clone()).await?);
    assert!(store.get(&next.id).await?.is_none());
    Ok(())
}

#[tokio::test]
async fn shared_managers_enforce_one_limit_and_never_evict_another_owner() -> Result<()> {
    let store = InMemorySessionStore::new();
    let config = SessionConfig {
        max_concurrent_sessions: 1,
        ..SessionConfig::default()
    };
    let first = SessionManager::new(store.clone(), config.clone());
    let second = SessionManager::new(store.clone(), config);
    let owner = Uuid::new_v4();
    let other = first
        .create_session(Uuid::new_v4(), None, None, false)
        .await?;
    let (a, b) = tokio::join!(
        first.create_session(owner, None, None, false),
        second.create_session(owner, None, None, false)
    );
    let (a, b) = (a?, b?);
    let live = store.get_user_sessions(owner).await?;
    assert_eq!(live.len(), 1);
    assert!(live[0].id == a.id || live[0].id == b.id);
    assert!(store.get(&other.id).await?.is_some());
    assert!(store.create_with_limit(live[0].clone(), 1).await.is_err());
    assert!(store.get(&live[0].id).await?.is_some());
    Ok(())
}

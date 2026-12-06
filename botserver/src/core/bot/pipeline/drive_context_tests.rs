use super::*;

fn doc(relative: &str) -> IndexedDoc {
    IndexedDoc {
        key: format!("bucket/{relative}"),
        relative: relative.to_string(),
    }
}

#[test]
fn an_attached_file_is_not_added_again_from_drive() {
    let parsed = serde_json::json!({"files": [{"name": "texto-colado.txt"}]});
    let attached = attached_names(&parsed);
    assert_eq!(attached, vec!["texto-colado.txt".to_string()]);
    let docs = vec![doc("inbox/texto-colado.txt"), doc("notas/texto-antigo.txt")];
    let words = keywords("resuma o texto-colado.txt");
    let ranked = rank(&docs, &words, &attached);
    assert!(ranked
        .iter()
        .all(|d| d.relative != "inbox/texto-colado.txt"));
    assert!(ranked
        .iter()
        .any(|d| d.relative == "notas/texto-antigo.txt"));
}

#[test]
fn without_attachments_every_match_counts() {
    let attached = attached_names(&serde_json::json!({"text": "oi"}));
    assert!(attached.is_empty());
    let ranked = rank(
        &[doc("inbox/relatorio.txt")],
        &keywords("relatorio"),
        &attached,
    );
    assert_eq!(ranked.len(), 1);
}

const ALICE: &str = "0b7c2a9e-1111-4222-8333-944455556666";
const BOB: &str = "1c8d3baf-2222-4333-8444-a55556666777";

fn user(raw: &str) -> Uuid {
    Uuid::parse_str(raw).unwrap_or_default()
}

/// The bot's Drive prefix, as the standalone layout resolves it.
const BOT_PREFIX: &str = "beiner.gbdrive/";

fn scope_for(raw: &str) -> artifact_scope::KeyScope<'static> {
    artifact_scope::KeyScope {
        bot_prefix: BOT_PREFIX,
        user_prefix: None,
        user_id: user(raw),
    }
}

fn keyed(relative: &str) -> IndexedDoc {
    IndexedDoc {
        key: format!("{BOT_PREFIX}{relative}"),
        relative: relative.to_string(),
    }
}

/// One listing as the cache holds it (bot-wide, unfiltered) — every user's
/// artifact and the shared knowledge tree together.
fn cached_listing() -> Vec<IndexedDoc> {
    vec![
        keyed(&format!(
            "{}segredo/planilha.md",
            artifact_scope::person_prefix(user(ALICE))
        )),
        keyed(&format!(
            "{}nota/x.md",
            artifact_scope::person_prefix(user(BOB))
        )),
        keyed("conversations/shared/releases/notas.md"),
        keyed("inbox/politica.md"),
        keyed("conversations/Relatorio-antigo/planilha.md"),
    ]
}

/// #3278 — a private conversation artifact of user A never reaches user B.
#[test]
fn a_private_artifact_does_not_ground_another_user() {
    let alice = admitted(&cached_listing(), &scope_for(ALICE));
    let bob = admitted(&cached_listing(), &scope_for(BOB));
    assert!(alice
        .iter()
        .any(|doc| doc.relative.ends_with("segredo/planilha.md")));
    assert!(!bob
        .iter()
        .any(|doc| doc.relative.ends_with("segredo/planilha.md")));
    assert!(!alice.iter().any(|doc| doc.relative.ends_with("nota/x.md")));
    assert!(bob.iter().any(|doc| doc.relative.ends_with("nota/x.md")));
}

/// The same filter runs on a warm cache and on a cold one: the second pass
/// over an already-filtered list adds nothing back.
#[test]
fn a_warm_cache_does_not_widen_grounding() {
    let cold = admitted(&cached_listing(), &scope_for(BOB));
    let warm = admitted(
        &admitted(&cached_listing(), &scope_for(BOB)),
        &scope_for(BOB),
    );
    let names = |docs: &[IndexedDoc]| {
        docs.iter()
            .map(|doc| doc.relative.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&cold), names(&warm));
    assert!(!names(&warm)
        .iter()
        .any(|name| name.ends_with("segredo/planilha.md")));
}

/// Shared content keeps grounding: the bot's tree and the explicit shared
/// conversation scope are for every member.
#[test]
fn bot_and_shared_content_still_grounds() {
    for caller in [ALICE, BOB] {
        let names: Vec<String> = admitted(&cached_listing(), &scope_for(caller))
            .into_iter()
            .map(|doc| doc.relative)
            .collect();
        assert!(names.iter().any(|name| name == "inbox/politica.md"));
        assert!(names
            .iter()
            .any(|name| name == "conversations/shared/releases/notas.md"));
        // Legacy output has no verifiable owner: hidden for everybody.
        assert!(!names
            .iter()
            .any(|name| name == "conversations/Relatorio-antigo/planilha.md"));
    }
}

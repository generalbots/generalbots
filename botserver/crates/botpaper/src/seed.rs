//! Deterministic, idempotent sample documents for the dedicated sample tenant.
//!
//! Seeding is scoped by the caller-supplied tenant, branch and owner ids. All
//! document ids are derived from a stable hash of `{tenant}:{branch}:{key}`, so
//! two branches never share ids and rerunning the same scope writes the same
//! objects once. Existing objects are never overwritten, which keeps user edits
//! after the first seed intact. No network calls, PII, secrets or paid models
//! are involved: only Drive objects under `users/{owner}/papers/` are written.

use crate::history;
use crate::state::{PaperState, S3GetFn, S3PutFn};
use crate::doc_meta::{safe_document_id, safe_named_folder};
use crate::storage::get_user_papers_path;
use chrono::{TimeZone, Utc};
use std::sync::Arc;

pub const PAPER_SEED_MODULE: &str = "paper";

#[derive(Debug, Clone)]
pub struct PaperSeedScope<'a> {
    pub tenant_id: &'a str,
    pub branch_id: &'a str,
    pub owner_id: &'a str,
    pub locale: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaperSeedSummary {
    pub documents: usize,
    pub named_documents: usize,
    pub versions: usize,
    pub created: usize,
}

struct FixtureCopy {
    welcome_title: &'static str,
    brief_title: &'static str,
    meeting_title: &'static str,
    welcome_intro: &'static str,
    point_one: &'static str,
    point_two: &'static str,
    point_three: &'static str,
    tip: &'static str,
    brief_intro: &'static str,
    meeting_intro: &'static str,
    version_one: &'static str,
    version_two: &'static str,
}

fn fixture_copy(locale: &str) -> FixtureCopy {
    let lang = locale.split(['-', '_']).next().unwrap_or("en");
    match lang {
        "pt" => FixtureCopy {
            welcome_title: "Boas-vindas ao Paper",
            brief_title: "Resumo do projeto",
            meeting_title: "Notas da reunião de exemplo",
            welcome_intro: "Este documento de exemplo mostra como o Paper organiza notas com formatação e histórico de versões.",
            point_one: "Use a barra de ferramentas para negrito, listas e títulos.",
            point_two: "Selecione um trecho e abra o assistente de IA para melhorar ou expandir.",
            point_three: "Salve com Ctrl+S e consulte as versões em Histórico.",
            tip: "Tudo aqui é dado de demonstração e pertence apenas a este tenant de exemplo.",
            brief_intro: "Resumo fictício para validar criação, busca e exportação de documentos.",
            meeting_intro: "Pauta de exemplo: revisar o cronograma e registrar próximos passos.",
            version_one: "Primeiro rascunho do documento de boas-vindas.",
            version_two: "Segundo rascunho com a seção de dicas adicionada.",
        },
        "es" => FixtureCopy {
            welcome_title: "Bienvenido a Paper",
            brief_title: "Resumen del proyecto",
            meeting_title: "Notas de reunión de ejemplo",
            welcome_intro: "Este documento de ejemplo muestra cómo Paper organiza notas con formato e historial de versiones.",
            point_one: "Usa la barra de herramientas para negrita, listas y encabezados.",
            point_two: "Selecciona un texto y abre el asistente de IA para mejorar o ampliar.",
            point_three: "Guarda con Ctrl+S y consulta las versiones en Historial.",
            tip: "Todo aquí es dato de demostración y pertenece solo a este tenant de ejemplo.",
            brief_intro: "Resumen ficticio para validar creación, búsqueda y exportación de documentos.",
            meeting_intro: "Agenda de ejemplo: revisar el cronograma y registrar próximos pasos.",
            version_one: "Primer borrador del documento de bienvenida.",
            version_two: "Segundo borrador con la sección de consejos añadida.",
        },
        "fr" => FixtureCopy {
            welcome_title: "Bienvenue dans Paper",
            brief_title: "Résumé du projet",
            meeting_title: "Notes de réunion d’exemple",
            welcome_intro: "Ce document d’exemple montre comment Paper organise des notes mises en forme avec un historique des versions.",
            point_one: "Utilisez la barre d’outils pour le gras, les listes et les titres.",
            point_two: "Sélectionnez un texte puis ouvrez l’assistant IA pour l’améliorer ou l’étoffer.",
            point_three: "Enregistrez avec Ctrl+S et consultez les versions dans Historique.",
            tip: "Tout ceci est une donnée de démonstration réservée à ce locataire d’exemple.",
            brief_intro: "Résumé fictif pour valider la création, la recherche et l’export des documents.",
            meeting_intro: "Ordre du jour d’exemple : revoir le planning et noter les prochaines étapes.",
            version_one: "Première ébauche du document de bienvenue.",
            version_two: "Deuxième ébauche avec la section des conseils ajoutée.",
        },
        "de" => FixtureCopy {
            welcome_title: "Willkommen in Paper",
            brief_title: "Projektübersicht",
            meeting_title: "Beispiel-Meetingnotizen",
            welcome_intro: "Dieses Beispieldokument zeigt, wie Paper formatierte Notizen mit Versionsverlauf organisiert.",
            point_one: "Nutze die Symbolleiste für Fett, Listen und Überschriften.",
            point_two: "Markiere Text und öffne den KI-Assistenten zum Verbessern oder Erweitern.",
            point_three: "Mit Strg+S speichern und Versionen im Verlauf ansehen.",
            tip: "Alles hier ist Demo-Daten und gehört nur zu diesem Beispiel-Mandanten.",
            brief_intro: "Fiktive Übersicht zur Prüfung von Erstellen, Suche und Export von Dokumenten.",
            meeting_intro: "Beispielagenda: Zeitplan prüfen und nächste Schritte festhalten.",
            version_one: "Erster Entwurf des Willkommensdokuments.",
            version_two: "Zweiter Entwurf mit ergänztem Tipps-Abschnitt.",
        },
        "it" => FixtureCopy {
            welcome_title: "Benvenuto in Paper",
            brief_title: "Riepilogo del progetto",
            meeting_title: "Note di riunione di esempio",
            welcome_intro: "Questo documento di esempio mostra come Paper organizza note formattate con cronologia delle versioni.",
            point_one: "Usa la barra degli strumenti per grassetto, elenchi e titoli.",
            point_two: "Seleziona un testo e apri l’assistente IA per migliorarlo o ampliarlo.",
            point_three: "Salva con Ctrl+S e consulta le versioni in Cronologia.",
            tip: "Tutto qui è dato dimostrativo e appartiene solo a questo tenant di esempio.",
            brief_intro: "Riepilogo fittizio per verificare creazione, ricerca ed esportazione dei documenti.",
            meeting_intro: "Ordine del giorno di esempio: rivedere la pianificazione e annotare i prossimi passi.",
            version_one: "Prima bozza del documento di benvenuto.",
            version_two: "Seconda bozza con la sezione dei suggerimenti aggiunta.",
        },
        "ru" => FixtureCopy {
            welcome_title: "Добро пожаловать в Paper",
            brief_title: "Обзор проекта",
            meeting_title: "Пример заметок встречи",
            welcome_intro: "Этот пример документа показывает, как Paper организует форматированные заметки с историей версий.",
            point_one: "Используйте панель инструментов для жирного текста, списков и заголовков.",
            point_two: "Выделите текст и откройте ИИ-помощник для улучшения или расширения.",
            point_three: "Сохраните через Ctrl+S и откройте версии в разделе История.",
            tip: "Всё здесь — демонстрационные данные только для этого примерного тенанта.",
            brief_intro: "Вымышленный обзор для проверки создания, поиска и экспорта документов.",
            meeting_intro: "Пример повестки: проверить график и записать следующие шаги.",
            version_one: "Первый черновик приветственного документа.",
            version_two: "Второй черновик с добавленным разделом советов.",
        },
        "ja" => FixtureCopy {
            welcome_title: "Paper へようこそ",
            brief_title: "プロジェクト概要",
            meeting_title: "サンプル会議メモ",
            welcome_intro: "このサンプル文書は、Paper が書式付きメモと版履歴を整理する方法を示します。",
            point_one: "ツールバーで太字、リスト、見出しを設定できます。",
            point_two: "テキストを選択して AI アシスタントを開き、改善や拡張を行えます。",
            point_three: "Ctrl+S で保存し、履歴から過去の版を確認できます。",
            tip: "ここにある内容はデモ用データで、このサンプルテナント専用です。",
            brief_intro: "文書の作成、検索、エクスポートを確認するための架空の概要です。",
            meeting_intro: "サンプル議題: スケジュールを確認し、次の手順を記録します。",
            version_one: "歓迎文書の最初の下書き。",
            version_two: "ヒントの節を追加した2番目の下書き。",
        },
        "ko" => FixtureCopy {
            welcome_title: "Paper에 오신 것을 환영합니다",
            brief_title: "프로젝트 개요",
            meeting_title: "샘플 회의 노트",
            welcome_intro: "이 샘플 문서는 Paper가 서식 있는 노트와 버전 기록을 정리하는 방법을 보여 줍니다.",
            point_one: "도구 모음에서 굵게, 목록, 제목을 적용할 수 있습니다.",
            point_two: "텍스트를 선택하고 AI 도우미를 열어 개선하거나 확장하세요.",
            point_three: "Ctrl+S로 저장하고 기록에서 이전 버전을 확인하세요.",
            tip: "여기의 모든 내용은 데모 데이터이며 이 샘플 테넌트 전용입니다.",
            brief_intro: "문서 생성, 검색, 내보내기를 확인하기 위한 가상 개요입니다.",
            meeting_intro: "샘플 안건: 일정을 검토하고 다음 단계를 기록합니다.",
            version_one: "환영 문서의 첫 번째 초안.",
            version_two: "팁 섹션을 추가한 두 번째 초안.",
        },
        "zh" => FixtureCopy {
            welcome_title: "欢迎使用 Paper",
            brief_title: "项目概览",
            meeting_title: "示例会议记录",
            welcome_intro: "这份示例文档展示 Paper 如何组织带格式的笔记并保存版本历史。",
            point_one: "使用工具栏设置粗体、列表和标题。",
            point_two: "选中文本并打开 AI 助手进行改进或扩写。",
            point_three: "按 Ctrl+S 保存，并在历史记录中查看版本。",
            tip: "此处所有内容均为演示数据，仅属于这个示例租户。",
            brief_intro: "用于验证文档创建、搜索和导出的虚构概览。",
            meeting_intro: "示例议程：检查进度并记录下一步。",
            version_one: "欢迎文档的初稿。",
            version_two: "添加提示章节后的第二稿。",
        },
        _ => FixtureCopy {
            welcome_title: "Welcome to Paper",
            brief_title: "Project brief",
            meeting_title: "Sample meeting notes",
            welcome_intro: "This sample document shows how Paper organizes formatted notes with version history.",
            point_one: "Use the toolbar for bold text, lists and headings.",
            point_two: "Select text and open the AI assistant to improve or expand it.",
            point_three: "Save with Ctrl+S and review versions in History.",
            tip: "Everything here is demo data scoped to this sample tenant only.",
            brief_intro: "Fictional brief used to validate creating, searching and exporting documents.",
            meeting_intro: "Sample agenda: review the timeline and record next steps.",
            version_one: "First draft of the welcome document.",
            version_two: "Second draft with the tips section added.",
        },
    }
}

fn scope_hash(scope: &PaperSeedScope<'_>, key: &str) -> String {
    let material = format!(
        "{}:{}:{}:{}",
        scope.tenant_id, scope.branch_id, scope.owner_id, key
    );
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in material.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:016x}", hash)
}

fn fixture_id(scope: &PaperSeedScope<'_>, key: &str) -> String {
    format!("paper-{}-{}", &scope_hash(scope, key)[..12], key)
}

fn welcome_body(copy: &FixtureCopy) -> String {
    format!(
        "## {}\n\n{}\n\n- **{}**\n- **{}**\n- **{}**\n\n> {}\n",
        copy.welcome_title,
        copy.welcome_intro,
        copy.point_one,
        copy.point_two,
        copy.point_three,
        copy.tip
    )
}

fn brief_body(copy: &FixtureCopy) -> String {
    format!(
        "## {}\n\n{}\n\n### {}\n\n- {}\n- {}\n\n```\n// sample code block\n```\n",
        copy.brief_title,
        copy.brief_intro,
        copy.welcome_title,
        copy.point_one,
        copy.point_three
    )
}

fn meeting_body(copy: &FixtureCopy) -> String {
    format!(
        "## {}\n\n{}\n\n- [ ] {}\n- [ ] {}\n",
        copy.meeting_title,
        copy.meeting_intro,
        copy.point_two,
        copy.point_three
    )
}

fn metadata_json(id: &str, title: &str, content: &str, storage_type: &str, stamp: &str) -> String {
    serde_json::json!({
        "id": id,
        "title": title,
        "created_at": stamp,
        "updated_at": stamp,
        "word_count": content.split_whitespace().count(),
        "storage_type": storage_type,
    })
    .to_string()
}

async fn put_if_absent(
    bucket: &str,
    path: &str,
    bytes: Vec<u8>,
    content_type: &str,
    s3_get: &S3GetFn,
    s3_put: &S3PutFn,
) -> Result<bool, String> {
    if s3_get(bucket, path).await.is_ok() {
        return Ok(false);
    }
    s3_put(bucket, path, bytes, Some(content_type))
        .await
        .map_err(|error| format!("seed {path}: {error}"))?;
    Ok(true)
}

/// Seeds the Paper sample documents into `bucket` for `scope.owner_id`.
pub async fn seed_paper_fixture(
    bucket: &str,
    scope: &PaperSeedScope<'_>,
    s3_get: &S3GetFn,
    s3_put: &S3PutFn,
) -> Result<PaperSeedSummary, String> {
    let owner = scope.owner_id.trim();
    let tenant = scope.tenant_id.trim();
    let branch = scope.branch_id.trim();
    if owner.is_empty() || tenant.is_empty() || branch.is_empty() {
        return Err("paper seed requires tenant, branch and owner ids".to_string());
    }
    let base = get_user_papers_path(owner);
    let copy = fixture_copy(&scope.locale);
    let stamp = "2026-01-15T09:00:00+00:00";
    let created = std::cell::Cell::new(0usize);

    let welcome_id = fixture_id(scope, "welcome");
    let brief_id = fixture_id(scope, "brief");
    let meeting_id = fixture_id(scope, "meeting");
    for (id, title, body) in [
        (&welcome_id, copy.welcome_title, welcome_body(&copy)),
        (&brief_id, copy.brief_title, brief_body(&copy)),
    ] {
        safe_document_id(id).ok_or_else(|| format!("invalid seed document id {id}"))?;
        let content_path = format!("{base}/current/{id}.md");
        let meta_path = format!("{base}/current/{id}.metadata.json");
        let meta = metadata_json(id, title, &body, "current", stamp);
        let inserted = put_if_absent(
            bucket,
            &content_path,
            body.into_bytes(),
            "text/markdown",
            s3_get,
            s3_put,
        )
        .await?;
        if inserted {
            created.set(created.get() + 1);
        }
        put_if_absent(
            bucket,
            &meta_path,
            meta.into_bytes(),
            "application/json",
            s3_get,
            s3_put,
        )
        .await?;
    }

    let base_folder = safe_named_folder(copy.meeting_title);
    let folder = format!("{base_folder}-{}", &scope_hash(scope, "meeting")[..6]);
    let named_doc = format!("{base}/named/{folder}/document.md");
    let named_meta = format!("{base}/named/{folder}/metadata.json");
    let meeting_content = meeting_body(&copy);
    let inserted = put_if_absent(
        bucket,
        &named_doc,
        meeting_content.clone().into_bytes(),
        "text/markdown",
        s3_get,
        s3_put,
    )
    .await?;
    if inserted {
        created.set(created.get() + 1);
    }
    let meta = metadata_json(&meeting_id, copy.meeting_title, &meeting_content, "named", stamp);
    put_if_absent(
        bucket,
        &named_meta,
        meta.into_bytes(),
        "application/json",
        s3_get,
        s3_put,
    )
    .await?;

    let saved_one = Utc.with_ymd_and_hms(2026, 1, 13, 9, 0, 0).single().unwrap_or_else(Utc::now);
    let saved_two = Utc.with_ymd_and_hms(2026, 1, 14, 14, 30, 0).single().unwrap_or_else(Utc::now);
    let draft_one = format!("## {}\n\n{}\n", copy.welcome_title, copy.version_one);
    let draft_two = format!(
        "## {}\n\n{}\n\n{}\n",
        copy.welcome_title,
        copy.welcome_intro,
        copy.version_two
    );
    let version_one = history::version_id(saved_one, copy.welcome_title, &draft_one);
    let version_two = history::version_id(saved_two, copy.welcome_title, &draft_two);
    let prefix = format!("{base}/history/{welcome_id}/");
    let v1_path = format!("{prefix}{version_one}.json");
    let v2_path = format!("{prefix}{version_two}.json");
    if s3_get(bucket, &v1_path).await.is_err() {
        (s3_put)(
            bucket,
            &v1_path,
            history::version_payload(&version_one, &welcome_id, copy.welcome_title, &draft_one, saved_one)
                .into_bytes(),
            Some("application/json"),
        )
        .await
        .map_err(|error| format!("seed version history: {error}"))?;
        created.set(created.get() + 1);
    }
    if s3_get(bucket, &v2_path).await.is_err() {
        (s3_put)(
            bucket,
            &v2_path,
            history::version_payload(&version_two, &welcome_id, copy.welcome_title, &draft_two, saved_two)
                .into_bytes(),
            Some("application/json"),
        )
        .await
        .map_err(|error| format!("seed version history: {error}"))?;
        created.set(created.get() + 1);
    }

    Ok(PaperSeedSummary {
        documents: 2,
        named_documents: 1,
        versions: 2,
        created: created.get(),
    })
}

/// Convenience wrapper for callers that already hold a [`PaperState`].
pub async fn seed_paper_fixture_for_state(
    state: &Arc<PaperState>,
    scope: &PaperSeedScope<'_>,
) -> Result<PaperSeedSummary, String> {
    seed_paper_fixture(
        &state.bucket_name,
        scope,
        &state.s3_get,
        &state.s3_put,
    )
    .await
}

#[cfg(test)]
#[path = "seed_tests.rs"]
mod seed_tests;

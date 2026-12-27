use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use diesel::{PgConnection, RunQueryDsl};
use uuid::Uuid;

use crate::db;
use crate::storage;
use crate::transcripts::{count_words, normalize_language};

/// Deterministic id for one fixture row of a branch. Rerunning the seed on the
/// same branch maps to the same ids, so `ON CONFLICT DO NOTHING` stays
/// idempotent.
pub fn deterministic_id(branch: Uuid, label: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("botminutes-sample:{branch}:{label}").as_bytes(),
    )
}

struct SampleTexts {
    meeting_title: &'static str,
    transcript: &'static str,
    document_title: &'static str,
    document_content: &'static str,
    action_one: &'static str,
    action_two: &'static str,
    template_title: &'static str,
    template_content: &'static str,
}

fn texts_for(locale: &str) -> SampleTexts {
    let base = locale.split('-').next().unwrap_or("en");
    match base {
        "pt" => SampleTexts {
            meeting_title: "Reunião semanal da equipe",
            transcript: "Alex Sample: Vamos revisar as prioridades da semana.\nBlair Sample: O relatório de vendas fica pronto na quarta-feira.\nAlex Sample: Ficou decidido publicar o guia de integração até sexta-feira.",
            document_title: "Ata da reunião semanal",
            document_content: "Resumo: revisão das prioridades da semana.\nDecisão: publicar o guia de integração até sexta-feira.\nAções: finalizar o relatório de vendas e revisar o guia.",
            action_one: "Finalizar o relatório de vendas",
            action_two: "Revisar o guia de integração",
            template_title: "Modelo de ata semanal",
            template_content: "Participantes\nDecisões\nAções com responsável e prazo\n",
        },
        "es" => SampleTexts {
            meeting_title: "Reunión semanal del equipo",
            transcript: "Alex Sample: Vamos a revisar las prioridades de la semana.\nBlair Sample: El informe de ventas estará listo el miércoles.\nAlex Sample: Se decidió publicar la guía de integración antes del viernes.",
            document_title: "Acta de la reunión semanal",
            document_content: "Resumen: revisión de las prioridades de la semana.\nDecisión: publicar la guía de integración antes del viernes.\nAcciones: completar el informe de ventas y revisar la guía.",
            action_one: "Completar el informe de ventas",
            action_two: "Revisar la guía de integración",
            template_title: "Plantilla de acta semanal",
            template_content: "Participantes\nDecisiones\nAcciones con responsable y fecha\n",
        },
        "fr" => SampleTexts {
            meeting_title: "Réunion hebdomadaire de l'équipe",
            transcript: "Alex Sample: Nous allons revoir les priorités de la semaine.\nBlair Sample: Le rapport commercial sera prêt mercredi.\nAlex Sample: Il a été décidé de publier le guide d'intégration avant vendredi.",
            document_title: "Compte rendu de la réunion hebdomadaire",
            document_content: "Résumé : revue des priorités de la semaine.\nDécision : publier le guide d'intégration avant vendredi.\nActions : finaliser le rapport commercial et relire le guide.",
            action_one: "Finaliser le rapport commercial",
            action_two: "Relire le guide d'intégration",
            template_title: "Modèle de compte rendu hebdomadaire",
            template_content: "Participants\nDécisions\nActions avec responsable et échéance\n",
        },
        "de" => SampleTexts {
            meeting_title: "Wöchentliche Teambesprechung",
            transcript: "Alex Sample: Wir prüfen die Prioritäten der Woche.\nBlair Sample: Der Verkaufsbericht ist bis Mittwoch fertig.\nAlex Sample: Wir haben beschlossen, die Integrationsanleitung bis Freitag zu veröffentlichen.",
            document_title: "Protokoll der wöchentlichen Besprechung",
            document_content: "Zusammenfassung: Prüfung der Wochenprioritäten.\nBeschluss: Integrationsanleitung bis Freitag veröffentlichen.\nAktionen: Verkaufsbericht abschließen und Anleitung prüfen.",
            action_one: "Verkaufsbericht abschließen",
            action_two: "Integrationsanleitung prüfen",
            template_title: "Vorlage für das Wochenprotokoll",
            template_content: "Teilnehmende\nBeschlüsse\nAktionen mit Verantwortung und Frist\n",
        },
        "it" => SampleTexts {
            meeting_title: "Riunione settimanale del team",
            transcript: "Alex Sample: Rivediamo le priorità della settimana.\nBlair Sample: Il report vendite sarà pronto mercoledì.\nAlex Sample: È stato deciso di pubblicare la guida all'integrazione entro venerdì.",
            document_title: "Verbale della riunione settimanale",
            document_content: "Riepilogo: revisione delle priorità della settimana.\nDecisione: pubblicare la guida all'integrazione entro venerdì.\nAzioni: completare il report vendite e rivedere la guida.",
            action_one: "Completare il report vendite",
            action_two: "Rivedere la guida all'integrazione",
            template_title: "Modello di verbale settimanale",
            template_content: "Partecipanti\nDecisioni\nAzioni con responsabile e scadenza\n",
        },
        "ja" => SampleTexts {
            meeting_title: "週次チーム会議",
            transcript: "Alex Sample: 今週の優先事項を確認します。\nBlair Sample: 販売レポートは水曜日までに完成します。\nAlex Sample: 統合ガイドを金曜日までに公開することが決まりました。",
            document_title: "週次会議の議事録",
            document_content: "概要: 今週の優先事項の確認。\n決定: 統合ガイドを金曜日までに公開する。\nアクション: 販売レポートを完成させ、ガイドを確認する。",
            action_one: "販売レポートを完成させる",
            action_two: "統合ガイドを確認する",
            template_title: "週次議事録テンプレート",
            template_content: "出席者\n決定事項\n担当者と期限付きのアクション\n",
        },
        "ko" => SampleTexts {
            meeting_title: "주간 팀 회의",
            transcript: "Alex Sample: 이번 주 우선순위를 검토하겠습니다.\nBlair Sample: 영업 보고서는 수요일까지 준비됩니다.\nAlex Sample: 금요일까지 통합 가이드를 게시하기로 결정했습니다.",
            document_title: "주간 회의록",
            document_content: "요약: 이번 주 우선순위 검토.\n결정: 금요일까지 통합 가이드 게시.\n조치: 영업 보고서 완료 및 가이드 검토.",
            action_one: "영업 보고서 완료",
            action_two: "통합 가이드 검토",
            template_title: "주간 회의록 템플릿",
            template_content: "참석자\n결정 사항\n담당자와 마감일이 있는 조치\n",
        },
        "ru" => SampleTexts {
            meeting_title: "Еженедельное совещание команды",
            transcript: "Alex Sample: Проверим приоритеты на неделю.\nBlair Sample: Отчёт о продажах будет готов в среду.\nAlex Sample: Решено опубликовать руководство по интеграции до пятницы.",
            document_title: "Протокол еженедельного совещания",
            document_content: "Итог: проверка приоритетов недели.\nРешение: опубликовать руководство по интеграции до пятницы.\nДействия: завершить отчёт о продажах и проверить руководство.",
            action_one: "Завершить отчёт о продажах",
            action_two: "Проверить руководство по интеграции",
            template_title: "Шаблон еженедельного протокола",
            template_content: "Участники\nРешения\nДействия с ответственным и сроком\n",
        },
        "zh" => SampleTexts {
            meeting_title: "每周团队会议",
            transcript: "Alex Sample: 我们来回顾本周的重点事项。\nBlair Sample: 销售报告将在周三前完成。\nAlex Sample: 决定在周五前发布集成指南。",
            document_title: "每周会议纪要",
            document_content: "摘要：回顾本周重点事项。\n决定：周五前发布集成指南。\n行动：完成销售报告并审核指南。",
            action_one: "完成销售报告",
            action_two: "审核集成指南",
            template_title: "每周会议纪要模板",
            template_content: "参会人员\n决定事项\n行动项（负责人与截止日期）\n",
        },
        _ => SampleTexts {
            meeting_title: "Weekly team meeting",
            transcript: "Alex Sample: Let's review this week's priorities.\nBlair Sample: The sales report will be ready by Wednesday.\nAlex Sample: We agreed to publish the integration guide by Friday.",
            document_title: "Weekly meeting minutes",
            document_content: "Summary: reviewed this week's priorities.\nDecision: publish the integration guide by Friday.\nActions: finish the sales report and review the guide.",
            action_one: "Finish the sales report",
            action_two: "Review the integration guide",
            template_title: "Weekly meeting template",
            template_content: "Attendees\nDecisions\nActions with owner and due date\n",
        },
    }
}

/// Picks the fixture locale from the explicit header or `Accept-Language`.
pub fn locale_from_headers(headers: &HeaderMap) -> String {
    let explicit = headers
        .get("x-gb-locale")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let accept = headers
        .get(axum::http::header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .and_then(|v| v.split(';').next())
        .map(str::trim)
        .filter(|v| !v.is_empty());
    match explicit.or(accept) {
        Some(raw) => normalize_language(Some(raw)),
        None => "en-US".to_string(),
    }
}

fn insert_meeting(
    conn: &mut PgConnection,
    id: Uuid,
    branch: Uuid,
    transcript_id: Uuid,
    text: &SampleTexts,
) -> Result<bool, String> {
    let participants = serde_json::json!([
        {"name": "Alex Sample", "role": "facilitator"},
        {"name": "Blair Sample", "role": "participant"}
    ]);
    let affected = diesel::sql_query(
        "INSERT INTO minutes_meetings \
         (id, title, meeting_date, duration_minutes, participants, status, transcript_id, created_at, branch_id) \
         VALUES ($1, $2, NOW() + INTERVAL '1 day', 45, $3, 'scheduled', $4, NOW(), $5) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(text.meeting_title)
    .bind::<diesel::sql_types::Jsonb, _>(&participants)
    .bind::<diesel::sql_types::Uuid, _>(transcript_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|e| format!("sample meeting: {e}"))?;
    Ok(affected > 0)
}

/// Idempotent deterministic fixture for one branch:
/// meeting + transcript + minutes + 2 actions + attendance + signature +
/// template document. No outbound calls, secrets or real people.
pub fn seed_for_branch(
    conn: &mut PgConnection,
    branch: Uuid,
    locale: &str,
) -> Result<serde_json::Value, String> {
    storage::ensure_schema(conn).map_err(|(_, e)| e)?;
    let locale = normalize_language(Some(locale));
    let text = texts_for(&locale);
    let meeting_id = deterministic_id(branch, "meeting");
    let transcript_id = deterministic_id(branch, "transcript");
    let document_id = deterministic_id(branch, "document");
    let template_id = deterministic_id(branch, "template");
    let action_one_id = deterministic_id(branch, "action-1");
    let action_two_id = deterministic_id(branch, "action-2");
    let attendance_one_id = deterministic_id(branch, "attendance-1");
    let attendance_two_id = deterministic_id(branch, "attendance-2");
    let signature_id = deterministic_id(branch, "signature-1");
    let mut created: usize = 0;

    if insert_meeting(conn, meeting_id, branch, transcript_id, &text)? {
        created += 1;
    }
    let affected = diesel::sql_query(
        "INSERT INTO minutes_transcripts \
         (id, meeting_id, content, language, word_count, created_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, NOW(), $6) ON CONFLICT (id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(transcript_id)
    .bind::<diesel::sql_types::Uuid, _>(meeting_id)
    .bind::<diesel::sql_types::Text, _>(text.transcript)
    .bind::<diesel::sql_types::Text, _>(&locale)
    .bind::<diesel::sql_types::BigInt, _>(count_words(text.transcript))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|e| format!("sample transcript: {e}"))?;
    if affected > 0 {
        created += 1;
    }

    let affected = diesel::sql_query(
        "INSERT INTO minutes_documents \
         (id, meeting_id, title, kind, content, version, status, created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, 'minutes', $4, 1, 'signed', NOW(), NOW(), $5) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(document_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(Some(meeting_id))
    .bind::<diesel::sql_types::Text, _>(text.document_title)
    .bind::<diesel::sql_types::Text, _>(text.document_content)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|e| format!("sample document: {e}"))?;
    if affected > 0 {
        created += 1;
    }

    let affected = diesel::sql_query(
        "INSERT INTO minutes_documents \
         (id, meeting_id, title, kind, content, version, status, created_at, updated_at, branch_id) \
         VALUES ($1, NULL, $2, 'template', $3, 1, 'draft', NOW(), NOW(), $4) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(template_id)
    .bind::<diesel::sql_types::Text, _>(text.template_title)
    .bind::<diesel::sql_types::Text, _>(text.template_content)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|e| format!("sample template: {e}"))?;
    if affected > 0 {
        created += 1;
    }

    for (id, title, owner, days, priority) in [
        (action_one_id, text.action_one, "Alex Sample", 3_i64, "high"),
        (action_two_id, text.action_two, "Blair Sample", 7_i64, "medium"),
    ] {
        let affected = diesel::sql_query(
            "INSERT INTO minutes_actions \
             (id, meeting_id, title, owner, due, priority, notes, status, created_at, branch_id) \
             VALUES ($1, $2, $3, $4, NOW() + ($5 || ' days')::interval, $6, '', 'open', NOW(), $7) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(meeting_id)
        .bind::<diesel::sql_types::Text, _>(title)
        .bind::<diesel::sql_types::Text, _>(owner)
        .bind::<diesel::sql_types::Text, _>(days.to_string())
        .bind::<diesel::sql_types::Text, _>(priority)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(conn)
        .map_err(|e| format!("sample action: {e}"))?;
        if affected > 0 {
            created += 1;
        }
    }

    for (id, attendee, status) in [
        (attendance_one_id, "Alex Sample", "confirmed"),
        (attendance_two_id, "Blair Sample", "confirmed"),
    ] {
        let affected = diesel::sql_query(
            "INSERT INTO minutes_attendance \
             (id, meeting_id, attendee, status, created_at, branch_id) \
             VALUES ($1, $2, $3, $4, NOW(), $5) ON CONFLICT (id) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(meeting_id)
        .bind::<diesel::sql_types::Text, _>(attendee)
        .bind::<diesel::sql_types::Text, _>(status)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(conn)
        .map_err(|e| format!("sample attendance: {e}"))?;
        if affected > 0 {
            created += 1;
        }
    }

    let affected = diesel::sql_query(
        "INSERT INTO minutes_signatures \
         (id, document_id, signer, signed_at, created_at, branch_id) \
         VALUES ($1, $2, $3, NOW(), NOW(), $4) ON CONFLICT (id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(signature_id)
    .bind::<diesel::sql_types::Uuid, _>(document_id)
    .bind::<diesel::sql_types::Text, _>("Alex Sample")
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|e| format!("sample signature: {e}"))?;
    if affected > 0 {
        created += 1;
    }

    Ok(serde_json::json!({
        "ok": true,
        "locale": locale,
        "created": created,
        "meeting_id": meeting_id,
        "transcript_id": transcript_id,
        "document_id": document_id,
        "template_id": template_id,
        "action_ids": [action_one_id, action_two_id],
        "attendance_ids": [attendance_one_id, attendance_two_id],
        "signature_id": signature_id,
    }))
}

fn resolve_branch(headers: &HeaderMap) -> Uuid {
    botcore::shared::tenant::branch_from_claims(headers).unwrap_or_else(Uuid::nil)
}

/// `POST /api/minutes/forms/sample` — seed the deterministic fixture for the
/// caller's branch; rerunning creates nothing new.
pub async fn seed_sample(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let locale = locale_from_headers(&headers);
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let result = seed_for_branch(&mut conn, branch, &locale)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(result))
}

#[cfg(test)]
#[path = "sample_tests.rs"]
mod sample_tests;

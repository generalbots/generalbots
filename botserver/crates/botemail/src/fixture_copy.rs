//! Localized read-only copy for the release-safe Mail fixture (#4752).

pub(crate) struct FixtureCopy {
    /// Order matches `MESSAGE_META`: welcome, invoice, sprint, quarterly,
    /// kickoff, receipt, sent_followup, archive_update.
    pub messages: [(&'static str, &'static str); 8],
    pub draft_subject: &'static str,
    pub draft_body: &'static str,
    pub rule_name: &'static str,
    pub signature_name: &'static str,
    pub signature_html: &'static str,
    pub signature_plain: &'static str,
}

pub(crate) const DRAFT_SUBJECT: &str = "Draft: follow-up on Q3 report";
pub(crate) const DRAFT_BODY: &str = "<p>Hi Alice,</p><p>I reviewed the Q3 report and would like to confirm the next steps.</p><p>Best regards</p>";
pub(crate) const RULE_NAME: &str = "Archive newsletters";
pub(crate) const SIGNATURE_NAME: &str = "Sample signature";
pub(crate) const SIGNATURE_HTML: &str = "<p><strong>Demo User</strong><br>General Bots Sample Team<br><a href=\"mailto:demo@generalbots.local\">demo@generalbots.local</a></p>";
pub(crate) const SIGNATURE_PLAIN: &str = "Demo User\nGeneral Bots Sample Team\ndemo@generalbots.local";

fn copy(messages: [(&'static str, &'static str); 8]) -> FixtureCopy {
    FixtureCopy {
        messages,
        draft_subject: DRAFT_SUBJECT,
        draft_body: DRAFT_BODY,
        rule_name: RULE_NAME,
        signature_name: SIGNATURE_NAME,
        signature_html: SIGNATURE_HTML,
        signature_plain: SIGNATURE_PLAIN,
    }
}

const EN: [(&str, &str); 8] = [
    ("Welcome to General Bots", "Hello! Glad you joined the platform."),
    ("Your invoice INV-2026-0001", "Your invoice is ready."),
    ("Sprint planning invite", "Join us for sprint planning."),
    ("Quarterly report ready", "Q3 summary is available. The summary file is attached."),
    ("Project kickoff notes", "Notes from the project kickoff meeting."),
    ("Receipt for office supplies", "The receipt is attached for your records."),
    ("Re: Q3 planning follow-up", "Thanks Alice, I will review the Q3 report and reply with next steps."),
    ("Older project update", "An archived project update for reference."),
];

const PT: [(&str, &str); 8] = [
    ("Bem-vindo ao General Bots", "Olá! Que bom que você entrou na plataforma."),
    ("Sua fatura INV-2026-0001", "Sua fatura está pronta."),
    ("Convite para planejamento da sprint", "Participe do nosso planejamento da sprint."),
    ("Relatório trimestral pronto", "O resumo do Q3 está disponível. O arquivo de resumo está anexado."),
    ("Notas do início do projeto", "Notas da reunião de início do projeto."),
    ("Recibo de material de escritório", "O recibo está anexado para seus registros."),
    ("Re: Acompanhamento do planejamento Q3", "Obrigado Alice, vou revisar o relatório do Q3 e responder com os próximos passos."),
    ("Atualização antiga do projeto", "Uma atualização arquivada do projeto para referência."),
];

const ES: [(&str, &str); 8] = [
    ("Bienvenido a General Bots", "¡Hola! Nos alegra que te hayas unido a la plataforma."),
    ("Tu factura INV-2026-0001", "Tu factura está lista."),
    ("Invitación a planificación del sprint", "Acompáñanos a la planificación del sprint."),
    ("Informe trimestral listo", "El resumen del tercer trimestre está disponible. El archivo va adjunto."),
    ("Notas del inicio del proyecto", "Notas de la reunión de inicio del proyecto."),
    ("Recibo de material de oficina", "El recibo va adjunto para tus registros."),
    ("Re: Seguimiento de planificación Q3", "Gracias Alice, revisaré el informe del tercer trimestre y responderé con los próximos pasos."),
    ("Actualización antigua del proyecto", "Una actualización archivada del proyecto como referencia."),
];

const FR: [(&str, &str); 8] = [
    ("Bienvenue sur General Bots", "Bonjour ! Ravi de vous accueillir sur la plateforme."),
    ("Votre facture INV-2026-0001", "Votre facture est prête."),
    ("Invitation à la planification du sprint", "Rejoignez-nous pour la planification du sprint."),
    ("Rapport trimestriel prêt", "Le résumé du troisième trimestre est disponible. Le fichier est joint."),
    ("Notes de lancement du projet", "Notes de la réunion de lancement du projet."),
    ("Reçu fournitures de bureau", "Le reçu est joint pour vos dossiers."),
    ("Re: Suivi de planification Q3", "Merci Alice, je vais relire le rapport du troisième trimestre et répondre avec les prochaines étapes."),
    ("Ancienne mise à jour du projet", "Une mise à jour archivée du projet pour référence."),
];

const DE: [(&str, &str); 8] = [
    ("Willkommen bei General Bots", "Hallo! Schön, dass Sie auf der Plattform sind."),
    ("Ihre Rechnung INV-2026-0001", "Ihre Rechnung ist bereit."),
    ("Einladung zur Sprint-Planung", "Nehmen Sie an unserer Sprint-Planung teil."),
    ("Quartalsbericht ist bereit", "Die Q3-Zusammenfassung ist verfügbar. Die Datei ist angehängt."),
    ("Notizen zum Projektauftakt", "Notizen vom Projektauftakt-Meeting."),
    ("Quittung für Bürobedarf", "Die Quittung ist für Ihre Unterlagen angehängt."),
    ("Re: Q3-Planungsnachverfolgung", "Danke Alice, ich prüfe den Q3-Bericht und antworte mit den nächsten Schritten."),
    ("Ältere Projektaktualisierung", "Eine archivierte Projektaktualisierung als Referenz."),
];

const IT: [(&str, &str); 8] = [
    ("Benvenuto in General Bots", "Ciao! Siamo felici che tu sia entrato nella piattaforma."),
    ("La tua fattura INV-2026-0001", "La tua fattura è pronta."),
    ("Invito alla pianificazione dello sprint", "Unisciti a noi per la pianificazione dello sprint."),
    ("Report trimestrale pronto", "Il riepilogo del terzo trimestre è disponibile. Il file è allegato."),
    ("Note di avvio del progetto", "Note della riunione di avvio del progetto."),
    ("Ricevuta per materiale d'ufficio", "La ricevuta è allegata per i tuoi registri."),
    ("Re: Follow-up pianificazione Q3", "Grazie Alice, esaminerò il report del terzo trimestre e risponderò con i prossimi passi."),
    ("Vecchio aggiornamento del progetto", "Un aggiornamento archiviato del progetto per riferimento."),
];

const RU: [(&str, &str); 8] = [
    ("Добро пожаловать в General Bots", "Здравствуйте! Мы рады, что вы присоединились к платформе."),
    ("Ваш счёт INV-2026-0001", "Ваш счёт готов."),
    ("Приглашение на планирование спринта", "Присоединяйтесь к нашему планированию спринта."),
    ("Квартальный отчёт готов", "Сводка за третий квартал доступна. Файл приложен."),
    ("Заметки о старте проекта", "Заметки со встречи по старту проекта."),
    ("Квитанция за канцелярию", "Квитанция приложена для ваших записей."),
    ("Re: Контроль планирования Q3", "Спасибо, Алиса. Я изучу отчёт за третий квартал и отвечу с дальнейшими шагами."),
    ("Старое обновление проекта", "Архивное обновление проекта для справки."),
];

const JA: [(&str, &str); 8] = [
    ("General Bots へようこそ", "こんにちは。プラットフォームにご参加いただきありがとうございます。"),
    ("請求書 INV-2026-0001", "請求書の準備ができました。"),
    ("スプリント計画のご案内", "スプリント計画にご参加ください。"),
    ("四半期レポートの準備完了", "第3四半期の概要が利用可能です。概要ファイルを添付しています。"),
    ("プロジェクト開始メモ", "プロジェクト開始会議のメモです。"),
    ("事務用品の領収書", "領収書を記録用に添付しています。"),
    ("Re: Q3 計画のフォローアップ", "アリスさん、ありがとうございます。第3四半期レポートを確認し、次の手順を返信します。"),
    ("過去のプロジェクト更新", "参照用のアーカイブ済みプロジェクト更新です。"),
];

const KO: [(&str, &str); 8] = [
    ("General Bots에 오신 것을 환영합니다", "안녕하세요! 플랫폼에 참여해 주셔서 기쁩니다."),
    ("청구서 INV-2026-0001", "청구서가 준비되었습니다."),
    ("스프린트 계획 초대", "스프린트 계획에 참여하세요."),
    ("분기 보고서 준비 완료", "3분기 요약을 사용할 수 있습니다. 요약 파일이 첨부되어 있습니다."),
    ("프로젝트 킥오프 메모", "프로젝트 킥오프 회의 메모입니다."),
    ("사무용품 영수증", "영수증을 기록용으로 첨부했습니다."),
    ("Re: Q3 계획 후속 조치", "감사합니다 Alice. Q3 보고서를 검토하고 다음 단계를 회신하겠습니다."),
    ("이전 프로젝트 업데이트", "참고용으로 보관된 프로젝트 업데이트입니다."),
];

const ZH: [(&str, &str); 8] = [
    ("欢迎使用 General Bots", "您好！很高兴您加入这个平台。"),
    ("您的发票 INV-2026-0001", "您的发票已准备好。"),
    ("冲刺计划邀请", "请参加我们的冲刺计划会议。"),
    ("季度报告已准备好", "第三季度摘要已可用，摘要文件已附上。"),
    ("项目启动记录", "项目启动会议记录。"),
    ("办公用品收据", "收据已附上供您留存。"),
    ("Re: Q3 计划跟进", "谢谢 Alice，我会查看第三季度报告并回复下一步安排。"),
    ("较早的项目更新", "供参考的已归档项目更新。"),
];

pub(crate) fn copy_for(locale: &str) -> FixtureCopy {
    let lang = locale.split(['-', '_']).next().unwrap_or("en");
    match lang {
        "pt" => copy(PT),
        "es" => copy(ES),
        "fr" => copy(FR),
        "de" => copy(DE),
        "it" => copy(IT),
        "ru" => copy(RU),
        "ja" => copy(JA),
        "ko" => copy(KO),
        "zh" => copy(ZH),
        _ => copy(EN),
    }
}

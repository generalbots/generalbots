//! Localized copy for the Slides MVP sample deck (#4776).
//!
//! The sample deck is user-facing data seeded into the dedicated sample
//! tenant, so its deck name, slide text and speaker notes are localized for
//! all ten suite locales. Content stays synthetic and PII-free.

/// One localized sample-deck copy block.
#[derive(Debug, Clone, Copy)]
pub struct SampleDeckCopy {
    pub deck_name: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub agenda_title: &'static str,
    pub agenda_items: [&'static str; 3],
    pub media_title: &'static str,
    pub media_caption: &'static str,
    pub table_title: &'static str,
    pub table_header: [&'static str; 2],
    pub table_rows: [[&'static str; 2]; 2],
    pub notes: [&'static str; 4],
}

/// The ten suite locales, in catalog order.
pub const SAMPLE_LOCALE_CODES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const EN: SampleDeckCopy = SampleDeckCopy {
    deck_name: "Sample Deck",
    title: "Sample Deck",
    subtitle: "A four-slide presentation with reusable examples",
    agenda_title: "Agenda",
    agenda_items: ["Plan the work", "Share the media", "Review the results"],
    media_title: "Media",
    media_caption: "Sample image",
    table_title: "Plan",
    table_header: ["Step", "Status"],
    table_rows: [["Plan", "Ready"], ["Review", "Pending"]],
    notes: [
        "Welcome the audience and set expectations.",
        "Walk through the three agenda items.",
        "Describe the image and its purpose.",
        "Summarize the table and invite questions.",
    ],
};

const IT: SampleDeckCopy = SampleDeckCopy {
    deck_name: "Presentazione di esempio",
    title: "Presentazione di esempio",
    subtitle: "Quattro diapositive con esempi riutilizzabili",
    agenda_title: "Agenda",
    agenda_items: [
        "Pianifica il lavoro",
        "Condividi il contenuto",
        "Rivedi i risultati",
    ],
    media_title: "Contenuti",
    media_caption: "Immagine di esempio",
    table_title: "Piano",
    table_header: ["Fase", "Stato"],
    table_rows: [["Pianifica", "Pronto"], ["Rivedi", "In attesa"]],
    notes: [
        "Accogli il pubblico e presenta l'obiettivo.",
        "Illustra i tre punti dell'ordine del giorno.",
        "Descrivi l'immagine e il suo scopo.",
        "Riassumi la tabella e invita alle domande.",
    ],
};

const RU: SampleDeckCopy = SampleDeckCopy {
    deck_name: "Пример презентации",
    title: "Пример презентации",
    subtitle: "Четыре слайда с готовыми примерами",
    agenda_title: "План",
    agenda_items: [
        "Спланируйте работу",
        "Поделитесь медиа",
        "Проверьте результаты",
    ],
    media_title: "Медиа",
    media_caption: "Пример изображения",
    table_title: "План",
    table_header: ["Этап", "Статус"],
    table_rows: [["Планирование", "Готово"], ["Проверка", "Ожидает"]],
    notes: [
        "Поприветствуйте аудиторию и обозначьте цель.",
        "Пройдите по трём пунктам плана.",
        "Опишите изображение и его назначение.",
        "Подведите итоги таблицы и предложите задать вопросы.",
    ],
};

const PT_BR: SampleDeckCopy = SampleDeckCopy {
    deck_name: "Apresentação de exemplo",
    title: "Apresentação de exemplo",
    subtitle: "Quatro slides com exemplos reutilizáveis",
    agenda_title: "Agenda",
    agenda_items: [
        "Planeje o trabalho",
        "Compartilhe a mídia",
        "Revise os resultados",
    ],
    media_title: "Mídia",
    media_caption: "Imagem de exemplo",
    table_title: "Plano",
    table_header: ["Etapa", "Status"],
    table_rows: [["Planejar", "Pronto"], ["Revisar", "Pendente"]],
    notes: [
        "Receba o público e apresente o objetivo.",
        "Percorra os três itens da agenda.",
        "Descreva a imagem e sua finalidade.",
        "Resuma a tabela e abra espaço para perguntas.",
    ],
};

const ES: SampleDeckCopy = SampleDeckCopy {
    deck_name: "Presentación de ejemplo",
    title: "Presentación de ejemplo",
    subtitle: "Cuatro diapositivas con ejemplos reutilizables",
    agenda_title: "Agenda",
    agenda_items: [
        "Planifica el trabajo",
        "Comparte los medios",
        "Revisa los resultados",
    ],
    media_title: "Medios",
    media_caption: "Imagen de ejemplo",
    table_title: "Plan",
    table_header: ["Paso", "Estado"],
    table_rows: [["Planificar", "Listo"], ["Revisar", "Pendiente"]],
    notes: [
        "Da la bienvenida al público y presenta el objetivo.",
        "Recorre los tres puntos de la agenda.",
        "Describe la imagen y su propósito.",
        "Resume la tabla e invita a preguntar.",
    ],
};

const FR: SampleDeckCopy = SampleDeckCopy {
    deck_name: "Présentation d'exemple",
    title: "Présentation d'exemple",
    subtitle: "Quatre diapositives avec des exemples réutilisables",
    agenda_title: "Ordre du jour",
    agenda_items: [
        "Planifier le travail",
        "Partager le média",
        "Examiner les résultats",
    ],
    media_title: "Média",
    media_caption: "Image d'exemple",
    table_title: "Plan",
    table_header: ["Étape", "Statut"],
    table_rows: [["Planifier", "Prêt"], ["Examiner", "En attente"]],
    notes: [
        "Accueillez le public et présentez l'objectif.",
        "Parcourez les trois points de l'ordre du jour.",
        "Décrivez l'image et son rôle.",
        "Résumez le tableau et invitez aux questions.",
    ],
};

const DE: SampleDeckCopy = SampleDeckCopy {
    deck_name: "Beispielpräsentation",
    title: "Beispielpräsentation",
    subtitle: "Vier Folien mit wiederverwendbaren Beispielen",
    agenda_title: "Agenda",
    agenda_items: [
        "Arbeit planen",
        "Medien teilen",
        "Ergebnisse prüfen",
    ],
    media_title: "Medien",
    media_caption: "Beispielbild",
    table_title: "Plan",
    table_header: ["Schritt", "Status"],
    table_rows: [["Planen", "Bereit"], ["Prüfen", "Ausstehend"]],
    notes: [
        "Begrüßen Sie das Publikum und nennen Sie das Ziel.",
        "Gehen Sie die drei Agenda-Punkte durch.",
        "Beschreiben Sie das Bild und seinen Zweck.",
        "Fassen Sie die Tabelle zusammen und laden Sie zu Fragen ein.",
    ],
};

const JA: SampleDeckCopy = SampleDeckCopy {
    deck_name: "サンプル デッキ",
    title: "サンプル デッキ",
    subtitle: "再利用できる例を含む 4 枚のスライド",
    agenda_title: "アジェンダ",
    agenda_items: [
        "作業を計画する",
        "メディアを共有する",
        "結果を確認する",
    ],
    media_title: "メディア",
    media_caption: "サンプル画像",
    table_title: "計画",
    table_header: ["手順", "状態"],
    table_rows: [["計画", "準備完了"], ["確認", "保留中"]],
    notes: [
        "聴衆に挨拶し、目的を伝えます。",
        "アジェンダの 3 項目を順に説明します。",
        "画像の内容と目的を説明します。",
        "表を要約し、質問を促します。",
    ],
};

const KO: SampleDeckCopy = SampleDeckCopy {
    deck_name: "샘플 프레젠테이션",
    title: "샘플 프레젠테이션",
    subtitle: "재사용 가능한 예제가 담긴 4장 슬라이드",
    agenda_title: "일정",
    agenda_items: [
        "작업 계획하기",
        "미디어 공유하기",
        "결과 검토하기",
    ],
    media_title: "미디어",
    media_caption: "샘플 이미지",
    table_title: "계획",
    table_header: ["단계", "상태"],
    table_rows: [["계획", "준비됨"], ["검토", "대기 중"]],
    notes: [
        "청중에게 인사하고 목표를 설명합니다.",
        "세 가지 일정 항목을 차례로 설명합니다.",
        "이미지의 내용과 용도를 설명합니다.",
        "표를 요약하고 질문을 요청합니다.",
    ],
};

const ZH_CN: SampleDeckCopy = SampleDeckCopy {
    deck_name: "示例演示文稿",
    title: "示例演示文稿",
    subtitle: "包含可复用示例的四页幻灯片",
    agenda_title: "议程",
    agenda_items: ["规划工作", "分享媒体", "检查结果"],
    media_title: "媒体",
    media_caption: "示例图片",
    table_title: "计划",
    table_header: ["步骤", "状态"],
    table_rows: [["规划", "已完成"], ["检查", "待处理"]],
    notes: [
        "欢迎听众并说明目标。",
        "依次介绍三个议程项目。",
        "说明图片的内容和用途。",
        "总结表格并邀请提问。",
    ],
};

/// Resolves a locale tag to one of the ten catalog codes, falling back to `en`.
pub fn normalized_locale(locale: &str) -> &'static str {
    let lowered = locale.trim().to_ascii_lowercase();
    match lowered.as_str() {
        "it" | "it-it" => "it",
        "ru" | "ru-ru" => "ru",
        "pt" | "pt-br" => "pt-BR",
        "es" | "es-es" => "es",
        "fr" | "fr-fr" => "fr",
        "de" | "de-de" => "de",
        "ja" | "ja-jp" => "ja",
        "ko" | "ko-kr" => "ko",
        "zh" | "zh-cn" => "zh-CN",
        _ => "en",
    }
}

/// Returns the localized copy block for a locale tag.
pub fn sample_deck_copy(locale: &str) -> &'static SampleDeckCopy {
    match normalized_locale(locale) {
        "it" => &IT,
        "ru" => &RU,
        "pt-BR" => &PT_BR,
        "es" => &ES,
        "fr" => &FR,
        "de" => &DE,
        "ja" => &JA,
        "ko" => &KO,
        "zh-CN" => &ZH_CN,
        _ => &EN,
    }
}

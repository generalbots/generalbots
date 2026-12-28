//! Ten UAT vertical overlays composed over the common app pack (#4662).
//!
//! Overlays never own tables and never re-implement app seed writers: each
//! entry names the common modules it composes over and calls the shared row
//! writers for its delta. Enabling an overlay runs inside one savepoint so a
//! failure leaves the previous state intact; disabling it removes only the
//! ledger rows tagged `overlay:<name>`.

use super::common;
use super::store::{self, PurgeReport};
use super::{PackScope, MODULES};
use diesel::prelude::*;
use uuid::Uuid;

/// Name of one UAT vertical overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalizedLabel {
    pub en: &'static str,
    pub pt_br: &'static str,
    pub es: &'static str,
    pub fr: &'static str,
    pub it: &'static str,
    pub de: &'static str,
    pub ru: &'static str,
    pub ja: &'static str,
    pub ko: &'static str,
    pub zh_cn: &'static str,
}

impl LocalizedLabel {
    /// Resolves the label for one of the ten Settings locales.
    pub fn for_locale(&self, locale: &str) -> &'static str {
        let normalized = locale.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "pt" | "pt-br" => self.pt_br,
            "es" => self.es,
            "fr" => self.fr,
            "it" => self.it,
            "de" => self.de,
            "ru" => self.ru,
            "ja" => self.ja,
            "ko" => self.ko,
            "zh" | "zh-cn" => self.zh_cn,
            _ => self.en,
        }
    }
}

/// One vertical overlay and the common modules it composes over.
#[derive(Debug, Clone, Copy)]
pub struct OverlaySpec {
    pub name: &'static str,
    pub ledger_module: &'static str,
    pub label_key: &'static str,
    pub label: LocalizedLabel,
    pub apps: &'static [&'static str],
    pub tables: &'static [&'static str],
    pub common_modules: &'static [&'static str],
    pub planned_rows: usize,
}

const DOCUMENTS_LABEL: LocalizedLabel = LocalizedLabel {
    en: "Documents",
    pt_br: "Documentos",
    es: "Documentos",
    fr: "Documents",
    it: "Documenti",
    de: "Dokumente",
    ru: "Документы",
    ja: "ドキュメント",
    ko: "문서",
    zh_cn: "文档",
};
const SPREADSHEETS_LABEL: LocalizedLabel = LocalizedLabel {
    en: "Spreadsheets",
    pt_br: "Planilhas",
    es: "Hojas de cálculo",
    fr: "Feuilles de calcul",
    it: "Fogli di calcolo",
    de: "Tabellen",
    ru: "Таблицы",
    ja: "スプレッドシート",
    ko: "스프레드시트",
    zh_cn: "电子表格",
};
const PRESENTATIONS_LABEL: LocalizedLabel = LocalizedLabel {
    en: "Presentations",
    pt_br: "Apresentações",
    es: "Presentaciones",
    fr: "Présentations",
    it: "Presentazioni",
    de: "Präsentationen",
    ru: "Презентации",
    ja: "プレゼンテーション",
    ko: "프레젠테이션",
    zh_cn: "演示文稿",
};
const CANVAS_LABEL: LocalizedLabel = LocalizedLabel {
    en: "Canvas and design",
    pt_br: "Canvas e design",
    es: "Lienzo y diseño",
    fr: "Canevas et design",
    it: "Canvas e design",
    de: "Canvas und Design",
    ru: "Холст и дизайн",
    ja: "キャンバスとデザイン",
    ko: "캔버스 및 디자인",
    zh_cn: "画布与设计",
};
const DATA_LABEL: LocalizedLabel = LocalizedLabel {
    en: "Data and database",
    pt_br: "Dados e banco de dados",
    es: "Datos y base de datos",
    fr: "Données et base de données",
    it: "Dati e database",
    de: "Daten und Datenbank",
    ru: "Данные и база данных",
    ja: "データとデータベース",
    ko: "데이터 및 데이터베이스",
    zh_cn: "数据与数据库",
};
const MEDIA_LABEL: LocalizedLabel = LocalizedLabel {
    en: "Media",
    pt_br: "Mídia",
    es: "Medios",
    fr: "Médias",
    it: "Media",
    de: "Medien",
    ru: "Медиа",
    ja: "メディア",
    ko: "미디어",
    zh_cn: "媒体",
};
const PRODUCTIVITY_LABEL: LocalizedLabel = LocalizedLabel {
    en: "Personal productivity",
    pt_br: "Produtividade pessoal",
    es: "Productividad personal",
    fr: "Productivité personnelle",
    it: "Produttività personale",
    de: "Persönliche Produktivität",
    ru: "Личная продуктивность",
    ja: "個人の生産性",
    ko: "개인 생산성",
    zh_cn: "个人效率",
};
const RESEARCH_LABEL: LocalizedLabel = LocalizedLabel {
    en: "Research and news",
    pt_br: "Pesquisa e notícias",
    es: "Investigación y noticias",
    fr: "Recherche et actualités",
    it: "Ricerca e notizie",
    de: "Recherche und Nachrichten",
    ru: "Исследования и новости",
    ja: "リサーチとニュース",
    ko: "리서치 및 뉴스",
    zh_cn: "研究与新闻",
};
const CODE_LABEL: LocalizedLabel = LocalizedLabel {
    en: "Code and automation",
    pt_br: "Código e automação",
    es: "Código y automatización",
    fr: "Code et automatisation",
    it: "Codice e automazione",
    de: "Code und Automatisierung",
    ru: "Код и автоматизация",
    ja: "コードと自動化",
    ko: "코드 및 자동화",
    zh_cn: "代码与自动化",
};
const BUSINESS_LABEL: LocalizedLabel = LocalizedLabel {
    en: "Business",
    pt_br: "Negócios",
    es: "Negocios",
    fr: "Affaires",
    it: "Affari",
    de: "Geschäft",
    ru: "Бизнес",
    ja: "ビジネス",
    ko: "비즈니스",
    zh_cn: "业务",
};

/// The ten UAT vertical overlays. There is no eleventh vertical.
pub const OVERLAYS: &[OverlaySpec] = &[
    OverlaySpec {
        name: "documents",
        ledger_module: "overlay:documents",
        label_key: "sample-overlay-documents-name",
        label: DOCUMENTS_LABEL,
        apps: &["docs", "drive"],
        tables: &["drive_files"],
        common_modules: &["office"],
        planned_rows: 1,
    },
    OverlaySpec {
        name: "spreadsheets",
        ledger_module: "overlay:spreadsheets",
        label_key: "sample-overlay-spreadsheets-name",
        label: SPREADSHEETS_LABEL,
        apps: &["sheet", "drive"],
        tables: &["drive_shares"],
        common_modules: &["office"],
        planned_rows: 1,
    },
    OverlaySpec {
        name: "presentations",
        ledger_module: "overlay:presentations",
        label_key: "sample-overlay-presentations-name",
        label: PRESENTATIONS_LABEL,
        apps: &["slides", "drive"],
        tables: &["drive_starred"],
        common_modules: &["office"],
        planned_rows: 1,
    },
    OverlaySpec {
        name: "canvas-design",
        ledger_module: "overlay:canvas-design",
        label_key: "sample-overlay-canvas-design-name",
        label: CANVAS_LABEL,
        apps: &["canvas", "designer"],
        tables: &["canvas_elements"],
        common_modules: &["canvas"],
        planned_rows: 1,
    },
    OverlaySpec {
        name: "data-database",
        ledger_module: "overlay:data-database",
        label_key: "sample-overlay-data-database-name",
        label: DATA_LABEL,
        apps: &["database", "sheet"],
        tables: &["database_saved_queries"],
        common_modules: &["database"],
        planned_rows: 1,
    },
    OverlaySpec {
        name: "media",
        ledger_module: "overlay:media",
        label_key: "sample-overlay-media-name",
        label: MEDIA_LABEL,
        apps: &["player", "photos", "video", "jukebox"],
        tables: &["player_playlist_items"],
        common_modules: &["media"],
        planned_rows: 1,
    },
    OverlaySpec {
        name: "personal-productivity",
        ledger_module: "overlay:personal-productivity",
        label_key: "sample-overlay-personal-productivity-name",
        label: PRODUCTIVITY_LABEL,
        apps: &["notes", "goals", "calculator", "timer", "clock", "calendar", "tasks"],
        tables: &["tasks"],
        common_modules: &["tasks"],
        planned_rows: 1,
    },
    OverlaySpec {
        name: "research-news",
        ledger_module: "overlay:research-news",
        label_key: "sample-overlay-research-news-name",
        label: RESEARCH_LABEL,
        apps: &["research", "browser"],
        tables: &["research_findings"],
        common_modules: &["research"],
        planned_rows: 1,
    },
    OverlaySpec {
        name: "code-automation",
        ledger_module: "overlay:code-automation",
        label_key: "sample-overlay-code-automation-name",
        label: CODE_LABEL,
        apps: &["project", "plan", "terminal", "browser", "editor"],
        tables: &["execution_plans"],
        common_modules: &["projects"],
        planned_rows: 1,
    },
    OverlaySpec {
        name: "business",
        ledger_module: "overlay:business",
        label_key: "sample-overlay-business-name",
        label: BUSINESS_LABEL,
        apps: &["xrm", "tickets", "billing", "tax", "hr", "kyc", "pos"],
        tables: &["xrm_leads"],
        common_modules: &["people"],
        planned_rows: 1,
    },
];

/// Look up a vertical overlay by name.
pub fn overlay_for(name: &str) -> Option<&'static OverlaySpec> {
    OVERLAYS.iter().find(|overlay| overlay.name == name)
}

/// Enable one overlay atomically over its common modules.
pub fn enable_overlay(
    conn: &mut PgConnection,
    scope: &PackScope,
    name: &str,
    actor: &str,
) -> Result<usize, String> {
    let overlay = overlay_for(name)
        .ok_or_else(|| format!("unknown sample overlay {name}; expected one of {}", overlay_names()))?;
    let run = store::ensure_run(conn, scope.branch_id, actor)?;
    common::atomic(conn, |conn| {
        for module_name in overlay.common_modules {
            let spec = MODULES
                .iter()
                .find(|module| module.name == *module_name)
                .ok_or_else(|| format!("overlay {name} names unknown module {module_name}"))?;
            let missing: Vec<&str> = spec
                .tables
                .iter()
                .copied()
                .filter(|table| !store::table_exists(conn, table))
                .collect();
            if !missing.is_empty() {
                return Err(format!(
                    "overlay {name}: missing table(s): {}",
                    missing.join(", ")
                ));
            }
            if *module_name == "people" {
                super::seed::seed_module(conn, scope, run, module_name)?;
            } else {
                common::seed(conn, scope, run, module_name)?;
            }
        }
        seed_overlay_delta(conn, scope, run, overlay)
    })
}

/// Remove only the ledger rows owned by one overlay.
pub fn disable_overlay(
    conn: &mut PgConnection,
    branch_id: Uuid,
    name: &str,
    force: bool,
    actor: &str,
) -> Result<PurgeReport, String> {
    let overlay = overlay_for(name)
        .ok_or_else(|| format!("unknown sample overlay {name}; expected one of {}", overlay_names()))?;
    store::purge_module(conn, branch_id, overlay.ledger_module, force, actor)
}

fn seed_overlay_delta(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    overlay: &OverlaySpec,
) -> Result<usize, String> {
    let module = overlay.ledger_module;
    let key = overlay.name;
    match overlay.name {
        "documents" => common::office::seed_documents_delta(conn, scope, run, module, key),
        "spreadsheets" => common::office::seed_spreadsheets_delta(conn, scope, run, module, key),
        "presentations" => common::office::seed_presentations_delta(conn, scope, run, module, key),
        "canvas-design" => common::platform::seed_canvas_delta(conn, scope, run, module, key),
        "data-database" => common::analytics::seed_database_delta(conn, scope, run, module, key),
        "media" => common::platform::seed_media_delta(conn, scope, run, module, key),
        "personal-productivity" => common::work::seed_tasks_delta(conn, scope, run, module, key),
        "research-news" => common::business_extra::seed_research_delta(conn, scope, run, module, key),
        "code-automation" => common::work::seed_projects_delta(conn, scope, run, module, key),
        "business" => common::extras::seed_business_delta(conn, scope, run, module, key),
        other => Err(format!("overlay {other} has no delta writer")),
    }
}

/// Comma-separated overlay names for CLI errors and help.
pub fn overlay_names() -> String {
    OVERLAYS
        .iter()
        .map(|overlay| overlay.name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// True when the ledger module identifies an overlay delta.
pub fn is_overlay_module(module: &str) -> bool {
    module.starts_with("overlay:") && module.len() > "overlay:".len()
}

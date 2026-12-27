//! Localized display strings for the deterministic Q3 Sales fixture (#4774).
//! The workbook fixture is stored in English as the canonical document; seeding
//! translates its visible sheet names, headers, status values, chart title and
//! validation copy to the caller's locale.
use crate::types::Spreadsheet;
use botsheet_core::engine::value::CellValue;
use std::collections::HashMap;
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct FixtureStrings {
    pub summary: &'static str,
    pub details: &'static str,
    pub month: &'static str,
    pub region: &'static str,
    pub revenue: &'static str,
    pub target: &'static str,
    pub variance: &'static str,
    pub status: &'static str,
    pub rep: &'static str,
    pub units: &'static str,
    pub unit_price: &'static str,
    pub won: &'static str,
    pub open: &'static str,
    pub at_risk: &'static str,
    pub total: &'static str,
    pub average: &'static str,
    pub chart_title: &'static str,
    pub validation_title: &'static str,
    pub validation_error: &'static str,
    pub north: &'static str,
    pub south: &'static str,
    pub east: &'static str,
    pub rep_a: &'static str,
    pub rep_b: &'static str,
}
const EN: FixtureStrings = FixtureStrings {
    summary: "Summary",
    details: "Details",
    month: "Month",
    region: "Region",
    revenue: "Revenue",
    target: "Target",
    variance: "Variance",
    status: "Status",
    rep: "Rep",
    units: "Units",
    unit_price: "Unit Price",
    won: "Won",
    open: "Open",
    at_risk: "At risk",
    total: "Total",
    average: "Average",
    chart_title: "Q3 Sales by Month",
    validation_title: "Invalid status",
    validation_error: "Choose Won, Open or At risk",
    north: "North",
    south: "South",
    east: "East",
    rep_a: "Rep A",
    rep_b: "Rep B",
};
pub fn locale_code(accept_language: Option<&str>) -> &'static str {
    let first = accept_language
        .unwrap_or("en")
        .split(',')
        .next()
        .unwrap_or("en")
        .trim()
        .to_ascii_lowercase();
    if first.starts_with("pt") {
        "pt-BR"
    } else if first.starts_with("es") {
        "es"
    } else if first.starts_with("fr") {
        "fr"
    } else if first.starts_with("de") {
        "de"
    } else if first.starts_with("it") {
        "it"
    } else if first.starts_with("ru") {
        "ru"
    } else if first.starts_with("ja") {
        "ja"
    } else if first.starts_with("ko") {
        "ko"
    } else if first.starts_with("zh") {
        "zh-CN"
    } else {
        "en"
    }
}
pub fn strings(locale: &str) -> FixtureStrings {
    match locale {
        "pt-BR" => FixtureStrings {
            summary: "Resumo",
            details: "Detalhes",
            month: "Mês",
            region: "Região",
            revenue: "Receita",
            target: "Meta",
            variance: "Variação",
            status: "Situação",
            rep: "Responsável",
            units: "Unidades",
            unit_price: "Preço Unitário",
            won: "Ganho",
            open: "Em aberto",
            at_risk: "Em risco",
            total: "Total",
            average: "Média",
            chart_title: "Vendas do 3º trimestre por mês",
            validation_title: "Situação inválida",
            validation_error: "Escolha Ganho, Em aberto ou Em risco",
            north: "Norte",
            south: "Sul",
            east: "Leste",
            rep_a: "Equipe A",
            rep_b: "Equipe B",
        },
        "es" => FixtureStrings {
            summary: "Resumen",
            details: "Detalles",
            month: "Mes",
            region: "Región",
            revenue: "Ingresos",
            target: "Objetivo",
            variance: "Variación",
            status: "Estado",
            rep: "Responsable",
            units: "Unidades",
            unit_price: "Precio unitario",
            won: "Ganado",
            open: "Abierto",
            at_risk: "En riesgo",
            total: "Total",
            average: "Promedio",
            chart_title: "Ventas del 3.er trimestre por mes",
            validation_title: "Estado no válido",
            validation_error: "Elige Ganado, Abierto o En riesgo",
            north: "Norte",
            south: "Sur",
            east: "Este",
            rep_a: "Equipo A",
            rep_b: "Equipo B",
        },
        "fr" => FixtureStrings {
            summary: "Résumé",
            details: "Détails",
            month: "Mois",
            region: "Région",
            revenue: "Chiffre d'affaires",
            target: "Objectif",
            variance: "Écart",
            status: "Statut",
            rep: "Responsable",
            units: "Unités",
            unit_price: "Prix unitaire",
            won: "Gagné",
            open: "Ouvert",
            at_risk: "À risque",
            total: "Total",
            average: "Moyenne",
            chart_title: "Ventes du 3e trimestre par mois",
            validation_title: "Statut invalide",
            validation_error: "Choisissez Gagné, Ouvert ou À risque",
            north: "Nord",
            south: "Sud",
            east: "Est",
            rep_a: "Équipe A",
            rep_b: "Équipe B",
        },
        "de" => FixtureStrings {
            summary: "Übersicht",
            details: "Details",
            month: "Monat",
            region: "Region",
            revenue: "Umsatz",
            target: "Ziel",
            variance: "Abweichung",
            status: "Status",
            rep: "Vertreter",
            units: "Einheiten",
            unit_price: "Stückpreis",
            won: "Gewonnen",
            open: "Offen",
            at_risk: "Gefährdet",
            total: "Gesamt",
            average: "Durchschnitt",
            chart_title: "Q3-Umsatz nach Monat",
            validation_title: "Ungültiger Status",
            validation_error: "Wählen Sie Gewonnen, Offen oder Gefährdet",
            north: "Nord",
            south: "Süd",
            east: "Ost",
            rep_a: "Team A",
            rep_b: "Team B",
        },
        "it" => FixtureStrings {
            summary: "Riepilogo",
            details: "Dettagli",
            month: "Mese",
            region: "Regione",
            revenue: "Ricavi",
            target: "Obiettivo",
            variance: "Scostamento",
            status: "Stato",
            rep: "Addetto",
            units: "Unità",
            unit_price: "Prezzo unitario",
            won: "Vinto",
            open: "Aperto",
            at_risk: "A rischio",
            total: "Totale",
            average: "Media",
            chart_title: "Vendite del 3° trimestre per mese",
            validation_title: "Stato non valido",
            validation_error: "Scegli Vinto, Aperto o A rischio",
            north: "Nord",
            south: "Sud",
            east: "Est",
            rep_a: "Squadra A",
            rep_b: "Squadra B",
        },
        "ru" => FixtureStrings {
            summary: "Сводка",
            details: "Детали",
            month: "Месяц",
            region: "Регион",
            revenue: "Выручка",
            target: "План",
            variance: "Отклонение",
            status: "Статус",
            rep: "Представитель",
            units: "Единицы",
            unit_price: "Цена за единицу",
            won: "Выиграно",
            open: "Открыто",
            at_risk: "Под угрозой",
            total: "Итого",
            average: "Среднее",
            chart_title: "Продажи за 3 квартал по месяцам",
            validation_title: "Недопустимый статус",
            validation_error: "Выберите Выиграно, Открыто или Под угрозой",
            north: "Север",
            south: "Юг",
            east: "Восток",
            rep_a: "Команда A",
            rep_b: "Команда B",
        },
        "ja" => FixtureStrings {
            summary: "概要",
            details: "詳細",
            month: "月",
            region: "地域",
            revenue: "売上",
            target: "目標",
            variance: "差異",
            status: "ステータス",
            rep: "担当",
            units: "数量",
            unit_price: "単価",
            won: "受注",
            open: "進行中",
            at_risk: "要注意",
            total: "合計",
            average: "平均",
            chart_title: "第3四半期の月別売上",
            validation_title: "無効なステータス",
            validation_error: "受注、進行中、または要注意を選択してください",
            north: "北",
            south: "南",
            east: "東",
            rep_a: "担当 A",
            rep_b: "担当 B",
        },
        "ko" => FixtureStrings {
            summary: "요약",
            details: "세부정보",
            month: "월",
            region: "지역",
            revenue: "매출",
            target: "목표",
            variance: "차이",
            status: "상태",
            rep: "담당자",
            units: "수량",
            unit_price: "단가",
            won: "수주",
            open: "진행 중",
            at_risk: "위험",
            total: "합계",
            average: "평균",
            chart_title: "3분기 월별 매출",
            validation_title: "잘못된 상태",
            validation_error: "수주, 진행 중 또는 위험을 선택하세요",
            north: "북부",
            south: "남부",
            east: "동부",
            rep_a: "담당 A",
            rep_b: "담당 B",
        },
        "zh-CN" => FixtureStrings {
            summary: "汇总",
            details: "明细",
            month: "月份",
            region: "地区",
            revenue: "收入",
            target: "目标",
            variance: "差异",
            status: "状态",
            rep: "负责人",
            units: "数量",
            unit_price: "单价",
            won: "已成交",
            open: "进行中",
            at_risk: "有风险",
            total: "合计",
            average: "平均",
            chart_title: "第三季度月度销售额",
            validation_title: "无效状态",
            validation_error: "请选择已成交、进行中或有风险",
            north: "北部",
            south: "南部",
            east: "东部",
            rep_a: "团队 A",
            rep_b: "团队 B",
        },
        _ => EN,
    }
}

/// Builds the exact-match translation table from the canonical English source
/// to the target locale. Formulas and untouched numeric cells never match.
fn translations(target: FixtureStrings) -> HashMap<&'static str, &'static str> {
    let mut map = HashMap::new();
    let pairs = [
        (EN.summary, target.summary),
        (EN.details, target.details),
        (EN.month, target.month),
        (EN.region, target.region),
        (EN.revenue, target.revenue),
        (EN.target, target.target),
        (EN.variance, target.variance),
        (EN.status, target.status),
        (EN.rep, target.rep),
        (EN.units, target.units),
        (EN.unit_price, target.unit_price),
        (EN.won, target.won),
        (EN.open, target.open),
        (EN.at_risk, target.at_risk),
        (EN.total, target.total),
        (EN.average, target.average),
        (EN.chart_title, target.chart_title),
        (EN.validation_title, target.validation_title),
        (EN.validation_error, target.validation_error),
        (EN.north, target.north),
        (EN.south, target.south),
        (EN.east, target.east),
        (EN.rep_a, target.rep_a),
        (EN.rep_b, target.rep_b),
    ];
    for (source, localized) in pairs {
        map.insert(source, localized);
    }
    map
}

fn tr(text: &str, map: &HashMap<&'static str, &'static str>) -> String {
    map.get(text).map(|value| (*value).to_string()).unwrap_or_else(|| text.to_string())
}

fn translate_cell_value(value: &mut Option<String>, map: &HashMap<&'static str, &'static str>) {
    if let Some(text) = value.clone() {
        let translated = tr(&text, map);
        if translated != text {
            *value = Some(translated);
        }
    }
}

fn translate_typed(typed: &mut Option<CellValue>, map: &HashMap<&'static str, &'static str>) {
    if let Some(CellValue::Text(text)) = typed.as_mut() {
        let source = text.clone();
        let translated = tr(&source, map);
        if translated != source {
            *text = translated;
        }
    }
}

/// Rewrites the visible strings of a canonical fixture workbook in place.
pub fn localize(sheet: &mut Spreadsheet, target: FixtureStrings) {
    if target == EN {
        return;
    }
    let map = translations(target);
    for worksheet in &mut sheet.worksheets {
        worksheet.name = tr(worksheet.name.as_str(), &map);
        for cell in worksheet.data.values_mut() {
            translate_cell_value(&mut cell.value, &map);
            translate_typed(&mut cell.typed, &map);
        }
        if let Some(tables) = worksheet.tables.as_mut() {
            for table in tables {
                if let Some(columns) = table.columns.as_mut() {
                    for column in columns {
                        *column = tr(column.as_str(), &map);
                    }
                }
            }
        }
        if let Some(filters) = worksheet.filters.as_mut() {
            for filter in filters.values_mut() {
                filter.values = filter
                    .values
                    .iter()
                    .map(|value| tr(value.as_str(), &map))
                    .collect();
                if let Some(condition) = filter.condition.as_mut() {
                    *condition = tr(condition.as_str(), &map);
                }
            }
        }
        if let Some(validations) = worksheet.validations.as_mut() {
            for rule in validations.values_mut() {
                if let Some(values) = rule.allowed_values.as_mut() {
                    for value in values {
                        *value = tr(value.as_str(), &map);
                    }
                }
                if let Some(title) = rule.error_title.as_mut() {
                    *title = tr(title.as_str(), &map);
                }
                translate_cell_value(&mut rule.error_message, &map);
                translate_cell_value(&mut rule.input_title, &map);
                translate_cell_value(&mut rule.input_message, &map);
            }
        }
        if let Some(charts) = worksheet.charts.as_mut() {
            for chart in charts {
                chart.title = tr(chart.title.as_str(), &map);
                for label in chart.labels.iter_mut() {
                    *label = tr(label.as_str(), &map);
                }
                for dataset in chart.datasets.iter_mut() {
                    dataset.label = tr(dataset.label.as_str(), &map);
                }
            }
        }
    }
}

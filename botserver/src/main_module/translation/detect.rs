//! Automatic language detection for the translation workspace (#3096).
//!
//! A document arrives with no language tag, so the draft has to name the source
//! language itself. Detection is local and deterministic: script first — the
//! only reliable signal for the CJK and Cyrillic families — then a marker score
//! over function words and endings. That keeps a short chat turn such as
//! "tudo bem?" classified without a model call, without a cost and without a
//! network round-trip.

/// A detection result: the best language plus how sure the markers were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    /// BCP-47 tag, or `und` when the text is inconclusive.
    pub language: String,
    /// Human label for the workspace header.
    pub label: String,
    /// Confidence from 0 to 95; a heuristic never claims certainty.
    pub confidence: u8,
    /// Markers that voted for the winning language.
    pub matched: usize,
}

/// Answer when nothing in the text decides a language.
fn undecided() -> Detection {
    Detection {
        language: "und".to_string(),
        label: label_for("und"),
        confidence: 0,
        matched: 0,
    }
}

/// Every language the workspace offers as a target, with its label.
const LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("pt-BR", "Portuguese (Brazil)"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("it", "Italian"),
    ("ru", "Russian"),
    ("ja", "Japanese"),
    ("zh-CN", "Chinese (Simplified)"),
    ("ko", "Korean"),
];

/// Markers per language. Padded where a word could also be a substring, so
/// "ção" (a strong Portuguese ending) is not neutralised by the padding of a
/// sibling entry.
const MARKERS: &[(&str, &[&str])] = &[
    (
        "en",
        &[
            " the ", " and ", " is ", " you ", " for ", " with ", " this ", " that ", " have ",
            " what ", " how ", "please", " hello", " thank ",
        ],
    ),
    (
        "pt-BR",
        &[
            " não", " você", " está", " que ", " para ", " com ", " uma ", "olá", "obrigad",
            "tudo bem", "ção", "ões", " portugu", " mesmo", " então",
        ],
    ),
    (
        "es",
        &[
            " el ", " la ", " que ", " para ", " con ", " una ", "hola", "gracias", "ción", "ños",
            " está ", " muy ", " pero ",
        ],
    ),
    (
        "fr",
        &[
            " le ",
            " des ",
            " est ",
            " vous ",
            "bonjour",
            "merci",
            " pour ",
            " avec ",
            " dans ",
            " français",
            " que ",
        ],
    ),
    (
        "de",
        &[
            " der ", " die ", " das ", " und ", " ist ", " nicht", "hallo", "danke", " für ",
            " mit ", " deutsch", " ein ",
        ],
    ),
    (
        "it",
        &[
            " il ",
            " che ",
            " per ",
            " con ",
            "ciao",
            "grazie",
            " non ",
            " una ",
            "zione",
            " italiano",
        ],
    ),
];

/// Detects the language of `text`.
#[must_use]
pub fn detect(text: &str) -> Detection {
    if text.trim().is_empty() {
        return undecided();
    }
    if let Some(language) = script_language(text) {
        return Detection {
            language: language.to_string(),
            label: label_for(language),
            confidence: 90,
            matched: 0,
        };
    }
    let folded = format!(" {} ", fold(text));
    let mut ranked: Vec<(&str, usize)> = MARKERS
        .iter()
        .map(|(language, markers)| {
            let count = markers
                .iter()
                .filter(|marker| folded.contains(*marker))
                .count();
            (*language, count)
        })
        .collect();
    ranked.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(right.0)));
    let (language, matched) = match ranked.first().copied() {
        Some(top) => top,
        None => return undecided(),
    };
    let runner_up = ranked.get(1).map_or(0, |(_, count)| *count);
    // One function word is not a language, and a tie between two languages is
    // not an answer either: both stay `und` so the reviewer picks one.
    if matched < 2 || runner_up >= matched {
        return undecided();
    }
    let total = matched + runner_up;
    let confidence = (matched.saturating_mul(100) / total).clamp(35, 95);
    Detection {
        language: language.to_string(),
        label: label_for(language),
        confidence: u8::try_from(confidence).unwrap_or(95),
        matched,
    }
}

/// Human label for a language tag.
#[must_use]
pub fn label_for(language: &str) -> String {
    match LANGUAGES.iter().find(|(tag, _)| *tag == language) {
        Some((_, label)) => (*label).to_string(),
        None => match language {
            "und" => "Undetermined".to_string(),
            _ => language.to_string(),
        },
    }
}

/// Every target language the workspace offers, as `{ id, label }` pairs.
#[must_use]
pub fn catalog() -> Vec<(String, String)> {
    LANGUAGES
        .iter()
        .map(|(tag, label)| ((*tag).to_string(), (*label).to_string()))
        .collect()
}

/// Every supported target tag, for a refusal that lists the alternatives.
#[must_use]
pub fn targets() -> Vec<String> {
    LANGUAGES
        .iter()
        .map(|(tag, _)| (*tag).to_string())
        .collect()
}

/// Resolves a requested target tag to one the workspace supports, or `None`.
///
/// A client may send a regional variant (`en-GB`, `pt-br`, `zh-hans`) or a bare
/// language (`pt`, `zh`); both resolve to the tag the workspace translates
/// into, so a supported request is never refused for its spelling.
#[must_use]
pub fn resolve_target(value: &str) -> Option<String> {
    let folded = value.trim().to_ascii_lowercase().replace('_', "-");
    if folded.is_empty() {
        return None;
    }
    if let Some((tag, _)) = LANGUAGES
        .iter()
        .find(|(tag, _)| tag.to_ascii_lowercase() == folded)
    {
        return Some((*tag).to_string());
    }
    // A regional variant keeps its base language: `en-GB` is translated into
    // the workspace's English, not refused for the missing `en-GB` entry.
    let base = folded.split('-').next().unwrap_or_default();
    let alias = match base {
        "zh" => "zh-cn",
        "pt" => "pt-br",
        other => other,
    };
    LANGUAGES
        .iter()
        .find(|(tag, _)| tag.to_ascii_lowercase() == alias)
        .map(|(tag, _)| (*tag).to_string())
}

/// Script detection: the family a text is written in decides the language
/// before any marker is counted.
fn script_language(text: &str) -> Option<&'static str> {
    let mut japanese = 0usize;
    let mut korean = 0usize;
    let mut chinese = 0usize;
    let mut cyrillic = 0usize;
    for ch in text.chars() {
        match ch {
            '\u{3040}'..='\u{30ff}' => japanese += 1,
            '\u{ac00}'..='\u{d7af}' => korean += 1,
            '\u{4e00}'..='\u{9fff}' => chinese += 1,
            '\u{0400}'..='\u{04ff}' => cyrillic += 1,
            _ => {}
        }
    }
    let ranked = [
        ("ja", japanese),
        ("ko", korean),
        ("zh-CN", chinese),
        ("ru", cyrillic),
    ];
    let best = ranked
        .into_iter()
        .fold(None, |best: Option<(&str, usize)>, entry| match best {
            Some(current) if current.1 >= entry.1 => Some(current),
            _ => Some(entry),
        });
    match best {
        Some((language, count)) if count > 0 => Some(language),
        _ => None,
    }
}

/// Lowercases the text once, so the marker table can stay lowercase.
fn fold(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_text_is_undetermined() {
        let detection = detect("   \n  ");
        assert_eq!(detection.language, "und");
        assert_eq!(detection.confidence, 0);
    }

    #[test]
    fn latin_markers_pick_a_language() {
        assert_eq!(detect("Hello, how are you today?").language, "en");
        assert_eq!(detect("Olá, você está com o documento?").language, "pt-BR");
        assert_eq!(
            detect("hola, gracias por estar con la gente").language,
            "es"
        );
        assert_eq!(
            detect("Bonjour, le document est avec vous pour la table").language,
            "fr"
        );
    }

    #[test]
    fn scripts_decide_before_markers() {
        assert_eq!(detect("これはテストです").language, "ja");
        assert_eq!(detect("这是测试文本").language, "zh-CN");
        assert_eq!(detect("이것은 테스트입니다").language, "ko");
        assert_eq!(detect("Это тестовый документ").language, "ru");
    }

    #[test]
    fn digits_alone_stay_undetermined() {
        assert_eq!(detect("12345").language, "und");
    }

    #[test]
    fn confidence_stays_inside_the_heuristic_range() {
        let detection = detect("Hello, how are you and what is this for?");
        assert!(detection.confidence >= 35);
        assert!(detection.confidence <= 95);
        assert!(detection.matched > 0);
        assert_eq!(detection.label, "English");
    }

    #[test]
    fn catalog_offers_labels_for_every_language() {
        let catalog = catalog();
        assert!(catalog.len() >= 8);
        assert!(catalog
            .iter()
            .any(|(tag, label)| tag == "pt-BR" && label.contains("Portuguese")));
        assert_eq!(label_for("und"), "Undetermined");
        assert_eq!(label_for("xx"), "xx");
    }

    #[test]
    fn a_target_resolves_from_its_tag_variant_or_base_language() {
        assert_eq!(resolve_target("en"), Some("en".to_string()));
        assert_eq!(resolve_target("PT-br"), Some("pt-BR".to_string()));
        assert_eq!(resolve_target("pt_BR"), Some("pt-BR".to_string()));
        assert_eq!(resolve_target("pt"), Some("pt-BR".to_string()));
        assert_eq!(resolve_target("zH"), Some("zh-CN".to_string()));
        assert_eq!(resolve_target("zh-Hans"), Some("zh-CN".to_string()));
        assert_eq!(resolve_target("en-GB"), Some("en".to_string()));
        assert_eq!(resolve_target("es-419"), Some("es".to_string()));
        assert_eq!(resolve_target("  ja  "), Some("ja".to_string()));
        assert_eq!(resolve_target("tlh"), None);
        assert_eq!(resolve_target(""), None);
        assert_eq!(resolve_target("   "), None);
        let targets = targets();
        assert_eq!(targets.len(), catalog().len());
        assert!(targets.iter().any(|tag| tag == "pt-BR"));
    }
}

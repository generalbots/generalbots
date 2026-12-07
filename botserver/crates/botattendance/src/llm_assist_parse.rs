//! One parser per assist feature, producing the DTOs the Suite panel reads.
//!
//! The models answer with a JSON object whose shape is described by the prompt
//! in [`crate::llm_assist_prompts`]. Small models routinely drift from it, so
//! every parser is tolerant: it accepts the documented key and the common
//! variants (`type`/`tip_type`, `text`/`content`, `summary`/`brief`), clamps
//! numbers into range and never fails — an answer that cannot be read yields an
//! empty result and the handler decides the fallback. That keeps one shape in
//! the codebase (`llm_assist_types`) instead of a second, incompatible one.

use serde_json::Value;

use crate::llm_assist_helpers::extract_json;
use crate::llm_assist_types::{
    AttendantTip, ConversationSummary, Emotion, SentimentAnalysis, SmartReply, TipType,
};

/// Parse the answer of the tips prompt into `AttendantTip`s.
pub fn parse_tips(response: &str) -> Vec<AttendantTip> {
    let Some(value) = json_value(response) else {
        return tips_from_lines(response);
    };
    let items = array_at(&value, "tips").unwrap_or_else(|| match value.as_array() {
        Some(items) => items.clone(),
        None => Vec::new(),
    });
    let tips: Vec<AttendantTip> = items.iter().filter_map(tip_from).collect();
    if tips.is_empty() {
        tips_from_lines(response)
    } else {
        tips
    }
}

/// Parse the answer of the polish prompt into the rewritten text and a list of
/// changes. A missing `polished` key keeps the attendant's original message.
pub fn parse_polish(response: &str, original: &str) -> (String, Vec<String>) {
    let Some(value) = json_value(response) else {
        return (original.to_string(), Vec::new());
    };
    let polished = text_at(&value, &["polished", "message", "text"])
        .filter(|text| !text.trim().is_empty())
        .unwrap_or_else(|| original.to_string());
    let changes = list_at(&value, &["changes", "suggestions"]);
    (polished, changes)
}

/// Parse the answer of the smart-replies prompt.
pub fn parse_smart_replies(response: &str) -> Vec<SmartReply> {
    let Some(value) = json_value(response) else {
        return Vec::new();
    };
    let items = array_at(&value, "replies").unwrap_or_else(|| match value.as_array() {
        Some(items) => items.clone(),
        None => Vec::new(),
    });
    items.iter().filter_map(reply_from).collect()
}

/// Parse the answer of the conversation-summary prompt.
pub fn parse_summary(response: &str) -> ConversationSummary {
    let Some(value) = json_value(response) else {
        return ConversationSummary {
            brief: first_line(response),
            sentiment_trend: "stable".to_string(),
            ..Default::default()
        };
    };
    ConversationSummary {
        brief: text_at(&value, &["brief", "summary"]).unwrap_or_else(|| first_line(response)),
        key_points: list_at(&value, &["key_points", "points"]),
        customer_needs: list_at(&value, &["customer_needs", "needs"]),
        unresolved_issues: list_at(&value, &["unresolved_issues", "issues"]),
        sentiment_trend: text_at(&value, &["sentiment_trend", "sentiment"])
            .unwrap_or_else(|| "stable".to_string()),
        recommended_action: text_at(&value, &["recommended_action", "action"]).unwrap_or_default(),
        message_count: 0,
        duration_minutes: 0,
    }
}

/// Parse the answer of the sentiment prompt.
pub fn parse_sentiment(response: &str) -> SentimentAnalysis {
    let Some(value) = json_value(response) else {
        return sentiment_from_words(response);
    };
    let overall = normalise_sentiment(
        text_at(&value, &["overall", "sentiment"])
            .unwrap_or_else(|| sentiment_from_words(response).overall),
    );
    let score = number_at(&value, &["score", "confidence"]).unwrap_or(0.0);
    SentimentAnalysis {
        overall: overall.clone(),
        score: score.clamp(-1.0, 1.0),
        emotions: emotions_at(&value),
        escalation_risk: text_at(&value, &["escalation_risk", "risk"])
            .unwrap_or_else(|| "low".to_string()),
        urgency: text_at(&value, &["urgency"]).unwrap_or_else(|| "normal".to_string()),
        emoji: text_at(&value, &["emoji"]).unwrap_or_else(|| emoji_for(&overall).to_string()),
    }
}

/// The JSON object (or array) embedded in a model answer, if any.
fn json_value(response: &str) -> Option<Value> {
    let candidate = extract_json(response);
    serde_json::from_str::<Value>(&candidate).ok()
}

fn tip_from(item: &Value) -> Option<AttendantTip> {
    let content = text_at(item, &["content", "text", "tip"])?;
    let content = content.trim().to_string();
    if content.is_empty() {
        return None;
    }
    Some(AttendantTip {
        tip_type: tip_type(text_at(item, &["type", "tip_type"]).as_deref()),
        content,
        confidence: number_at(item, &["confidence"])
            .unwrap_or(0.6)
            .clamp(0.0, 1.0),
        priority: number_at(item, &["priority"])
            .map(|value| value as i32)
            .unwrap_or(3),
    })
}

fn reply_from(item: &Value) -> Option<SmartReply> {
    let body = text_at(item, &["text", "content", "reply"])?;
    let body = body.trim().to_string();
    if body.is_empty() {
        return None;
    }
    Some(SmartReply {
        text: body,
        tone: text_at(item, &["tone"]).unwrap_or_else(|| "professional".to_string()),
        confidence: number_at(item, &["confidence"])
            .unwrap_or(0.6)
            .clamp(0.0, 1.0),
        category: text_at(item, &["category"]).unwrap_or_else(|| "answer".to_string()),
    })
}

fn tip_type(raw: Option<&str>) -> TipType {
    match raw
        .unwrap_or("general")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "intent" => TipType::Intent,
        "action" => TipType::Action,
        "warning" | "risk" | "escalation" => TipType::Warning,
        "knowledge" => TipType::Knowledge,
        "history" => TipType::History,
        _ => TipType::General,
    }
}

fn emotions_at(value: &Value) -> Vec<Emotion> {
    let Some(items) = value.get("emotions").and_then(Value::as_array) else {
        return list_at(value, &["key_emotions"])
            .into_iter()
            .map(|name| Emotion {
                name,
                intensity: 0.5,
            })
            .collect();
    };
    items
        .iter()
        .filter_map(|item| {
            let name = match item {
                Value::String(name) => name.clone(),
                other => text_at(other, &["name", "emotion"])?,
            };
            Some(Emotion {
                name,
                intensity: number_at(item, &["intensity", "score"])
                    .unwrap_or(0.5)
                    .clamp(0.0, 1.0),
            })
        })
        .collect()
}

fn normalise_sentiment(raw: String) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("pos") || lower.contains("happy") {
        "positive".to_string()
    } else if lower.contains("neg") || lower.contains("angry") || lower.contains("frustrat") {
        "negative".to_string()
    } else {
        "neutral".to_string()
    }
}

fn emoji_for(overall: &str) -> &'static str {
    match overall {
        "positive" => "\u{1f60a}",
        "negative" => "\u{1f61f}",
        _ => "\u{1f610}",
    }
}

fn sentiment_from_words(response: &str) -> SentimentAnalysis {
    let overall = normalise_sentiment(response.to_string());
    SentimentAnalysis {
        score: match overall.as_str() {
            "positive" => 0.5,
            "negative" => -0.5,
            _ => 0.0,
        },
        emoji: emoji_for(&overall).to_string(),
        overall,
        emotions: Vec::new(),
        escalation_risk: "low".to_string(),
        urgency: "normal".to_string(),
    }
}

/// A model that ignored the JSON contract usually still answered with bullets.
fn tips_from_lines(response: &str) -> Vec<AttendantTip> {
    response
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let body = line
                .strip_prefix("- ")
                .or_else(|| line.strip_prefix("* "))
                .or_else(|| line.strip_prefix("\u{2022} "))?
                .trim();
            if body.is_empty() {
                return None;
            }
            Some(AttendantTip {
                tip_type: TipType::General,
                content: body.to_string(),
                confidence: 0.5,
                priority: 3,
            })
        })
        .take(6)
        .collect()
}

fn first_line(response: &str) -> String {
    response
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("No summary available")
        .to_string()
}

fn array_at(value: &Value, key: &str) -> Option<Vec<Value>> {
    value.get(key).and_then(Value::as_array).cloned()
}

fn text_at(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .map(|text| text.trim().to_string())
}

fn number_at(value: &Value, keys: &[&str]) -> Option<f32> {
    keys.iter().find_map(|key| {
        let field = value.get(*key)?;
        field
            .as_f64()
            .or_else(|| {
                field
                    .as_str()
                    .and_then(|raw| raw.trim().parse::<f64>().ok())
            })
            .map(|number| number as f32)
    })
}

fn list_at(value: &Value, keys: &[&str]) -> Vec<String> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_array))
        .map(|items| {
            items
                .iter()
                .filter_map(|item| match item {
                    Value::String(text) => Some(text.trim().to_string()),
                    other => text_at(other, &["text", "content", "point"]),
                })
                .filter(|text| !text.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tips_read_the_documented_object() {
        let response = r#"Sure: {"tips": [{"type": "intent", "content": "Wants a refund", "confidence": 0.9, "priority": 1}]}"#;
        let tips = parse_tips(response);
        assert_eq!(tips.len(), 1);
        assert!(matches!(tips[0].tip_type, TipType::Intent));
        assert_eq!(tips[0].content, "Wants a refund");
    }

    #[test]
    fn tips_accept_a_bare_array_and_the_serialized_key() {
        let response =
            r#"[{"tip_type": "warning", "content": "Escalating", "confidence": 2, "priority": 1}]"#;
        let tips = parse_tips(response);
        assert_eq!(tips.len(), 1);
        assert!(matches!(tips[0].tip_type, TipType::Warning));
        assert_eq!(tips[0].confidence, 1.0, "confidence is clamped");
    }

    #[test]
    fn tips_fall_back_to_bullets() {
        let tips = parse_tips("Here are my tips:\n- Acknowledge the delay\n- Offer a date");
        assert_eq!(tips.len(), 2);
        assert_eq!(tips[1].content, "Offer a date");
        assert!(matches!(tips[0].tip_type, TipType::General));
    }

    #[test]
    fn polish_keeps_the_original_when_the_model_returns_nothing_useful() {
        let (polished, changes) = parse_polish("no json here", "oi, tudo bem?");
        assert_eq!(polished, "oi, tudo bem?");
        assert!(changes.is_empty());
    }

    #[test]
    fn polish_reads_text_and_changes() {
        let (polished, changes) = parse_polish(
            r#"{"polished": "Hello, how can I help?", "changes": ["Fixed grammar"]}"#,
            "hello how can i help",
        );
        assert_eq!(polished, "Hello, how can I help?");
        assert_eq!(changes, vec!["Fixed grammar".to_string()]);
    }

    #[test]
    fn smart_replies_read_text_or_content() {
        let replies = parse_smart_replies(
            r#"{"replies": [{"text": "Sure", "tone": "friendly", "confidence": 0.8, "category": "answer"}, {"content": "One moment"}]}"#,
        );
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0].text, "Sure");
        assert_eq!(replies[1].tone, "professional");
    }

    #[test]
    fn summary_reads_the_panel_fields() {
        let summary = parse_summary(
            r#"{"brief": "Refund request", "key_points": ["Late delivery"], "customer_needs": ["Refund"], "unresolved_issues": ["Refund not issued"], "sentiment_trend": "declining", "recommended_action": "Escalate"}"#,
        );
        assert_eq!(summary.brief, "Refund request");
        assert_eq!(summary.customer_needs, vec!["Refund".to_string()]);
        assert_eq!(summary.sentiment_trend, "declining");
        assert_eq!(summary.recommended_action, "Escalate");
    }

    #[test]
    fn summary_accepts_the_legacy_key_names() {
        let summary =
            parse_summary(r#"{"summary": "Chat about pricing", "sentiment": "positive"}"#);
        assert_eq!(summary.brief, "Chat about pricing");
        assert_eq!(summary.sentiment_trend, "positive");
    }

    #[test]
    fn sentiment_is_normalised_and_clamped() {
        let sentiment = parse_sentiment(
            r#"{"overall": "VERY NEGATIVE", "score": -4, "key_emotions": ["anger"], "escalation_risk": "high", "urgency": "urgent"}"#,
        );
        assert_eq!(sentiment.overall, "negative");
        assert_eq!(sentiment.score, -1.0);
        assert_eq!(sentiment.emotions.len(), 1);
        assert_eq!(sentiment.escalation_risk, "high");
    }

    #[test]
    fn sentiment_reads_the_written_answer_when_json_is_missing() {
        let sentiment = parse_sentiment("The customer sounds happy and grateful.");
        assert_eq!(sentiment.overall, "positive");
        assert_eq!(sentiment.urgency, "normal");
    }
}

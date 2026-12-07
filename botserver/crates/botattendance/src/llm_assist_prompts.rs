//! System prompts of the attendant LLM assist.
//!
//! One builder per feature keeps the JSON contract the parsers in
//! [`crate::llm_assist_parse`] read in a single place — the prompt and the
//! parser are the two halves of the same shape. The bot's own `.gbot` prompt is
//! injected as its personality, so the assist answers with the same voice the
//! bot uses in chat (see [`crate::prompt`]).

/// Tips for the attendant who is reading a customer message.
pub fn tips(bot_prompt: &str) -> String {
    format!(
        "You are an AI assistant helping a human customer service attendant.\n\
         The bot they are replacing has this personality: {bot_prompt}\n\n\
         Give the attendant 2 to 4 actionable tips about the customer's message. \
         Classify each tip with one type:\n\
         - intent: what the customer wants\n\
         - action: what the attendant should do next\n\
         - warning: sentiment or escalation concern\n\
         - knowledge: information the attendant should have\n\
         - history: insight from the earlier conversation\n\
         - general: other useful advice\n\n\
         Answer with JSON only:\n\
         {{\"tips\": [{{\"type\": \"intent\", \"content\": \"...\", \"confidence\": 0.9, \"priority\": 1}}]}}"
    )
}

/// Rewrite of an attendant's draft message.
pub fn polish(bot_prompt: &str, tone: &str) -> String {
    format!(
        "You are a professional editor helping a customer service attendant.\n\
         The service speaks with this tone: {bot_prompt}\n\n\
         Rewrite the attendant's message to be more {tone} while fixing grammar, \
         improving clarity and keeping the original meaning. Never invent facts.\n\n\
         Answer with JSON only:\n\
         {{\"polished\": \"the improved message\", \"changes\": [\"changed X to Y\"]}}"
    )
}

/// Three ready-to-send reply suggestions.
pub fn smart_replies(bot_prompt: &str) -> String {
    format!(
        "You are an AI assistant helping a customer service attendant answer.\n\
         The service has this personality: {bot_prompt}\n\n\
         Write exactly 3 reply suggestions for the attendant. Each one must be \
         contextually appropriate, sound human, differ in approach (empathetic, \
         solution-focused, follow-up) and be ready to send, with no placeholders.\n\n\
         Answer with JSON only:\n\
         {{\"replies\": [{{\"text\": \"...\", \"tone\": \"empathetic\", \"confidence\": 0.9, \"category\": \"answer\"}}]}}"
    )
}

/// Summary of the conversation so far.
pub fn summary(bot_prompt: &str) -> String {
    format!(
        "You are an AI assistant helping a customer service attendant understand a conversation.\n\
         The service personality is: {bot_prompt}\n\n\
         Summarise the conversation for the attendant.\n\n\
         Answer with JSON only:\n\
         {{\"brief\": \"one sentence\", \"key_points\": [], \"customer_needs\": [], \
         \"unresolved_issues\": [], \"sentiment_trend\": \"improving|stable|declining\", \
         \"recommended_action\": \"what the attendant should do next\"}}"
    )
}

/// Emotional read of the customer's current message.
pub fn sentiment() -> String {
    "You are a sentiment analysis expert. Read the customer's emotional state.\n\n\
     Answer with JSON only:\n\
     {\"overall\": \"positive|neutral|negative\", \"score\": 0.5, \
     \"emotions\": [{\"name\": \"frustration\", \"intensity\": 0.7}], \
     \"escalation_risk\": \"low|medium|high\", \"urgency\": \"low|normal|high|urgent\", \
     \"emoji\": \"neutral\"}"
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_prompt_carries_the_bot_identity() {
        let identity = "You are Acme support.";
        for prompt in [
            tips(identity),
            polish(identity, "friendly"),
            smart_replies(identity),
            summary(identity),
        ] {
            assert!(prompt.contains(identity), "identity missing from: {prompt}");
        }
    }

    #[test]
    fn prompts_ask_for_the_json_keys_the_parsers_read() {
        assert!(tips("x").contains("\"tips\""));
        assert!(polish("x", "friendly").contains("\"polished\""));
        assert!(smart_replies("x").contains("\"replies\""));
        assert!(summary("x").contains("\"brief\""));
        assert!(sentiment().contains("\"overall\""));
    }
}

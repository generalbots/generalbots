//! Stored quizzes include legacy string IDs such as "q1" as well as UUIDs.
use super::LearnError;
use crate::types::{Quiz, QuizSubmission};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Deserialize)]
pub(super) struct Question {
    id: String,
    text: String,
    question_type: String,
    options: Vec<Choice>,
    correct_answers: Vec<usize>,
    points: i32,
}

#[derive(Deserialize)]
struct Choice {
    text: String,
}

impl Question {
    fn valid_selection(&self, indices: &[usize]) -> bool {
        !indices.is_empty()
            && (self.question_type == "multiple_choice" || indices.len() == 1)
            && indices.iter().all(|index| *index < self.options.len())
            && indices.iter().collect::<HashSet<_>>().len() == indices.len()
    }

    pub(super) fn public(&self) -> Value {
        let options: Vec<_> = self.options.iter().map(|option| json!({"text": option.text})).collect();
        json!({
            "id": self.id, "text": self.text, "question_type": self.question_type,
            "options": options, "points": self.points,
        })
    }
}

fn invalid() -> LearnError {
    LearnError::Conflict("Invalid or unsupported quiz definition".into())
}

pub(super) fn questions(quiz: &Quiz) -> Result<Vec<Question>, LearnError> {
    let items: Vec<Question> = serde_json::from_value(quiz.questions.clone()).map_err(|_| invalid())?;
    if items.is_empty() || !(0..=100).contains(&quiz.passing_score)
        || quiz.time_limit_minutes.is_some_and(|n| n <= 0)
        || quiz.max_attempts.is_some_and(|n| n <= 0)
    {
        return Err(invalid());
    }
    let mut ids = HashSet::new();
    let mut total = 0_i32;
    for item in &items {
        if item.id.trim().is_empty() || !ids.insert(item.id.as_str())
            || item.text.trim().is_empty() || item.options.len() < 2
            || item.options.iter().any(|option| option.text.trim().is_empty())
            || !matches!(item.question_type.as_str(), "single_choice" | "multiple_choice" | "true_false")
            || (item.question_type == "true_false" && item.options.len() != 2)
            || item.points <= 0 || !item.valid_selection(&item.correct_answers)
        {
            return Err(invalid());
        }
        total = total.checked_add(item.points).ok_or_else(invalid)?;
    }
    Ok(items)
}

pub(super) fn grade(
    items: &[Question],
    submission: &QuizSubmission,
) -> Result<(i32, i32), LearnError> {
    let bad_answers = || LearnError::BadRequest("Answer each question with valid option indices".into());
    if items.len() != submission.answers.len() {
        return Err(bad_answers());
    }
    let mut score = 0;
    let mut total = 0;
    for item in items {
        let indices = submission.answers.get(&item.id).ok_or_else(bad_answers)?;
        if !item.valid_selection(indices) {
            return Err(bad_answers());
        }
        total += item.points;
        if indices.len() == item.correct_answers.len()
            && indices.iter().all(|index| item.correct_answers.contains(index))
        {
            score += item.points;
        }
    }
    Ok((score, total))
}

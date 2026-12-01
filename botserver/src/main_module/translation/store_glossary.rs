//! Glossaries and their terms (#3096).
//!
//! A glossary belongs to one account: only the owner can read or extend it, and
//! only the owner's drafts may select it. Terms are stored flat so the workspace
//! can enforce them without a join at translation time, and a job's terms are
//! loaded once per run — including the per-request overrides, which never touch
//! the stored glossary.

use diesel::prelude::*;
use diesel::sql_types::{Integer, Text};
use diesel::PgConnection;
use uuid::Uuid;

use super::store::parse_uuid;
use super::types::Glossary;

/// A glossary upload, ready to persist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewGlossary {
    pub owner_id: String,
    pub name: String,
    pub description: String,
    pub terms: Vec<super::glossary::GlossaryTerm>,
}

/// Most terms one upload may add, matching the parser's own limit.
pub const MAX_TERMS: usize = 500;

/// Creates a glossary and its terms.
pub fn insert_glossary(
    conn: &mut PgConnection,
    glossary: &NewGlossary,
) -> Result<String, diesel::result::Error> {
    let id = diesel::sql_query(
        "INSERT INTO translation_glossaries (owner_id, name, description, term_count) \
         VALUES ($1, $2, $3, $4) RETURNING id::text AS id",
    )
    .bind::<Text, _>(&glossary.owner_id)
    .bind::<Text, _>(&glossary.name)
    .bind::<Text, _>(&glossary.description)
    .bind::<Integer, _>(i32::try_from(glossary.terms.len()).unwrap_or(i32::MAX))
    .get_result::<IdRow>(conn)?
    .id;
    for term in &glossary.terms {
        diesel::sql_query(
            "INSERT INTO translation_terms (glossary_id, source_text, target_text, note, \
             case_sensitive) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind::<diesel::sql_types::Uuid, _>(parse_uuid(&id)?)
        .bind::<Text, _>(&term.source)
        .bind::<Text, _>(&term.target)
        .bind::<Text, _>(&term.note)
        .bind::<diesel::sql_types::Bool, _>(term.case_sensitive)
        .execute(conn)?;
    }
    Ok(id)
}

/// How many of the requested glossaries the caller owns. A draft may only
/// reference glossaries it owns, so a request naming somebody else's glossary
/// answers 400 instead of silently ignoring it.
pub fn count_owned(
    conn: &mut PgConnection,
    owner_id: &str,
    ids: &[String],
) -> Result<usize, diesel::result::Error> {
    let mut owned = 0usize;
    for id in ids {
        let glossary = match Uuid::parse_str(id) {
            Ok(glossary) => glossary,
            Err(_) => continue,
        };
        let found = diesel::sql_query(
            "SELECT id::text AS id FROM translation_glossaries WHERE id = $1 AND owner_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(glossary)
        .bind::<Text, _>(owner_id)
        .get_result::<IdRow>(conn)
        .optional()?;
        if found.is_some() {
            owned += 1;
        }
    }
    Ok(owned)
}

/// Glossaries this account may use, with their terms.
pub fn load_glossaries(
    conn: &mut PgConnection,
    owner_id: &str,
) -> Result<Vec<Glossary>, diesel::result::Error> {
    let glossaries = diesel::sql_query(
        "SELECT id::text AS id, name, description, updated_at::text AS updated_at \
         FROM translation_glossaries WHERE owner_id = $1 ORDER BY updated_at DESC",
    )
    .bind::<Text, _>(owner_id)
    .load::<GlossaryRow>(conn)?;
    let mut out: Vec<Glossary> = Vec::with_capacity(glossaries.len());
    for glossary in glossaries {
        let terms = load_terms(conn, &glossary.id)?;
        out.push(Glossary {
            id: glossary.id,
            name: glossary.name,
            description: glossary.description,
            updated_at: glossary.updated_at,
            terms,
        });
    }
    Ok(out)
}

/// Terms of the glossaries a job selected, overrides last so they win.
pub fn load_job_terms(
    conn: &mut PgConnection,
    owner_id: &str,
    glossary_ids: &[String],
    overrides: &[super::glossary::GlossaryTerm],
) -> Result<Vec<super::glossary::GlossaryTerm>, diesel::result::Error> {
    let mut terms: Vec<super::glossary::GlossaryTerm> = Vec::new();
    for id in glossary_ids {
        let glossary = parse_uuid(id)?;
        let rows = diesel::sql_query(
            "SELECT t.source_text AS source, t.target_text AS target, t.note, t.case_sensitive \
             FROM translation_terms t JOIN translation_glossaries g ON g.id = t.glossary_id \
             WHERE t.glossary_id = $1 AND g.owner_id = $2 \
             ORDER BY t.source_text LIMIT $3",
        )
        .bind::<diesel::sql_types::Uuid, _>(glossary)
        .bind::<Text, _>(owner_id)
        .bind::<Integer, _>(i32::try_from(MAX_TERMS).unwrap_or(i32::MAX))
        .load::<TermRow>(conn)?;
        terms.extend(rows.into_iter().map(TermRow::into_term));
    }
    terms.extend(overrides.iter().cloned());
    Ok(terms)
}

/// Terms of one glossary.
pub fn load_terms(
    conn: &mut PgConnection,
    glossary_id: &str,
) -> Result<Vec<super::glossary::GlossaryTerm>, diesel::result::Error> {
    let glossary = parse_uuid(glossary_id)?;
    let rows = diesel::sql_query(
        "SELECT source_text AS source, target_text AS target, note, case_sensitive \
         FROM translation_terms WHERE glossary_id = $1 ORDER BY source_text LIMIT $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(glossary)
    .bind::<Integer, _>(i32::try_from(MAX_TERMS).unwrap_or(i32::MAX))
    .load::<TermRow>(conn)?;
    Ok(rows.into_iter().map(TermRow::into_term).collect())
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = Text)]
    id: String,
}

#[derive(QueryableByName)]
struct GlossaryRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    description: String,
    #[diesel(sql_type = Text)]
    updated_at: String,
}

#[derive(QueryableByName)]
struct TermRow {
    #[diesel(sql_type = Text)]
    source: String,
    #[diesel(sql_type = Text)]
    target: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<Text>)]
    note: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    case_sensitive: bool,
}

impl TermRow {
    fn into_term(self) -> super::glossary::GlossaryTerm {
        super::glossary::GlossaryTerm {
            source: self.source,
            target: self.target,
            note: self.note.unwrap_or_else(Default::default),
            case_sensitive: self.case_sensitive,
        }
    }
}

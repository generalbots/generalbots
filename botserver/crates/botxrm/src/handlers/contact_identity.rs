//! Explicit People directory matching. A mailbox can belong to multiple people.

use diesel::dsl::sql;
use diesel::prelude::*;
use diesel::sql_types::{Array, Bool, Text};
use diesel::OptionalExtension;
use serde::Deserialize;
use uuid::Uuid;

use crate::models::XrmContact;
use crate::requests::CreateContactRequest;
use crate::schema::xrm_contacts;

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ContactDedupe {
    #[default]
    Email,
    Person,
}

#[derive(Default, Deserialize)]
pub struct CreateContactQuery {
    #[serde(default)]
    pub(super) dedupe: ContactDedupe,
}

fn normalized_name(value: Option<&str>) -> String {
    value
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(super) fn normalized_email(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|email| !email.is_empty())
        .map(str::to_lowercase)
}

fn normalized_phones(phone: Option<&str>, mobile: Option<&str>) -> Vec<String> {
    let mut result: Vec<String> = [phone, mobile]
        .into_iter()
        .flatten()
        .map(|value| value.chars().filter(char::is_ascii_digit).collect::<String>())
        .filter(|value| !value.is_empty())
        .collect();
    result.sort_unstable();
    result.dedup();
    result
}

pub(super) fn find_person(
    conn: &mut PgConnection,
    branch_id: Uuid,
    request: &CreateContactRequest,
    email: Option<&str>,
) -> QueryResult<Option<XrmContact>> {
    let first = normalized_name(request.first_name.as_deref());
    let last = normalized_name(request.last_name.as_deref());
    let email = email.unwrap_or_default();
    let phones = normalized_phones(request.phone.as_deref(), request.mobile.as_deref());
    if (first.is_empty() && last.is_empty()) || (email.is_empty() && phones.is_empty()) {
        return Ok(None);
    }
    // Compare the full normalized signature within the authenticated branch.
    // The entire phone set must agree, including when either number is absent.
    xrm_contacts::table
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .filter(
            sql::<Bool>("lower(btrim(regexp_replace(coalesce(first_name, ''), '[[:space:]]+', ' ', 'g'))) = ")
                .bind::<Text, _>(first),
        )
        .filter(
            sql::<Bool>("lower(btrim(regexp_replace(coalesce(last_name, ''), '[[:space:]]+', ' ', 'g'))) = ")
                .bind::<Text, _>(last),
        )
        .filter(
            sql::<Bool>("lower(regexp_replace(coalesce(email, ''), '^[[:space:]]+|[[:space:]]+$', '', 'g')) = ")
                .bind::<Text, _>(email),
        )
        .filter(sql::<Bool>(
            "ARRAY(SELECT DISTINCT normalized FROM unnest(ARRAY[
                regexp_replace(coalesce(phone, ''), '[^0-9]', '', 'g'),
                regexp_replace(coalesce(mobile, ''), '[^0-9]', '', 'g')
             ]) AS row_phone(normalized) WHERE normalized <> '' ORDER BY normalized) = ",
        ).bind::<Array<Text>, _>(phones))
        .order(xrm_contacts::id.asc())
        .first::<XrmContact>(conn)
        .optional()
}

#[cfg(test)]
mod tests {
    use super::{normalized_email, normalized_name, normalized_phones};

    #[test]
    fn email_storage_and_matching_share_the_trimmed_case_folded_value() {
        assert_eq!(normalized_email(Some("  Ana@Example.Test  ")), Some("ana@example.test".to_string()));
        assert_eq!(normalized_email(Some("   ")), None);
        assert_eq!(normalized_email(None), None);
    }

    #[test]
    fn identity_components_ignore_formatting_but_keep_distinct_numbers() {
        assert_eq!(normalized_name(Some("  Ana   LAGO ")), "ana lago");
        assert_eq!(
            normalized_phones(Some("+55 (11) 123-456"), Some("5511123456")),
            vec!["5511123456"]
        );
        assert_ne!(
            normalized_phones(Some("11002"), None),
            normalized_phones(Some("11008"), None)
        );
    }
}

//! Public routing information inside a Cloud login return path (#4241).
use super::safe_public_query_value;

pub(super) fn public_return_path(value: &str) -> Option<String> {
    let base = url::Url::parse("https://cloud.invalid/").ok()?;
    let target = base.join(value).ok()?;
    let path = target.path();
    if target.origin() != base.origin() || path.starts_with("//") {
        return None;
    }

    let mut query = url::form_urlencoded::Serializer::new(String::new());
    let mut seen = std::collections::HashSet::new();
    for (key, field) in target.query_pairs() {
        let allowed = match key.as_ref() {
            "provider" | "offer" | "plan" | "template" | "locale" | "embedded" | "ref"
            | "campaign" | "source" => safe_public_query_value(&key, &field),
            "new" => path == "/dashboard" && field == "bot",
            "app" | "project" | "bot" | "run_id" | "vibe" if path == "/suite/desktop.html" => {
                !field.is_empty()
                    && field.len() <= 160
                    && field
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
            }
            _ => false,
        };
        if allowed && seen.insert(key.clone()) {
            query.append_pair(&key, &field);
        }
    }
    let query = query.finish();
    Some(if query.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{query}")
    })
}

#[cfg(test)]
mod tests {
    use super::super::filtered_public_query;

    #[test]
    fn return_links_drop_private_fields_fragments_and_recursion() {
        let encoded = url::form_urlencoded::Serializer::new(String::new())
            .append_pair(
                "redirect",
                "/dashboard?new=bot&offer=std&token=private&redirect=/private#private",
            )
            .append_pair(
                "return_to",
                "/suite/desktop.html?app=vibe&run_id=run-1&email=private",
            )
            .finish();
        assert_eq!(
            filtered_public_query(Some(&encoded)).as_deref(),
            Some("redirect=%2Fdashboard%3Fnew%3Dbot%26offer%3Dstd&return_to=%2Fsuite%2Fdesktop.html%3Fapp%3Dvibe%26run_id%3Drun-1")
        );
        assert_eq!(
            filtered_public_query(Some("redirect=/a/..//other.test")),
            None
        );
    }
}

//! Select a Directory subject for an exact, verified email address.
//! This lookup identifies the account. Only a successful password check
//! against that same subject can authenticate it.

use serde_json::Value;

fn verified_subject(response: &Value, email: &str) -> Option<String> {
    let [user] = response.get("result")?.as_array()?.as_slice() else {
        return None;
    };
    if let Some(total) = response.pointer("/details/totalResult") {
        if total.as_str() != Some("1") && total.as_u64() != Some(1) {
            return None;
        }
    }
    let address = user.pointer("/human/email")?;
    if address.get("isEmailVerified")?.as_bool() != Some(true)
        || !address.get("email")?.as_str()?.eq_ignore_ascii_case(email)
    {
        return None;
    }
    let id = user.get("id")?.as_str()?;
    (!id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_digit()))
        .then(|| id.to_owned())
}

pub(super) async fn lookup(
    client: &reqwest::Client,
    url: &str,
    token: &str,
    host: Option<&str>,
    email: &str,
) -> Option<String> {
    let mut req = client
        .post(format!("{url}/management/v1/users/_search"))
        .bearer_auth(token)
        .timeout(std::time::Duration::from_secs(5))
        .json(&serde_json::json!({
            "query": {"limit": 2},
            "queries": [{"emailQuery": {
                "emailAddress": email, "method": "TEXT_QUERY_METHOD_EQUALS"
            }}]
        }));
    if let Some(host) = host {
        req = req.header("Host", host);
    }
    let reply = req.send().await.ok()?.error_for_status().ok()?;
    verified_subject(&reply.json::<Value>().await.ok()?, email)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_unique_verified_exact_addresses_can_select_a_subject() {
        let email = "fixture@example.test";
        let user = json!({"id":"123","human":{"email":{"email":email,"isEmailVerified":true}}});
        let mut result = json!({"result":[user]});
        assert_eq!(verified_subject(&result, email).as_deref(), Some("123"));
        assert_eq!(verified_subject(&result, "other@example.test"), None);
        assert_eq!(verified_subject(&json!({"result":[user,user]}), email), None);
        assert_eq!(verified_subject(&json!({"result":[user],"details":{"totalResult":"2"}}), email), None);
        result["result"][0]["human"]["email"]["isEmailVerified"] = json!(false);
        assert_eq!(verified_subject(&result, email), None);
    }
}

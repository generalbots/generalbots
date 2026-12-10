use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimUser {
    pub schemas: Vec<String>,
    pub id: Option<String>,
    #[serde(default, rename = "externalId")]
    pub external_id: Option<String>,
    #[serde(rename = "userName")]
    pub user_name: String,
    /// RFC 7643 `name` object (`givenName`/`familyName`). IdPs send the
    /// components nested; the flat aliases below keep older payloads readable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<ScimName>,
    #[serde(default, rename = "familyName", skip_serializing_if = "Option::is_none")]
    pub family_name: Option<String>,
    #[serde(default, rename = "givenName", skip_serializing_if = "Option::is_none")]
    pub given_name: Option<String>,
    #[serde(default, rename = "displayName", skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default = "default_true")]
    pub active: bool,
    #[serde(rename = "emails", default)]
    pub emails: Vec<ScimEmail>,
    #[serde(rename = "phoneNumbers", default)]
    pub phone_numbers: Vec<ScimPhone>,
    #[serde(rename = "photos", default)]
    pub photos: Vec<ScimPhoto>,
    #[serde(rename = "groups", default)]
    pub groups: Vec<ScimGroupRef>,
    #[serde(rename = "meta", default)]
    pub meta: Option<ScimMeta>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimName {
    #[serde(default, rename = "givenName")]
    pub given_name: Option<String>,
    #[serde(default, rename = "familyName")]
    pub family_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimEmail {
    pub value: String,
    #[serde(rename = "type")]
    pub email_type: Option<String>,
    #[serde(default)]
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimPhone {
    pub value: String,
    #[serde(rename = "type")]
    pub phone_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimPhoto {
    pub value: String,
    #[serde(rename = "type")]
    pub photo_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimGroupRef {
    pub value: String,
    #[serde(rename = "$ref")]
    pub reference: Option<String>,
    pub display: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimMeta {
    pub resource_type: String,
    pub created: Option<String>,
    pub last_modified: Option<String>,
    pub location: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimGroup {
    #[serde(default)]
    pub schemas: Vec<String>,
    pub id: Option<String>,
    #[serde(default, rename = "externalId")]
    pub external_id: Option<String>,
    #[serde(rename = "displayName")]
    pub display_name: String,
    #[serde(rename = "members", default)]
    pub members: Vec<ScimMember>,
    #[serde(rename = "meta", default)]
    pub meta: Option<ScimMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimMember {
    pub value: String,
    #[serde(default, rename = "$ref")]
    pub reference: Option<String>,
    #[serde(default)]
    pub display: Option<String>,
    #[serde(default, rename = "type")]
    pub member_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimListResponse {
    pub schemas: Vec<String>,
    pub total_results: u32,
    pub start_index: u32,
    pub items_per_page: u32,
    pub resources: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimError {
    pub schemas: Vec<String>,
    pub scim_type: Option<String>,
    pub detail: String,
    pub status: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScimPatchOp {
    pub schemas: Vec<String>,
    pub operations: Vec<ScimPatchOperation>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScimPatchOperation {
    pub op: String,
    pub path: Option<String>,
    pub value: serde_json::Value,
}

impl ScimUser {
    /// Builds a SCIM user from either Zitadel response shape:
    /// - v1 Management search: `userName`, `human.profile`, `human.email`;
    /// - v2 GetUser: `user.username`, `user.human.profile`, `user.human.email`.
    pub fn from_zitadel_user(user: &serde_json::Value, groups: Vec<ScimGroupRef>) -> Self {
        let user = user.get("user").unwrap_or(user);
        let user_name = user
            .get("userName")
            .or_else(|| user.get("username"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let human = user.get("human");
        let profile = human
            .and_then(|h| h.get("profile"))
            .or_else(|| user.get("profile"));

        let family_name = profile
            .and_then(|p| p.get("familyName"))
            .and_then(|v| v.as_str())
            .map(String::from);
        let given_name = profile
            .and_then(|p| p.get("givenName"))
            .and_then(|v| v.as_str())
            .map(String::from);
        let display_name = profile
            .and_then(|p| p.get("displayName"))
            .and_then(|v| v.as_str())
            .or_else(|| user.get("displayName").and_then(|v| v.as_str()))
            .map(String::from);

        // `human.email` is a single object in both wire shapes; the array form
        // is accepted too so a future/alternate response still maps.
        let mut emails = Vec::new();
        if let Some(email) = human
            .and_then(|h| h.get("email"))
            .or_else(|| user.get("email"))
        {
            if let Some(value) = email.get("email").and_then(|v| v.as_str()) {
                emails.push(ScimEmail {
                    value: value.to_string(),
                    email_type: Some("work".to_string()),
                    primary: true,
                });
            }
        }
        if emails.is_empty() {
            if let Some(array) = user.get("emails").and_then(|e| e.as_array()) {
                emails = array
                    .iter()
                    .filter_map(|e| {
                        Some(ScimEmail {
                            value: e.get("value")?.as_str()?.to_string(),
                            email_type: e.get("type").and_then(|t| t.as_str()).map(String::from),
                            primary: e.get("primary").and_then(|p| p.as_bool()).unwrap_or(false),
                        })
                    })
                    .collect();
            }
        }

        let state = user
            .get("state")
            .and_then(|s| s.as_str())
            .unwrap_or("active");
        let active = !state.eq_ignore_ascii_case("USER_STATE_INACTIVE")
            && !state.eq_ignore_ascii_case("inactive");

        ScimUser {
            schemas: vec![
                "urn:ietf:params:scim:schemas:core:2.0:User".to_string(),
                "urn:ietf:params:scim:schemas:extension:enterprise:2.0:User".to_string(),
            ],
            id: user
                .get("userId")
                .or_else(|| user.get("id"))
                .and_then(|v| v.as_str())
                .map(String::from),
            external_id: user.get("id").and_then(|v| v.as_str()).map(String::from),
            user_name,
            name: Some(ScimName { given_name, family_name }),
            family_name: None,
            given_name: None,
            display_name,
            active,
            emails,
            phone_numbers: vec![],
            photos: vec![],
            groups,
            meta: Some(ScimMeta {
                resource_type: "User".to_string(),
                created: user
                    .get("creationDate")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                last_modified: user
                    .get("changeDate")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                location: None,
                version: None,
            }),
        }
    }

    /// The Zitadel v2 UserService body (`POST /v2/users/human`,
    /// `PUT /v2/users/human/{id}`).
    pub fn to_zitadel_json(&self) -> serde_json::Value {
        let given_name = self
            .name
            .as_ref()
            .and_then(|n| n.given_name.as_ref())
            .or(self.given_name.as_ref());
        let family_name = self
            .name
            .as_ref()
            .and_then(|n| n.family_name.as_ref())
            .or(self.family_name.as_ref());

        let mut profile = serde_json::Map::new();
        if let Some(gn) = given_name {
            profile.insert("givenName".to_string(), serde_json::json!(gn));
        }
        if let Some(fn_) = family_name {
            profile.insert("familyName".to_string(), serde_json::json!(fn_));
        }
        if let Some(dn) = self.display_name.as_ref() {
            profile.insert("displayName".to_string(), serde_json::json!(dn));
        }

        let mut body = serde_json::Map::new();
        body.insert(
            "username".to_string(),
            serde_json::json!(self.user_name),
        );
        body.insert("profile".to_string(), serde_json::Value::Object(profile));
        if let Some(e) = self.emails.first() {
            body.insert(
                "email".to_string(),
                serde_json::json!({
                    "email": e.value,
                    // #2848: SCIM has no verified-email assertion. Never let a
                    // SCIM caller mint a pre-verified Zitadel user.
                    "isVerified": false,
                }),
            );
        }
        serde_json::Value::Object(body)
    }
}

impl ScimGroup {
    pub fn from_metadata(key: &str, value: &serde_json::Value, members: Vec<ScimMember>) -> Self {
        let display_name = value.get("name")
            .and_then(|n| n.as_str())
            .unwrap_or(key)
            .to_string();

        ScimGroup {
            schemas: vec!["urn:ietf:params:scim:schemas:core:2.0:Group".to_string()],
            id: Some(key.to_string()),
            external_id: None,
            display_name,
            members,
            meta: Some(ScimMeta {
                resource_type: "Group".to_string(),
                created: value.get("created_at").and_then(|v| v.as_str()).map(String::from),
                last_modified: value.get("updated_at").and_then(|v| v.as_str()).map(String::from),
                location: None,
                version: None,
            }),
        }
    }
}

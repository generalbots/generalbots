//! Authenticated Cloud JSON endpoints for additional-bot creation (#4232).

use super::*;
use crate::bot_create::{
    accept_bot_creation, get_creation, list_creations, load_creation_context,
    storage::OcBotStorage, BotCreateError, BotCreateRequest,
};

fn storage_for(service: &Arc<SaasService>) -> Arc<dyn crate::bot_create::BotStorage> {
    Arc::new(OcBotStorage::new(service.config.clone()))
}

/// `GET /api/cloud/bots/create-context`
pub(crate) async fn get_bot_create_context(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Json<crate::bot_create::CreationContext>, BotCreateError> {
    let context = load_creation_context(&service, &headers).await?;
    Ok(Json(context))
}

/// `POST /api/cloud/bots`
pub(crate) async fn create_bot_json(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<BotCreateRequest>,
) -> Result<Response, BotCreateError> {
    let storage = storage_for(&service);
    let outcome = accept_bot_creation(&service, storage, &headers, body).await?;
    Ok((outcome.status, Json(outcome.response)).into_response())
}

/// `GET /api/cloud/bots/creations/:creation_id`
pub(crate) async fn get_bot_creation(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(creation_id): Path<Uuid>,
) -> Result<Json<crate::bot_create::BotCreation>, BotCreateError> {
    let storage = storage_for(&service);
    let creation = get_creation(&service, storage, &headers, creation_id).await?;
    Ok(Json(creation))
}

/// `GET /api/cloud/bots/creations`
pub(crate) async fn list_bot_creations(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, BotCreateError> {
    let storage = storage_for(&service);
    let creations = list_creations(&service, storage, &headers).await?;
    Ok(Json(serde_json::json!({ "creations": creations })))
}

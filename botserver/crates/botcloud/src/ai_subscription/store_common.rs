use crate::ai_subscription::errors::AiSubscriptionError;
use botlib::db_pool::DbPool;
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, PooledConnection};
use serde::de::DeserializeOwned;
use serde_json::Value;
use uuid::Uuid;

pub(crate) type PooledConn = PooledConnection<ConnectionManager<PgConnection>>;

#[derive(QueryableByName)]
pub(crate) struct JsonRow {
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    pub body: Value,
}

#[derive(QueryableByName)]
pub(crate) struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
}

pub(crate) fn open_conn(pool: &DbPool) -> Result<PooledConn, AiSubscriptionError> {
    pool.get().map_err(|error| {
        tracing::error!(error = %error, "AI subscription connection pool failure");
        AiSubscriptionError::Storage("pool")
    })
}

pub(crate) fn decode_json<T: DeserializeOwned>(
    value: Value,
    context: &'static str,
) -> Result<T, AiSubscriptionError> {
    serde_json::from_value(value).map_err(|error| {
        tracing::error!(error = %error, context, "AI subscription JSON decode failed");
        AiSubscriptionError::Storage(context)
    })
}

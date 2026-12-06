use super::*;

impl std::fmt::Debug for SessionManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionManager")
            .field("pool", &"Pool<PgConnection>")
            .field("state", &self.state)
            .field("redis", &self.redis.is_some())
            .finish()
    }
}

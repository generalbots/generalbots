//! Child-object → owning project resolution (GHSA-rp5g-2pq5-ghh7).
//!
//! Clips, layers, audio tracks, keyframes and exports are addressed by their
//! own id on several routes. The caller is authorized through the project that
//! owns the child, because that project carries the tenant and creator the
//! scope is built from. A child that does not exist and a child of a foreign
//! project both answer `NotFound`, so the API never confirms that a foreign id
//! exists.
//!
//! The methods return the owning project id: callers that need it (the
//! transition handler checks two clips) get it without a second query.

use diesel::prelude::*;
use uuid::Uuid;

use crate::engine::{ProjectScope, VideoEngine};
use crate::schema::*;

impl VideoEngine {
    /// Owning project of a clip the caller owns.
    pub async fn owned_project_of_clip(
        &self,
        scope: &ProjectScope,
        clip_id: Uuid,
    ) -> Result<Uuid, diesel::result::Error> {
        let project_id: Uuid = {
            let mut conn = self.get_conn()?;
            video_clips::table
                .find(clip_id)
                .select(video_clips::project_id)
                .first(&mut conn)?
        };
        self.load_owned_project(scope, project_id).await?;
        Ok(project_id)
    }

    /// Owning project of a layer the caller owns.
    pub async fn owned_project_of_layer(
        &self,
        scope: &ProjectScope,
        layer_id: Uuid,
    ) -> Result<Uuid, diesel::result::Error> {
        let project_id: Uuid = {
            let mut conn = self.get_conn()?;
            video_layers::table
                .find(layer_id)
                .select(video_layers::project_id)
                .first(&mut conn)?
        };
        self.load_owned_project(scope, project_id).await?;
        Ok(project_id)
    }

    /// Owning project of an audio track the caller owns.
    pub async fn owned_project_of_audio_track(
        &self,
        scope: &ProjectScope,
        track_id: Uuid,
    ) -> Result<Uuid, diesel::result::Error> {
        let project_id: Uuid = {
            let mut conn = self.get_conn()?;
            video_audio_tracks::table
                .find(track_id)
                .select(video_audio_tracks::project_id)
                .first(&mut conn)?
        };
        self.load_owned_project(scope, project_id).await?;
        Ok(project_id)
    }

    /// Owning project of a keyframe the caller owns (keyframe → layer →
    /// project, the two joins the `video_keyframes` schema declares).
    pub async fn owned_project_of_keyframe(
        &self,
        scope: &ProjectScope,
        keyframe_id: Uuid,
    ) -> Result<Uuid, diesel::result::Error> {
        let project_id: Uuid = {
            let mut conn = self.get_conn()?;
            let layer_id: Uuid = video_keyframes::table
                .find(keyframe_id)
                .select(video_keyframes::layer_id)
                .first(&mut conn)?;
            video_layers::table
                .find(layer_id)
                .select(video_layers::project_id)
                .first(&mut conn)?
        };
        self.load_owned_project(scope, project_id).await?;
        Ok(project_id)
    }

    /// Owning project of an export the caller owns.
    pub async fn owned_project_of_export(
        &self,
        scope: &ProjectScope,
        export_id: Uuid,
    ) -> Result<Uuid, diesel::result::Error> {
        let project_id: Uuid = {
            let mut conn = self.get_conn()?;
            video_exports::table
                .find(export_id)
                .select(video_exports::project_id)
                .first(&mut conn)?
        };
        self.load_owned_project(scope, project_id).await?;
        Ok(project_id)
    }
}

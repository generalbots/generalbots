use crate::minutes::types::{SpeakerEntry, Transcription, TranscriptionSegment};
use crate::stt::SttEndpoint;
use anyhow::{anyhow, Result};
use chrono::Utc;
use log::info;
use uuid::Uuid;

/// Turns a finished meeting recording into a transcript through BotModels.
pub struct RealSttTranscriber;

impl RealSttTranscriber {
    /// `audio` is the recording read from Drive; `duration_seconds` comes from
    /// the recording row so the single segment covers the real length instead
    /// of a made-up timestamp.
    pub async fn transcribe(
        audio: &[u8],
        upload_name: &str,
        language: Option<&str>,
        duration_seconds: Option<f64>,
        endpoint: &SttEndpoint,
    ) -> Result<Transcription> {
        info!(
            "Transcribing {} bytes via botmodels STT at {}",
            audio.len(),
            endpoint.base_url
        );

        let result = endpoint.transcribe(audio, upload_name, language).await?;
        let full_text = result.text.trim().to_string();
        if full_text.is_empty() {
            return Err(anyhow!(
                "speech-to-text recognized no speech in the recording"
            ));
        }

        let speaker = "speaker-1".to_string();
        let segments = vec![TranscriptionSegment {
            start: 0.0,
            end: duration_seconds.unwrap_or(0.0),
            speaker: speaker.clone(),
            text: full_text.clone(),
        }];
        let speakers = vec![SpeakerEntry {
            id: speaker,
            name: "Speaker 1".to_string(),
            segments_count: 1,
        }];

        info!("Transcription complete: {} characters", full_text.len());

        Ok(Transcription {
            id: Uuid::new_v4(),
            recording_id: Uuid::nil(),
            full_text,
            segments,
            speakers,
            language: result
                .language
                .filter(|value| !value.trim().is_empty())
                .or_else(|| language.map(str::to_string))
                .unwrap_or_else(|| "unknown".to_string()),
            confidence: result.confidence.unwrap_or(0.0),
            created_at: Utc::now(),
        })
    }
}

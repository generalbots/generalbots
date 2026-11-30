use super::*;
use crate::stt::SttEndpoint;

#[async_trait]
impl TranscriptionService for DefaultTranscriptionService {
    async fn start_transcription(&self, room_id: &str) -> Result<()> {
        info!("Starting transcription for room: {}", room_id);
        Ok(())
    }

    async fn stop_transcription(&self, room_id: &str) -> Result<()> {
        info!("Stopping transcription for room: {}", room_id);
        Ok(())
    }

    /// Transcribes one buffered audio chunk of a room.
    ///
    /// Returns the recognized text; an empty string means the chunk held no
    /// speech. Errors are propagated so the caller can log an unreachable
    /// speech service instead of showing invented text.
    async fn process_audio(&self, audio_data: Vec<u8>, room_id: &str) -> Result<String> {
        let endpoint = SttEndpoint::from_env();
        let result = endpoint
            .transcribe(&audio_data, "room-audio.webm", None)
            .await?;
        info!(
            "Transcribed {} bytes of room {} audio",
            audio_data.len(),
            room_id
        );
        Ok(result.text)
    }
}

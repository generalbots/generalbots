use super::*;

impl RecordingService {
    /// #3049 — the real transcription is `recording_file_routes::transcribe_recording`,
    /// which reads the stored audio from drive and calls BotModels. This service
    /// holds no drive handle, and its simulated loop used to answer with the
    /// invented sentence "Welcome to this webinar session."; it now fails
    /// honestly instead of pretending a transcript exists.
    pub(crate) async fn run_transcription(&self, transcription_id: Uuid, recording_id: Uuid) {
        let reason = "transcription runs over the stored audio (POST recording/…/transcribe)";
        log::warn!("Transcription {transcription_id} for recording {recording_id}: {reason}");

        {
            let mut jobs = self.transcription_jobs.write().await;
            if let Some(job) = jobs.get_mut(&transcription_id) {
                job.status = TranscriptionStatus::Failed;
                job.completed_at = Some(Utc::now());
                job.error_message = Some(reason.to_string());
            }
        }

        if let Err(e) = self.event_sender.send(RecordingEvent::TranscriptionFailed {
            transcription_id,
            error: reason.to_string(),
        }) {
            log::warn!("Transcription {transcription_id}: failed to broadcast failure event: {e}");
        }
    }

    pub async fn get_recording(
        &self,
        recording_id: Uuid,
    ) -> Result<WebinarRecording, RecordingError> {
        // Check active sessions first
        let sessions = self.active_sessions.read().await;
        if let Some(session) = sessions.get(&recording_id) {
            let duration_seconds = if session.paused_at.is_some() {
                0 // Paused
            } else {
                ((Utc::now() - session.started_at).num_milliseconds() as u64
                    - session.total_paused_duration_ms)
                    / 1000
            };

            return Ok(WebinarRecording {
                id: session.id,
                webinar_id: session.webinar_id,
                status: session.status.clone(),
                duration_seconds,
                file_size_bytes: session.bytes_written,
                file_url: None,
                download_url: None,
                quality: session.quality.clone(),
                started_at: session.started_at,
                ended_at: None,
                processed_at: None,
                expires_at: None,
                view_count: 0,
                download_count: 0,
            });
        }
        drop(sessions);

        // Query database
        self.get_recording_from_db(recording_id).await
    }

    pub async fn get_transcription(
        &self,
        transcription_id: Uuid,
    ) -> Result<WebinarTranscription, RecordingError> {
        // Check active jobs first
        let jobs = self.transcription_jobs.read().await;
        if let Some(job) = jobs.get(&transcription_id) {
            return Ok(WebinarTranscription {
                id: job.id,
                webinar_id: job.webinar_id,
                recording_id: job.recording_id,
                status: job.status.clone(),
                language: job.language.clone(),
                duration_seconds: 0,
                word_count: 0,
                speaker_count: 0,
                segments: vec![],
                full_text: None,
                vtt_url: None,
                srt_url: None,
                json_url: None,
                created_at: job.created_at,
                completed_at: job.completed_at,
                confidence_score: 0.0,
            });
        }
        drop(jobs);

        // Query database
        self.get_transcription_from_db(transcription_id).await
    }

    pub async fn export_transcription(
        &self,
        transcription_id: Uuid,
        request: ExportTranscriptionRequest,
    ) -> Result<ExportTranscriptionResponse, RecordingError> {
        let transcription = self.get_transcription(transcription_id).await?;

        if transcription.status != TranscriptionStatus::Completed {
            return Err(RecordingError::TranscriptionNotReady);
        }

        let (content, content_type, extension) = match request.format {
            TranscriptionFormat::PlainText => {
                let text = self.format_as_plain_text(&transcription, &request);
                (text, "text/plain", "txt")
            }
            TranscriptionFormat::Vtt => {
                let vtt = self.format_as_vtt(&transcription, &request);
                (vtt, "text/vtt", "vtt")
            }
            TranscriptionFormat::Srt => {
                let srt = self.format_as_srt(&transcription, &request);
                (srt, "application/x-subrip", "srt")
            }
            TranscriptionFormat::Json => {
                let json = serde_json::to_string_pretty(&transcription)
                    .map_err(|e| RecordingError::ExportFailed(e.to_string()))?;
                (json, "application/json", "json")
            }
        };

        Ok(ExportTranscriptionResponse {
            format: request.format,
            content,
            content_type: content_type.to_string(),
            filename: format!("transcription_{}.{}", transcription_id, extension),
        })
    }

    pub(super) fn format_as_plain_text(
        &self,
        transcription: &WebinarTranscription,
        request: &ExportTranscriptionRequest,
    ) -> String {
        let mut output = String::new();

        for segment in &transcription.segments {
            if request.include_speaker_names {
                if let Some(ref speaker) = segment.speaker_name {
                    output.push_str(&format!("[{}] ", speaker));
                }
            }
            if request.include_timestamps {
                output.push_str(&format!(
                    "[{} - {}] ",
                    format_timestamp_plain(segment.start_time_ms as i64),
                    format_timestamp_plain(segment.end_time_ms as i64)
                ));
            }
            output.push_str(&segment.text);
            output.push('\n');
        }

        output
    }

    pub(super) fn format_as_vtt(
        &self,
        transcription: &WebinarTranscription,
        request: &ExportTranscriptionRequest,
    ) -> String {
        let mut output = String::from("WEBVTT\n\n");

        for (i, segment) in transcription.segments.iter().enumerate() {
            output.push_str(&format!("{}\n", i + 1));
            output.push_str(&format!(
                "{} --> {}\n",
                format_timestamp_vtt(segment.start_time_ms as i64),
                format_timestamp_vtt(segment.end_time_ms as i64)
            ));

            if request.include_speaker_names {
                if let Some(ref speaker) = segment.speaker_name {
                    output.push_str(&format!("<v {}>{}</v>\n\n", speaker, segment.text));
                    continue;
                }
            }
            output.push_str(&format!("{}\n\n", segment.text));
        }

        output
    }
}

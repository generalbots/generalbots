//! The four small real media fixtures embedded in the Player crate.

pub struct SampleMedia {
    pub key: &'static str,
    pub file_name: &'static str,
    pub mime_type: &'static str,
    pub bytes: &'static [u8],
}

const SAMPLE_DOCUMENT_PDF: &[u8] = include_bytes!("media/sample-document.pdf");
const SAMPLE_IMAGE_PNG: &[u8] = include_bytes!("media/sample-image.png");
const SAMPLE_AUDIO_MP3: &[u8] = include_bytes!("media/sample-audio.mp3");
const SAMPLE_VIDEO_MP4: &[u8] = include_bytes!("media/sample-video.mp4");

/// One PDF, one PNG, one MP3 and one MP4 — all real, small and token-free.
pub fn sample_media() -> [SampleMedia; 4] {
    [
        SampleMedia {
            key: "document",
            file_name: "sample-document.pdf",
            mime_type: "application/pdf",
            bytes: SAMPLE_DOCUMENT_PDF,
        },
        SampleMedia {
            key: "image",
            file_name: "sample-image.png",
            mime_type: "image/png",
            bytes: SAMPLE_IMAGE_PNG,
        },
        SampleMedia {
            key: "audio",
            file_name: "sample-audio.mp3",
            mime_type: "audio/mpeg",
            bytes: SAMPLE_AUDIO_MP3,
        },
        SampleMedia {
            key: "video",
            file_name: "sample-video.mp4",
            mime_type: "video/mp4",
            bytes: SAMPLE_VIDEO_MP4,
        },
    ]
}

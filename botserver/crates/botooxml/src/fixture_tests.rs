use super::*;
use crate::display_list::DisplayListError;

#[test]
fn hand_authored_scene_validates_and_covers_every_record_kind() {
    let output = hand_authored_scene();
    assert_eq!(output.validate(), Ok(()));
    let list = &output.display_list;
    assert_eq!(list.version, DISPLAY_LIST_VERSION);
    assert_eq!(list.pages.len(), 1);
    assert_eq!(list.viewports.len(), 1);
    assert_eq!(list.text_runs.len(), 1);
    assert_eq!(list.paths.len(), 1);
    assert_eq!(list.images.len(), 1);
    assert_eq!(list.transforms.len(), 1);
    assert_eq!(list.clips.len(), 1);
    assert_eq!(list.hit_rects.len(), 1);
    assert_eq!(list.accessibility.len(), 1);
    assert!(!list.diagnostics.is_empty());
}

#[test]
fn logical_coordinates_normalize_to_pinned_thousandths() {
    let normalized = normalize_scene(&hand_authored_scene());
    assert!(normalized.is_ok());
    if let Ok(values) = normalized {
        assert_eq!(values.first(), Some(&1));
        assert_eq!(values.get(1..5), Some(&[0, 0, 800_000, 600_000][..]));
        assert!(values.contains(&12_000));
        assert!(values.contains(&24_000));
        assert!(values.contains(&4_000));
    }
    assert_eq!(fixed_css_milli(1.001), Ok(1_001));
    assert_eq!(fixed_css_milli(f64::NAN), Err(DisplayListError::NonFinite("normalized coordinate")));
}

fn decode_parity_payload(payload: &[u8]) -> Option<(u64, Vec<i64>)> {
    if payload.len() < 20 || payload[..8] != DISPLAY_LIST_PARITY_MAGIC[..] {
        return None;
    }
    let digest = u64::from_le_bytes(payload[8..16].try_into().ok()?);
    let count = u32::from_le_bytes(payload[16..20].try_into().ok()?) as usize;
    if payload.len() != 20usize.checked_add(count.checked_mul(8)?)? {
        return None;
    }
    let coordinates = payload[20..]
        .chunks_exact(8)
        .map(|chunk| chunk.try_into().ok().map(i64::from_le_bytes))
        .collect::<Option<Vec<_>>>()?;
    Some((digest, coordinates))
}

#[test]
fn native_and_wasm_logical_coordinates_are_reproducible() {
    let native_coordinates = normalize_scene(&hand_authored_scene()).expect("native coordinates");
    let native_digest = scene_digest(&hand_authored_scene()).expect("native digest");
    assert_ne!(native_digest, 0);
    let payload = display_list_parity_payload().expect("shared ABI payload");
    assert!(payload.len() <= MAX_DISPLAY_LIST_MESSAGE_BYTES);
    let (wasm_digest, wasm_coordinates) = decode_parity_payload(&payload).expect("payload shape");
    assert_eq!(wasm_digest, native_digest);
    assert_eq!(wasm_coordinates, native_coordinates);
    assert_eq!(
        wasm_coordinates.get(0..5),
        Some(&[1, 0, 0, 800_000, 600_000][..])
    );
    assert_eq!(display_list_parity_payload().expect("reproducible payload"), payload);
    #[cfg(target_arch = "wasm32")]
    {
        let mut output = vec![0u8; payload.len()];
        let written = crate::wasm::gb_display_list_digest(output.as_mut_ptr(), output.len());
        assert_eq!(written as usize, payload.len());
        assert_eq!(output, payload);
        assert_eq!(crate::wasm::gb_display_list_digest(std::ptr::null_mut(), 1), -1);
        assert_eq!(crate::wasm::gb_display_list_digest(output.as_mut_ptr(), 0), -1);
        let required = crate::wasm::gb_display_list_digest(output.as_mut_ptr(), payload.len() - 1);
        assert_eq!(required, -(payload.len() as i32));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Target-independent shared-function check only; this is not a wasm runtime claim.
        assert_eq!(payload, display_list_parity_payload().expect("shared ABI payload"));
    }
}

#[test]
fn rendering_never_mutates_source_revision() {
    let output = hand_authored_scene();
    assert_eq!(output.source_revision, 1);
    let before = normalize_scene(&output);
    let after = normalize_scene(&output);
    assert_eq!(before, after);
    assert_eq!(output.source_revision, 1);
}

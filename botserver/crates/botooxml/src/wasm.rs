//! Bounded WASM ABI for the pure bridge subset.
//!
//! Only the pure model/layout bridge crosses this boundary. The host owns
//! DOM, IME, selection, keyboard, clipboard and accessibility and passes the
//! focus through unchanged. Memory allocation is bounded by
//! [`MAX_BRIDGE_MESSAGE_BYTES`]; oversized input/output is refused instead of
//! growing without limit. A failed load or unavailable worker never reports a
//! successful save because every response carries `save=not-saved`.

use std::alloc::{alloc, dealloc, Layout};
use std::slice;

use crate::bridge::{
    normalize_response, process_bridge_request_bytes, BridgeEngine, BridgeError, HostFocus,
    BRIDGE_PROTOCOL_VERSION, MAX_BRIDGE_MESSAGE_BYTES, MAX_DOCUMENT_BYTES,
};
use crate::fixture::{display_list_parity_payload, MAX_DISPLAY_LIST_MESSAGE_BYTES};

const MAX_OUTPUT_BYTES: usize = MAX_BRIDGE_MESSAGE_BYTES * 2;

static mut BRIDGE_ENGINE: Option<BridgeEngine> = None;

/// Protocol version exported for host capability negotiation.
#[no_mangle]
pub extern "C" fn gb_bridge_protocol_version() -> u32 {
    BRIDGE_PROTOCOL_VERSION
}

/// Allocates a bounded input buffer for the host. Returns null on refusal.
#[no_mangle]
pub extern "C" fn gb_alloc(len: usize) -> *mut u8 {
    if len == 0 || len > MAX_BRIDGE_MESSAGE_BYTES {
        return std::ptr::null_mut();
    }
    let layout = match Layout::from_size_align(len, 1) {
        Ok(layout) => layout,
        Err(_) => return std::ptr::null_mut(),
    };
    // SAFETY: the layout has non-zero size and is freed by `gb_free` with the
    // same length. WASM linear memory is owned by this module.
    unsafe { alloc(layout) }
}

/// Frees a buffer returned by [`gb_alloc`].
#[no_mangle]
pub extern "C" fn gb_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 || len > MAX_BRIDGE_MESSAGE_BYTES {
        return;
    }
    let layout = match Layout::from_size_align(len, 1) {
        Ok(layout) => layout,
        Err(_) => return,
    };
    // SAFETY: the host must pass the same pointer and length returned by
    // `gb_alloc`; duplicate frees are prevented by the host's ownership rule.
    unsafe { dealloc(ptr, layout); }
}

/// Processes one bounded encoded command and writes the normalized response.
/// Returns the response byte count, a negative required capacity when the
/// output buffer is too small, or `-1` for a refusal/error.
#[no_mangle]
pub extern "C" fn gb_process(
    input_ptr: *const u8,
    input_len: usize,
    output_ptr: *mut u8,
    output_cap: usize,
    focus_node: u32,
    selection_start: usize,
    selection_end: usize,
    ime_composing: u32,
) -> i32 {
    if input_ptr.is_null()
        || output_ptr.is_null()
        || input_len == 0
        || input_len > MAX_BRIDGE_MESSAGE_BYTES
        || output_cap == 0
        || output_cap > MAX_OUTPUT_BYTES
        || selection_end < selection_start
    {
        return -1;
    }
    // SAFETY: input_ptr/input_len were validated against the bounded message
    // limit; the host owns the input buffer for the duration of the call.
    let input = unsafe { slice::from_raw_parts(input_ptr, input_len) };
    let focus = HostFocus {
        node_id: focus_node,
        selection_start,
        selection_end,
        ime_composing: ime_composing != 0,
    };
    // SAFETY: WASM linear memory is single-threaded; the raw pointer avoids a
    // mutable static reference while initializing the one session slot.
    let result = unsafe {
        let slot = &mut *std::ptr::addr_of_mut!(BRIDGE_ENGINE);
        if slot.is_none() {
            *slot = Some(BridgeEngine::new("", 0));
        }
        match slot.as_mut() {
            Some(engine) => process_bridge_request_bytes(engine, input, focus)
                .map(|response| normalize_response(&response).into_bytes()),
            None => Err(BridgeError::WorkerUnavailable),
        }
    };
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(_) => return -1,
    };
    if bytes.len() > output_cap {
        return -(bytes.len().min(i32::MAX as usize) as i32);
    }
    // SAFETY: output_ptr is valid for output_cap bytes per the host contract
    // and bytes.len() <= output_cap was just checked.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), output_ptr, bytes.len()); }
    bytes.len() as i32
}

/// Writes the bounded deterministic display-list parity payload for the
/// hand-authored R01 fixture into `output_ptr` (magic, digest, normalized
/// coordinates). Returns written bytes, negative required capacity, or -1.
#[no_mangle]
pub extern "C" fn gb_display_list_digest(output_ptr: *mut u8, output_cap: usize) -> i32 {
    if output_ptr.is_null() || output_cap == 0 || output_cap > MAX_DISPLAY_LIST_MESSAGE_BYTES {
        return -1;
    }
    let payload = match display_list_parity_payload() {
        Ok(payload) => payload,
        Err(_) => return -1,
    };
    if payload.len() > output_cap {
        return -(payload.len().min(i32::MAX as usize) as i32);
    }
    // SAFETY: output_ptr is valid for output_cap bytes per the host contract
    // and payload.len() <= output_cap was just checked.
    unsafe { std::ptr::copy_nonoverlapping(payload.as_ptr(), output_ptr, payload.len()); }
    payload.len() as i32
}

/// Replaces the bridge engine with authoritative text and revision.
/// Returns 0 on success or -1 for invalid UTF-8, bounds or revision encoding.
#[no_mangle]
pub extern "C" fn gb_reset(
    text_ptr: *const u8,
    text_len: usize,
    revision_low: u32,
    revision_high: u32,
) -> i32 {
    if text_len > MAX_DOCUMENT_BYTES || (text_len > 0 && text_ptr.is_null()) {
        return -1;
    }
    let bytes = if text_len == 0 {
        &[]
    } else {
        // SAFETY: text_ptr/text_len were validated against the document bound;
        // the host owns the input buffer for the duration of the call.
        unsafe { slice::from_raw_parts(text_ptr, text_len) }
    };
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => return -1,
    };
    let revision = ((revision_high as u64) << 32) | revision_low as u64;
    // SAFETY: WASM linear memory is single-threaded; the raw pointer avoids a
    // mutable static reference while replacing the one session slot.
    unsafe {
        let slot = &mut *std::ptr::addr_of_mut!(BRIDGE_ENGINE);
        *slot = Some(BridgeEngine::new(text, revision));
    }
    0
}

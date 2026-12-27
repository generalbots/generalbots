//! #4847 — bounded WASM ABI for the shared slide group translation.
//!
//! The same `slide_group.rs` and `slide_group_codec.rs` sources used by the
//! native server are compiled here for `wasm32-unknown-unknown` with the shared
//! botooxml scene/unit types. Requests and responses use the bounded
//! `gb-slide-group-v1` text protocol so the browser Web Worker and native
//! parity tests exchange identical bytes. A worker response is a preview: only
//! the server writes the presentation package.

use std::alloc::{alloc, dealloc, Layout};
use std::slice;

#[path = "../../../botooxml/src/text.rs"]
mod text;
#[path = "../../../botooxml/src/units.rs"]
mod units;
#[path = "../../../botooxml/src/display_list.rs"]
mod display_list;
#[path = "../../../botooxml/src/slide_group.rs"]
mod slide_group;
#[path = "../../../botooxml/src/slide_group_codec.rs"]
mod slide_group_codec;

const MAX_INPUT_BYTES: usize = 64 * 1024;
const MAX_OUTPUT_BYTES: usize = 256 * 1024;

#[no_mangle]
pub extern "C" fn gb_group_move_protocol_version() -> u32 {
    1
}

#[no_mangle]
pub extern "C" fn gb_group_move_alloc(len: usize) -> *mut u8 {
    if len == 0 || len > MAX_OUTPUT_BYTES {
        return std::ptr::null_mut();
    }
    match Layout::from_size_align(len, 1) {
        Ok(layout) => {
            // SAFETY: non-zero bounded layout; freed with the same length by
            // gb_group_move_free. WASM linear memory is single-threaded.
            unsafe { alloc(layout) }
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn gb_group_move_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 || len > MAX_OUTPUT_BYTES {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        // SAFETY: the host passes a pointer/length pair returned by
        // gb_group_move_alloc exactly once.
        unsafe { dealloc(ptr, layout) }
    }
}

/// Translates one encoded slide group. Returns the written byte count, a
/// negative required capacity when the output buffer is too small, or -1 for
/// invalid input/encoding.
#[no_mangle]
pub extern "C" fn gb_group_move_translate(
    input_ptr: *const u8,
    input_len: usize,
    output_ptr: *mut u8,
    output_cap: usize,
) -> i32 {
    if input_ptr.is_null()
        || output_ptr.is_null()
        || input_len == 0
        || input_len > MAX_INPUT_BYTES
        || output_cap == 0
        || output_cap > MAX_OUTPUT_BYTES
    {
        return -1;
    }
    // SAFETY: input_ptr/input_len were validated against the bounded input
    // limit and the host owns the buffer for the duration of the call.
    let input_bytes = unsafe { slice::from_raw_parts(input_ptr, input_len) };
    let Ok(input) = std::str::from_utf8(input_bytes) else {
        return -1;
    };
    let output = slide_group_codec::translate_slide_group_text(input);
    let bytes: Vec<u8> = output.into_bytes();
    if bytes.len() > output_cap {
        let required = bytes.len().min(i32::MAX as usize) as i32;
        return -required;
    }
    // SAFETY: output_ptr is valid for output_cap bytes per the host contract
    // and bytes.len() <= output_cap was just checked.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), output_ptr, bytes.len());
    }
    bytes.len() as i32
}

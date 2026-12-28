//! #4836 — bounded WASM ABI for the shared tabular-text decoder and
//! rectangular-paste planner.
//!
//! The same `paste_plan.rs`, `paste_text.rs`, `paste_formula.rs` and
//! `paste_plan_codec.rs` sources used by the native server are compiled here
//! for `wasm32-unknown-unknown`. Requests and responses use the bounded
//! `gb-sheet-paste-v1` text protocol so the browser Web Worker and native
//! parity tests exchange identical bytes. A paste plan never writes cells or
//! reports a saved edit.

use std::alloc::{alloc, dealloc, Layout};
use std::slice;

#[path = "../../src/paste_formula.rs"]
mod paste_formula;
#[path = "../../src/paste_plan.rs"]
mod paste_plan;
#[path = "../../src/paste_plan_codec.rs"]
mod paste_plan_codec;
#[path = "../../src/paste_plan_response.rs"]
mod paste_plan_response;
#[path = "../../src/paste_text.rs"]
mod paste_text;

const MAX_INPUT_BYTES: usize = 512 * 1024;
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

#[no_mangle]
pub extern "C" fn gb_sheet_paste_protocol_version() -> u32 {
    1
}

#[no_mangle]
pub extern "C" fn gb_sheet_paste_alloc(len: usize) -> *mut u8 {
    if len == 0 || len > MAX_OUTPUT_BYTES {
        return std::ptr::null_mut();
    }
    match Layout::from_size_align(len, 1) {
        Ok(layout) => {
            // SAFETY: non-zero bounded layout; freed with the same length by
            // gb_sheet_paste_free. WASM linear memory is single-threaded.
            unsafe { alloc(layout) }
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn gb_sheet_paste_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 || len > MAX_OUTPUT_BYTES {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        // SAFETY: the host passes a pointer/length returned by
        // gb_sheet_paste_alloc exactly once.
        unsafe { dealloc(ptr, layout) }
    }
}

/// Processes one bounded `gb-sheet-paste-v1` request. Returns the written byte
/// count, a negative required capacity when the output buffer is too small, or
/// -1 for invalid input/encoding.
#[no_mangle]
pub extern "C" fn gb_sheet_paste_eval(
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
    // SAFETY: pointers were validated against the bounded input limit and the
    // host owns both buffers for the duration of the call.
    let input_bytes = unsafe { slice::from_raw_parts(input_ptr, input_len) };
    let Ok(input) = std::str::from_utf8(input_bytes) else {
        return -1;
    };
    let Ok(output) = paste_plan_codec::process_paste_text(input) else {
        return -1;
    };
    let bytes = output.into_bytes();
    if bytes.len() > output_cap {
        return -(bytes.len().min(i32::MAX as usize) as i32);
    }
    // SAFETY: output_ptr is valid for output_cap bytes and bytes.len() <=
    // output_cap was checked above.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), output_ptr, bytes.len());
    }
    bytes.len() as i32
}

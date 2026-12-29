//! #4849 — bounded WASM ABI for the shared slide timeline planner.
//!
//! The same `timeline.rs` used by the native server is compiled here for
//! `wasm32-unknown-unknown`. Requests and responses use the bounded
//! `gb-slide-timeline-v1` text protocol so the browser Web Worker and native
//! parity tests exchange identical bytes. A worker response is preview-only
//! and never saves a presentation.

use std::alloc::{alloc, dealloc, Layout};
use std::slice;

#[path = "../../src/timeline.rs"]
mod timeline;

const MAX_INPUT_BYTES: usize = 262_144;
const MAX_OUTPUT_BYTES: usize = 262_144;

#[no_mangle]
pub extern "C" fn gb_slide_timeline_protocol_version() -> u32 {
    timeline::PROTOCOL_VERSION
}

#[no_mangle]
pub extern "C" fn gb_slide_timeline_alloc(len: usize) -> *mut u8 {
    if len == 0 || len > MAX_OUTPUT_BYTES {
        return std::ptr::null_mut();
    }
    match Layout::from_size_align(len, 1) {
        Ok(layout) => {
            // SAFETY: non-zero bounded layout; freed with the same length by
            // gb_slide_timeline_free. WASM linear memory is single-threaded.
            unsafe { alloc(layout) }
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn gb_slide_timeline_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 || len > MAX_OUTPUT_BYTES {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        // SAFETY: the host passes a pointer/length pair returned by
        // gb_slide_timeline_alloc exactly once.
        unsafe { dealloc(ptr, layout) }
    }
}

fn plan_abi(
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
    // SAFETY: input_ptr/input_len were validated against the bounded limit
    // and the host owns the buffer for the duration of the call.
    let input_bytes = unsafe { slice::from_raw_parts(input_ptr, input_len) };
    let Ok(input) = std::str::from_utf8(input_bytes) else {
        return -1;
    };
    let output = timeline::plan_slide_timeline_text(input);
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

#[no_mangle]
pub extern "C" fn gb_slide_timeline_plan(
    input_ptr: *const u8,
    input_len: usize,
    output_ptr: *mut u8,
    output_cap: usize,
) -> i32 {
    plan_abi(input_ptr, input_len, output_ptr, output_cap)
}

/// Direct name alias for parity checks/tooling that refer to the shared Rust
/// function `plan_slide_timeline`.
#[no_mangle]
pub extern "C" fn plan_slide_timeline(
    input_ptr: *const u8,
    input_len: usize,
    output_ptr: *mut u8,
    output_cap: usize,
) -> i32 {
    plan_abi(input_ptr, input_len, output_ptr, output_cap)
}

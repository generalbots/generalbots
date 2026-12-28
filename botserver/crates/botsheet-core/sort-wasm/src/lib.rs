//! #4835 — bounded WASM ABI for the shared row-sort planner.
//!
//! The same `sort_plan.rs`/`sort_plan_codec.rs` sources used by the native
//! server are compiled here for `wasm32-unknown-unknown`. Requests and
//! responses use the bounded `gb-sheet-sort-v1` text protocol so the browser
//! Web Worker and native parity tests exchange identical bytes.

use std::alloc::{alloc, dealloc, Layout};
use std::slice;

#[path = "../../src/sort_plan.rs"]
mod sort_plan;
#[path = "../../src/sort_plan_refs.rs"]
mod sort_plan_refs;
#[path = "../../src/sort_plan_codec.rs"]
mod sort_plan_codec;

const MAX_INPUT_BYTES: usize = 512 * 1024;
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

#[no_mangle]
pub extern "C" fn gb_sheet_sort_protocol_version() -> u32 {
    1
}

#[no_mangle]
pub extern "C" fn gb_sheet_sort_alloc(len: usize) -> *mut u8 {
    if len == 0 || len > MAX_OUTPUT_BYTES {
        return std::ptr::null_mut();
    }
    match Layout::from_size_align(len, 1) {
        Ok(layout) => {
            // SAFETY: non-zero bounded layout; freed with the same length by
            // gb_sheet_sort_free. WASM linear memory is single-threaded.
            unsafe { alloc(layout) }
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn gb_sheet_sort_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 || len > MAX_OUTPUT_BYTES {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        // SAFETY: the host passes a pointer/length returned by gb_sheet_sort_alloc
        // exactly once.
        unsafe { dealloc(ptr, layout) }
    }
}

/// Plans one bounded `gb-sheet-sort-v1` request. Returns the written byte
/// count, a negative required capacity when the output buffer is too small, or
/// -1 for invalid input/encoding. A refused plan is a valid response carrying
/// `STATUS refused`; it never writes cells or claims a save.
#[no_mangle]
pub extern "C" fn gb_sheet_sort_eval(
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
    let Ok(output) = sort_plan_codec::plan_row_sort_text(input) else {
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

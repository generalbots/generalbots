//! #4833 — bounded WASM ABI for the shared Docs block-delta normalizer.
//!
//! The same `block_delta.rs`/`block_delta_codec.rs` sources used by the native
//! server are compiled for `wasm32-unknown-unknown`. Requests and responses use
//! the bounded `gb-docs-block-delta-v1` text protocol so the browser Worker and
//! native parity tests exchange identical bytes.

use std::alloc::{alloc, dealloc, Layout};
use std::slice;

#[path = "../../src/block_delta.rs"]
mod block_delta;
#[path = "../../src/block_delta_codec.rs"]
mod block_delta_codec;

const MAX_INPUT_BYTES: usize = 2 * 1024 * 1024;
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;

#[no_mangle]
pub extern "C" fn gb_docs_block_delta_protocol_version() -> u32 {
    1
}

#[no_mangle]
pub extern "C" fn gb_docs_block_delta_alloc(len: usize) -> *mut u8 {
    if len == 0 || len > MAX_OUTPUT_BYTES {
        return std::ptr::null_mut();
    }
    match Layout::from_size_align(len, 1) {
        Ok(layout) => {
            // SAFETY: non-zero bounded layout; freed with the same length by
            // gb_docs_block_delta_free. WASM linear memory is single-threaded.
            unsafe { alloc(layout) }
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn gb_docs_block_delta_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 || len > MAX_OUTPUT_BYTES {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        // SAFETY: the host passes a pointer/length returned by
        // gb_docs_block_delta_alloc exactly once.
        unsafe { dealloc(ptr, layout) }
    }
}

/// Normalizes one bounded `gb-docs-block-delta-v1` request. Returns the written
/// byte count, a negative required capacity when the output buffer is too
/// small, or -1 for invalid input/encoding. A refused batch is a valid response
/// carrying `STATUS refused`; it never reports a saved write.
#[no_mangle]
pub extern "C" fn gb_docs_block_delta_eval(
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
    let Ok(output) = block_delta_codec::normalize_block_delta_text(input) else {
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

/// Alias kept for callers that name the operation instead of the ABI verb.
#[no_mangle]
pub extern "C" fn gb_docs_block_delta_normalize(
    input_ptr: *const u8,
    input_len: usize,
    output_ptr: *mut u8,
    output_cap: usize,
) -> i32 {
    gb_docs_block_delta_eval(input_ptr, input_len, output_ptr, output_cap)
}

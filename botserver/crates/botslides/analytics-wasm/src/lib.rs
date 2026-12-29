//! #4853 — bounded WASM ABI for the shared slide count summarizer.
//!
//! The same `analytics/counts.rs` and `analytics/codec.rs` sources used by the
//! native server compile here for `wasm32-unknown-unknown`. Requests and
//! responses use the `gb-slide-counts-v1` text protocol so the browser Web
//! Worker and native parity tests exchange identical bytes. Only aggregate
//! counts and stable slide IDs are accepted; the response is a preview and
//! never records or saves an event.

use std::alloc::{alloc, dealloc, Layout};
use std::slice;

#[path = "../../src/analytics/counts.rs"]
mod counts;
#[path = "../../src/analytics/codec.rs"]
mod codec;

const MAX_INPUT_BYTES: usize = 64 * 1024;
const MAX_OUTPUT_BYTES: usize = 256 * 1024;

#[no_mangle]
pub extern "C" fn gb_slide_counts_protocol_version() -> u32 {
    counts::PROTOCOL_VERSION
}

#[no_mangle]
pub extern "C" fn gb_slide_counts_alloc(len: usize) -> *mut u8 {
    if len == 0 || len > MAX_OUTPUT_BYTES {
        return std::ptr::null_mut();
    }
    match Layout::from_size_align(len, 1) {
        Ok(layout) => {
            // SAFETY: non-zero bounded layout; freed with the same length by
            // gb_slide_counts_free. WASM linear memory is single-threaded.
            unsafe { alloc(layout) }
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn gb_slide_counts_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 || len > MAX_OUTPUT_BYTES {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        // SAFETY: the host passes a pointer/length pair returned by
        // gb_slide_counts_alloc exactly once.
        unsafe { dealloc(ptr, layout) }
    }
}

fn summarize_abi(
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
    let output = codec::summarize_slide_counts_text(input);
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

/// Primary ABI export used by the browser analytics worker.
#[no_mangle]
pub extern "C" fn gb_slide_counts_summarize(
    input_ptr: *const u8,
    input_len: usize,
    output_ptr: *mut u8,
    output_cap: usize,
) -> i32 {
    summarize_abi(input_ptr, input_len, output_ptr, output_cap)
}

/// Direct name alias for parity checks and tooling that refers to the shared
/// Rust function `summarize_slide_counts`.
#[no_mangle]
pub extern "C" fn summarize_slide_counts(
    input_ptr: *const u8,
    input_len: usize,
    output_ptr: *mut u8,
    output_cap: usize,
) -> i32 {
    summarize_abi(input_ptr, input_len, output_ptr, output_cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_codec_summarizes_two_opens_two_sessions_one_slide_entry() {
        let input = "gb-slide-counts-v1\nS\tready\nT\t2\t2\t1\t2\n\
L\t0\t0\t0\tslide-1\nL\t1\t1\t1\tslide-2\n";
        let output = codec::summarize_slide_counts_text(input);
        assert!(output.contains("T\t2\t2\t1\t2\n"));
        assert!(output.contains("L\t1\t1\t1\tslide-2\n"));
    }
}

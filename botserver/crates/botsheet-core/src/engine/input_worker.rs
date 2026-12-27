//! Standalone rustc entry point. Build with sheet/js/build-input.sh.
mod cell_input;
mod error_literal;
mod lexer;
mod references;

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::cell_input::{edit_cell_input, Command};
    use std::cell::RefCell;
    thread_local! {
        static BUFFER: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
    }

    #[no_mangle]
    pub extern "C" fn prepare(len: usize) -> *mut u16 {
        if len > 32767 {
            return std::ptr::null_mut();
        }
        BUFFER.with_borrow_mut(|buf| {
            buf.resize(len, 0);
            buf.as_mut_ptr()
        })
    }

    #[no_mangle]
    pub extern "C" fn edit(start: usize, end: usize, command: u32) -> usize {
        BUFFER.with_borrow_mut(|buf| {
            let Ok(text) = String::from_utf16(buf) else {
                return 0;
            };
            let cmd = match command {
                0 => Command::Cycle,
                1 => Command::LineBreak,
                _ => return 0,
            };
            let Some(result) = edit_cell_input(&text, start, end, cmd) else {
                return 0;
            };
            buf.clear();
            buf.extend([
                result.start as u16,
                result.end as u16,
                u16::from(result.changed),
            ]);
            buf.extend(result.text.encode_utf16());
            buf.len()
        })
    }

    #[no_mangle]
    pub extern "C" fn result_ptr() -> *const u16 {
        BUFFER.with_borrow(|buf| buf.as_ptr())
    }
}

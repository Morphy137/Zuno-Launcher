//! Windows calls back into Rust (window procedures, WinEvent hooks, enumerations) through
//! `extern "system"` functions, where an unwinding panic aborts the whole process. [`guard`] keeps
//! a panic inside the callback: it is logged and the callback answers with its fallback.

use std::panic::{AssertUnwindSafe, catch_unwind};

/// Runs `body`; on a panic logs `callback` and returns `fallback()` instead of unwinding into
/// Windows. The panic message itself is printed by the panic hook.
pub fn guard<R>(callback: &str, fallback: impl FnOnce() -> R, body: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or_else(|_| {
        eprintln!("panic in the {callback} callback: recovered");
        fallback()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panicking_callback_answers_with_its_fallback() {
        assert_eq!(guard("test", || 7, || -> i32 { panic!("boom") }), 7);
        assert_eq!(guard("test", || 7, || 1), 1);
    }
}

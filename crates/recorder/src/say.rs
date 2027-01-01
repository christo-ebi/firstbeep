//! Messages to people. Unlike `println!`, these cannot end the program when
//! nobody takes them, for example because the system's log restarts.

macro_rules! say {
    ($($text:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), $($text)*);
    }};
}
pub(crate) use say;

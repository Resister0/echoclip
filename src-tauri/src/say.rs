//! eprintln! and println! that can't end Echo. Rust's own ones crash the program when nobody reads its text output any
//! more: a launcher or a terminal that started Echo and was closed ("failed printing to stderr: Broken pipe", 22 Dec 2026,
//! a Bazzite PC). These have the same names and leave the line out then. Both crates load this file before all others, so
//! every file under them gets these.

#[allow(unused_macros)]
macro_rules! eprintln {
    ($($t:tt)*) => {{
        use std::io::Write as _;
        let _ = std::writeln!(std::io::stderr(), $($t)*);
    }};
}
#[allow(unused_macros)]
macro_rules! println {
    ($($t:tt)*) => {{
        use std::io::Write as _;
        let _ = std::writeln!(std::io::stdout(), $($t)*);
    }};
}

#[cfg(test)]
mod tests {
    /// the test starts itself once more with an output nobody reads; std's eprintln! ends that copy with a panic (101)
    #[test]
    fn a_closed_output_doesnt_end_echo() {
        if std::env::var_os("ECHO_SAY_CHILD").is_some() {
            std::thread::sleep(std::time::Duration::from_millis(300));
            eprintln!("nobody reads {}", "this");
            std::process::exit(7);
        }
        let me = std::env::current_exe().unwrap();
        let name = format!("{}::a_closed_output_doesnt_end_echo", module_path!().split_once("::").unwrap().1);
        let mut c = std::process::Command::new(me);
        c.args([&name, "--exact", "--nocapture"]).env("ECHO_SAY_CHILD", "1");
        let mut c = c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        drop(c.stderr.take());
        assert_eq!(c.wait().unwrap().code(), Some(7));
    }
}

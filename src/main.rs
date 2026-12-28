//! sigmaos-ts — timestamp input filter CLI.
//!
//! `ts [-i | -s] [-m] [format]` — OpenBSD/moreutils-compatible.

#![forbid(unsafe_code)]

use sigmaos_ts_lib::{Mode, Ts};
use std::io::{self, BufReader, Write};
use std::process::ExitCode;

const USAGE: &str = "usage: ts [-i | -s] [-m] [format]";

fn usage_error() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(1)
}

fn main() -> ExitCode {
    let mut mode = Mode::Absolute;
    let mut monotonic = false;
    let mut format: Option<String> = None;
    let mut positional = 0usize;
    let mut end_opts = false;
    let mut i_seen = false;
    let mut s_seen = false;

    for arg in std::env::args().skip(1) {
        if end_opts {
            positional += 1;
            if positional > 1 {
                return usage_error();
            }
            format = Some(arg);
            continue;
        }
        match arg.as_str() {
            "--" => end_opts = true,
            "-i" => {
                i_seen = true;
                mode = Mode::Incremental;
            }
            "-s" => {
                s_seen = true;
                mode = Mode::SinceStart;
            }
            "-m" => monotonic = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("sigmaos-ts {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            _ if arg.starts_with('-') && arg.len() > 1 => {
                // Cluster of short flags: -ims etc. Unknown letters or
                // mixing -i and -s are usage errors (getopt semantics).
                for c in arg[1..].chars() {
                    match c {
                        'i' => {
                            i_seen = true;
                            mode = Mode::Incremental;
                        }
                        's' => {
                            s_seen = true;
                            mode = Mode::SinceStart;
                        }
                        'm' => monotonic = true,
                        _ => return usage_error(),
                    }
                }
            }
            _ => {
                positional += 1;
                if positional > 1 {
                    return usage_error();
                }
                format = Some(arg);
            }
        }
    }
    if i_seen && s_seen {
        return usage_error();
    }

    let mut ts = match Ts::new(mode, monotonic, format.as_deref()) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("ts: {e}");
            return ExitCode::from(1);
        }
    };
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    if let Err(e) = ts.process(BufReader::new(stdin.lock()), &mut out) {
        let _ = writeln!(io::stderr(), "ts: {e}");
        return ExitCode::from(1);
    }
    let _ = out.flush();
    ExitCode::SUCCESS
}

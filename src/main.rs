#![forbid(unsafe_code)]
//! SigmaOS-systemd-transient — systemd-run CLI.
//!
//! Commands:
//!   run [opts] -- cmd args   create transient unit via systemd-run
//!   list [pattern]           list units
//!   transient <unit>         is unit transient?
//!   preset <name>            show preset properties
//!   dry-run [opts] -- cmd    print argv without executing
//!
//! Env: SIGMAOS_SYSTEMD_RUN, SIGMAOS_SYSTEMCTL.

use std::process::ExitCode;

use systemd_transient::{is_transient, list_units, parse_args, preset, run, to_argv};

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-systemd-transient: {msg}");
    ExitCode::from(1)
}

fn usage() -> ExitCode {
    eprintln!("usage: sigmaos-systemd-transient <run|list|transient|preset|dry-run> ...");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        return usage();
    };
    let rest: Vec<String> = args[1..].to_vec();
    match cmd.as_str() {
        "run" | "dry-run" => {
            // strip leading "--" separator if present
            let rest = if rest.first().map(String::as_str) == Some("--") {
                &rest[1..]
            } else {
                &rest[..]
            };
            match parse_args(rest) {
                Ok(spec) => {
                    if cmd == "dry-run" {
                        for a in to_argv(&spec) {
                            print!("{} ", a);
                        }
                        println!();
                        return ExitCode::SUCCESS;
                    }
                    match run(&spec) {
                        Ok(o) => {
                            print!("{}", String::from_utf8_lossy(&o.stdout));
                            eprint!("{}", String::from_utf8_lossy(&o.stderr));
                            ExitCode::from(if o.status.success() { 0 } else { 1 })
                        }
                        Err(e) => fail(e),
                    }
                }
                Err(e) => fail(e),
            }
        }
        "list" => {
            let pat = rest.first().map(String::as_str).unwrap_or("*.service");
            match list_units(pat) {
                Ok(v) => {
                    for (u, s, d) in v {
                        println!("{u}\t{s}\t{d}");
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "transient" => {
            let Some(u) = rest.first() else {
                return usage();
            };
            match is_transient(u) {
                Ok(t) => {
                    println!("{t}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "preset" => {
            let Some(n) = rest.first() else {
                return usage();
            };
            match preset(n) {
                Some(props) => {
                    for (k, v) in props {
                        println!("{k}={v}");
                    }
                    ExitCode::SUCCESS
                }
                None => fail(format!("unknown preset {n}")),
            }
        }
        _ => usage(),
    }
}

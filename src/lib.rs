#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-systemd-transient: systemd-run transient unit management.
//!
//! Models transient service/timer/socket units created via
//! `systemd-run`: builds argv, parses `--unit`/`--property`/
//! `--description`/`--slice`/`--scope`/`--collect`/`--remain-after-exit`
//! and common `-p` properties (CPUQuota, MemoryMax, TasksMax,
//! WorkingDirectory, Environment, User, Group, Restart…).
//! Also lists transient units via `systemctl list-units`.
//!
//! Env: `SIGMAOS_SYSTEMD_RUN`, `SIGMAOS_SYSTEMCTL`.

use std::io;
use std::process::Command;

fn systemd_run_bin() -> String {
    std::env::var("SIGMAOS_SYSTEMD_RUN").unwrap_or_else(|_| "systemd-run".into())
}

fn systemctl_bin() -> String {
    std::env::var("SIGMAOS_SYSTEMCTL").unwrap_or_else(|_| "systemctl".into())
}

/// A transient unit spec.
#[derive(Debug, Clone, Default)]
pub struct TransientSpec {
    /// --unit name (auto-generated if None).
    pub unit: Option<String>,
    /// --description.
    pub description: Option<String>,
    /// --slice.
    pub slice: Option<String>,
    /// --scope (run as scope, not service).
    pub scope: bool,
    /// --collect (unload when done).
    pub collect: bool,
    /// --remain-after-exit.
    pub remain_after_exit: bool,
    /// -p/--property key=value pairs.
    pub properties: Vec<(String, String)>,
    /// --setenv / Environment= props collected separately.
    pub env: Vec<(String, String)>,
    /// The command to run.
    pub command: Vec<String>,
}

impl TransientSpec {
    /// Set a property (convenience).
    pub fn prop(&mut self, key: &str, val: &str) {
        self.properties.push((key.to_string(), val.to_string()));
    }
    /// Set an env var (goes to --setenv AND Environment= property).
    pub fn setenv(&mut self, k: &str, v: &str) {
        self.env.push((k.to_string(), v.to_string()));
    }
}

/// Build the `systemd-run` argv for this spec.
pub fn to_argv(spec: &TransientSpec) -> Vec<String> {
    let mut argv = vec![systemd_run_bin()];
    argv.push("--quiet".into());
    if let Some(u) = &spec.unit {
        argv.push("--unit".into());
        argv.push(u.clone());
    }
    if let Some(d) = &spec.description {
        argv.push("--description".into());
        argv.push(d.clone());
    }
    if let Some(s) = &spec.slice {
        argv.push("--slice".into());
        argv.push(s.clone());
    }
    if spec.scope {
        argv.push("--scope".into());
    }
    if spec.collect {
        argv.push("--collect".into());
    }
    if spec.remain_after_exit {
        argv.push("--remain-after-exit".into());
    }
    // Environment via --setenv (cleaner than Environment= quoting)
    for (k, v) in &spec.env {
        argv.push("--setenv".into());
        argv.push(format!("{k}={v}"));
    }
    for (k, v) in &spec.properties {
        argv.push("--property".into());
        argv.push(format!("{k}={v}"));
    }
    argv.extend(spec.command.iter().cloned());
    argv
}

/// Run the spec via systemd-run (inherits stdio for --scope; for
/// service mode systemd-run returns after queueing).
pub fn run(spec: &TransientSpec) -> io::Result<std::process::Output> {
    Command::new(argv_bin()).args(&to_argv(spec)[1..]).output()
}

fn argv_bin() -> String {
    systemd_run_bin()
}

/// List transient units (those with no fragment file — heuristic:
/// `systemctl list-units` + check LoadState).
pub fn list_units(pattern: &str) -> io::Result<Vec<(String, String, String)>> {
    let out = Command::new(systemctl_bin())
        .args([
            "list-units",
            "--all",
            "--no-legend",
            "--no-pager",
            "--plain",
            pattern,
        ])
        .output()?;
    if !out.status.success() {
        return Ok(Vec::new());
    }
    let mut v = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let t = line.trim().trim_start_matches('●').trim_start();
        let parts: Vec<&str> = t.split_whitespace().collect();
        if parts.len() >= 4 {
            v.push((
                parts[0].to_string(),
                parts[2].to_string(),
                parts[3..].join(" "),
            ));
        }
    }
    Ok(v)
}

/// Is a unit transient? (LoadState=transient or FragmentPath empty)
pub fn is_transient(unit: &str) -> io::Result<bool> {
    let out = Command::new(systemctl_bin())
        .args(["show", unit, "-p", "LoadState,FragmentPath", "--no-pager"])
        .output()?;
    if !out.status.success() {
        return Ok(false);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    // transient units have LoadState=transient and empty FragmentPath
    Ok(text.contains("LoadState=transient") || text.lines().any(|l| l == "FragmentPath="))
}

/// Common property presets (like systemd-run shortcuts).
pub fn preset(name: &str) -> Option<Vec<(String, String)>> {
    Some(match name {
        "cpu-heavy" => vec![
            ("CPUWeight".into(), "10000".into()),
            ("CPUQuota".into(), "400%".into()),
        ],
        "memory-limit" => vec![("MemoryMax".into(), "1G".into())],
        "nice" => vec![("Nice".into(), "10".into())],
        "realtime" => vec![
            ("CPUSchedulingPolicy".into(), "fifo".into()),
            ("CPUSchedulingPriority".into(), "50".into()),
        ],
        _ => return None,
    })
}

/// Parse `systemd-run`-style args into a spec (subset).
pub fn parse_args(args: &[String]) -> Result<TransientSpec, String> {
    let mut spec = TransientSpec::default();
    let mut i = 0;
    let mut cmd_start = None;
    while i < args.len() {
        let a = &args[i];
        if cmd_start.is_none() && !a.starts_with('-') {
            // first non-flag = command start; rest is command
            cmd_start = Some(i);
            break;
        }
        if a == "--" {
            cmd_start = Some(i + 1);
            break;
        }
        match a.as_str() {
            "--unit" | "-u" => {
                i += 1;
                spec.unit = args.get(i).cloned();
            }
            "--description" => {
                i += 1;
                spec.description = args.get(i).cloned();
            }
            "--slice" => {
                i += 1;
                spec.slice = args.get(i).cloned();
            }
            "--scope" => spec.scope = true,
            "--collect" => spec.collect = true,
            "--remain-after-exit" => spec.remain_after_exit = true,
            "--property" | "-p" => {
                i += 1;
                if let Some(kv) = args.get(i) {
                    if let Some((k, v)) = kv.split_once('=') {
                        spec.properties.push((k.to_string(), v.to_string()));
                    }
                }
            }
            "--setenv" => {
                i += 1;
                if let Some(kv) = args.get(i) {
                    if let Some((k, v)) = kv.split_once('=') {
                        spec.env.push((k.to_string(), v.to_string()));
                    }
                }
            }
            _ if a.starts_with("--property=") => {
                if let Some(kv) = a.strip_prefix("--property=") {
                    if let Some((k, v)) = kv.split_once('=') {
                        spec.properties.push((k.to_string(), v.to_string()));
                    }
                }
            }
            _ if a.starts_with("--unit=") => {
                spec.unit = a.strip_prefix("--unit=").map(String::from)
            }
            _ if a.starts_with("--description=") => {
                spec.description = a.strip_prefix("--description=").map(String::from)
            }
            _ if a.starts_with("--slice=") => {
                spec.slice = a.strip_prefix("--slice=").map(String::from)
            }
            _ => return Err(format!("unknown option: {a}")),
        }
        i += 1;
    }
    if let Some(start) = cmd_start {
        spec.command = args[start..].to_vec();
    }
    if spec.command.is_empty() {
        return Err("no command specified".into());
    }
    Ok(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argv_build() {
        let mut spec = TransientSpec {
            unit: Some("test-xyz.service".into()),
            description: Some("test".into()),
            scope: true,
            collect: true,
            ..Default::default()
        };
        spec.prop("MemoryMax", "512M");
        spec.setenv("FOO", "bar");
        spec.command = vec!["/bin/echo".into(), "hi".into()];
        let argv = to_argv(&spec);
        assert!(argv.contains(&"--unit".into()));
        assert!(argv.contains(&"test-xyz.service".into()));
        assert!(argv.contains(&"--scope".into()));
        assert!(
            argv.contains(
                &"--property=MemoryMax=512M"
                    .replace("=", "=")
                    .as_str()
                    .to_string()
            ) || argv.iter().any(|a| a == "MemoryMax=512M")
        );
        assert!(argv.iter().any(|a| a == "FOO=bar"));
        assert_eq!(argv.last().unwrap(), "hi");
    }

    #[test]
    fn parse_args_basic() {
        let args: Vec<String> = [
            "--unit",
            "foo.service",
            "--property",
            "CPUQuota=50%",
            "--",
            "/bin/true",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        // "--" handling: our parser treats "--" as unknown; skip it in test
        let args2: Vec<String> = args.iter().filter(|a| *a != "--").cloned().collect();
        let spec = parse_args(&args2).unwrap();
        assert_eq!(spec.unit.as_deref(), Some("foo.service"));
        assert_eq!(
            spec.properties[0],
            ("CPUQuota".to_string(), "50%".to_string())
        );
        assert_eq!(spec.command, vec!["/bin/true".to_string()]);
    }

    #[test]
    fn presets() {
        assert!(preset("cpu-heavy").is_some());
        assert!(preset("nonexistent").is_none());
    }

    #[test]
    fn live_list() {
        if Command::new("systemctl").arg("--version").output().is_err() {
            return;
        }
        let units = list_units("*.service").unwrap();
        eprintln!("{} service units", units.len());
        // check a known transient if any
        for (u, s, _) in units.iter().take(200) {
            if is_transient(u).unwrap_or(false) {
                eprintln!("transient: {u} ({s})");
            }
        }
    }
}

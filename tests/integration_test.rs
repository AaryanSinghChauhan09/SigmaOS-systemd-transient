// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

use systemd_transient::{to_argv, TransientSpec};

#[test]
fn to_argv_builds_systemd_run_command() {
    // Arrange
    let spec = TransientSpec {
        unit: Some("sigma-job".to_string()),
        description: Some("Test Job".to_string()),
        command: vec!["/bin/true".to_string()],
        ..Default::default()
    };

    // Act
    let argv = to_argv(&spec);

    // Assert
    assert!(argv.iter().any(|a| a.contains("sigma-job")));
    assert!(argv.iter().any(|a| a == "/bin/true"));
}

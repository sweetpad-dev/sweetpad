//! Evaluate Linux project-target plugins against the exact Xcode build-phase members.
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde::Serialize;
use serde_json::{Value, json};
use sweetpad_lib::destination::Platform;
use sweetpad_lib::workspace_pif::project_plugins::{self, PluginPlan, PluginTarget};

use super::{CliError, Invocation, Output, SchemeTarget, scheme_pif_target};
use crate::cli::{codesign, linux_setup, process};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TargetRequest<'a> {
    #[serde(flatten)]
    target: &'a PluginTarget,
    output_directory: PathBuf,
}

pub(super) fn prepare(
    invocation: &Invocation,
    pif: &mut [Value],
    selected: &[SchemeTarget],
    _packages: &[sweetpad_lib::workspace_pif::Package],
    out: &Output,
) -> Result<(), CliError> {
    let roots = selected
        .iter()
        .filter_map(|target| Some(scheme_pif_target(pif, target)?["guid"].as_str()?.to_owned()))
        .collect::<Vec<_>>();
    let platform = invocation.parameters["activeRunDestination"]["platform"]
        .as_str()
        .and_then(Platform::from_sdk);
    let targets = project_plugins::targets(pif, &roots, platform);
    if targets.is_empty() {
        return Ok(());
    }

    let platform =
        platform.ok_or_else(|| CliError::new("missing build destination for project plugins"))?;
    let configuration = invocation.parameters["configurationName"]
        .as_str()
        .ok_or_else(|| CliError::new("missing build configuration for project plugins"))?;
    let output_root = invocation
        .locations
        .intermediates
        .join("SweetPad/PluginOutputs");
    let requests: Vec<_> = targets
        .iter()
        .map(|target| {
            let key = format!("{}|{}|{configuration}", target.guid, platform.sdk);
            TargetRequest {
                target,
                output_directory: output_root
                    .join(sweetpad_lib::xcode_hash::derived_data_hash(&key)),
            }
        })
        .collect();
    let swift = linux_setup::swift::pinned().ok_or_else(|| {
        CliError::new(
            "project build-tool plugins need the pinned Linux Swift toolchain; run sweetpad setup",
        )
    })?;
    let request = json!({
        "workspace": invocation.packages,
        // SwiftPM's resolved checkouts and installed binary tool artifacts.
        "resolvedPackages": invocation.locations.folder.join("SourcePackages"),
        "hostProducts": invocation.locations.products.join(format!("{configuration}-linux-{}", std::env::consts::ARCH)),
        "configuration": configuration, "platform": platform.os, "toolchainBin": swift.bin,
        "targets": requests,
    });
    let mut command = plugin_command()?;
    codesign::hide_from_package_plugins(&mut command);
    command.env("GIT_TERMINAL_PROMPT", "0");
    if let Some(sysroot) = &invocation.package_sysroot {
        command
            .env("PKG_CONFIG_SYSROOT_DIR", sysroot)
            .env("SWEETPAD_APPLE_TARGET", "1");
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| process::spawn_error(&command.get_program().to_string_lossy(), &e))?;
    let sent = serde_json::to_writer(child.stdin.take().expect("piped stdin"), &request);
    let result = child
        .wait_with_output()
        .map_err(|e| CliError::new(format!("reading project plugin plan: {e}")))?;
    let diagnostics = String::from_utf8_lossy(&result.stderr);
    if !result.status.success() {
        return Err(CliError::new(format!(
            "planning project build-tool plugins ({}):\n{}",
            result.status,
            diagnostics.trim()
        )));
    }
    sent.map_err(|e| CliError::new(format!("sending project plugin inputs: {e}")))?;
    if !diagnostics.trim().is_empty() {
        out.note(diagnostics.trim_end());
    }
    let mut plans: BTreeMap<String, PluginPlan> =
        serde_json::from_slice(&result.stdout).map_err(|e| {
            CliError::new(format!(
                "invalid response from the project plugin planner: {e}"
            ))
        })?;
    for target in &targets {
        let plan = plans
            .remove(&target.guid)
            .ok_or_else(|| CliError::new(format!("missing plugin plan for {}", target.name)))?;
        project_plugins::attach_plan(pif, target, plan).map_err(CliError::new)?;
    }
    Ok(())
}

#[cfg(feature = "embedded-swiftpm")]
fn plugin_command() -> Result<Command, CliError> {
    let executable = std::env::current_exe()
        .map_err(|error| CliError::new(format!("finding SweetPad for plugin planning: {error}")))?;
    let mut command = Command::new(executable);
    command.args(["internal", "swiftpm", "plan"]);
    Ok(command)
}

#[cfg(not(feature = "embedded-swiftpm"))]
fn plugin_command() -> Result<Command, CliError> {
    let helper = sweetpad_lib::xcode::linux_helper("sweetpad-plugin-host", "SWEETPAD_PLUGIN_HOST")
        .ok_or_else(|| CliError::new("missing sweetpad-plugin-host in libexec/sweetpad; install the matching Linux helpers"))?;
    Ok(Command::new(helper))
}

use std::{
    fmt::Write,
    path::{Path, PathBuf},
    process::Command,
};

use color_eyre::{Result, eyre::eyre};
use installer_tools::package::{PackagedFile, PackagedFilePlatform, packaged_files};
use tokio::fs::{create_dir_all, remove_dir_all, try_exists, write};

use crate::{
    constants::{INNO_SIGN_TOOL_NAME, RUN_FILE_DESCRIPTION},
    package_docs::{StagedPackagedFile, stage_packaged_files},
    signing::signing_arguments,
    util::run_command,
    workspace::{WorkspacePackageInfo, read_notification_package_info},
};

pub async fn build_installer(
    workspace_root: &Path,
    workspace_package_info: &WorkspacePackageInfo,
    should_sign: bool,
) -> Result<()> {
    let installer_directory = workspace_root.join("installer");
    let runner = read_notification_package_info(workspace_root, "core").await?;
    let editor = read_notification_package_info(workspace_root, "editor").await?;
    write_installer_files_include(workspace_root).await?;
    let sign_tool = if should_sign { INNO_SIGN_TOOL_NAME } else { "" };
    let output_base_filename = installer_output_base_filename(workspace_package_info);
    let mut command = Command::new("iscc");
    command
        .arg(format!("/DMyAppVersion={}", workspace_package_info.version))
        .arg(format!("/DMyOutputBaseFilename={output_base_filename}"))
        .arg(format!(
            "/DMyAppFileVersion={}",
            workspace_package_info.file_version
        ))
        .arg(format!(
            "/DMyAppPublisher={}",
            workspace_package_info.publisher
        ))
        .arg(format!(
            "/DMyAppURL={}",
            workspace_package_info.documentation_url
        ))
        .arg(format!("/DMyRunnerAUMID={}", runner.aumid))
        .arg(format!("/DMyEditorAUMID={}", editor.aumid))
        .arg(format!("/DMySignTool={sign_tool}"));

    command.arg("main.iss").current_dir(installer_directory);

    if should_sign {
        command.arg(inno_sign_tool_argument(RUN_FILE_DESCRIPTION));
    }

    run_command(&mut command, "Failed to run Inno Setup compiler.")
}

#[must_use]
pub fn installer_output_base_filename(workspace_package_info: &WorkspacePackageInfo) -> String {
    format!("actiona-{}-x86_64-setup", workspace_package_info.version)
}

#[must_use]
pub fn installer_path(
    workspace_root: &Path,
    workspace_package_info: &WorkspacePackageInfo,
) -> PathBuf {
    workspace_root.join("target").join(format!(
        "{}.exe",
        installer_output_base_filename(workspace_package_info)
    ))
}

async fn write_installer_files_include(workspace_root: &Path) -> Result<()> {
    let generated_include_path = workspace_root.join("target").join("files.iss");
    let staged_docs_directory = workspace_root
        .join("target")
        .join("package-docs")
        .join("windows");
    let packaged_files = packaged_files(workspace_root)?;
    let mut file_contents = String::new();

    for packaged_file in packaged_files
        .iter()
        .filter(|packaged_file| packaged_file.include_in_installer)
        .filter(|packaged_file| !packaged_file.use_dos_line_feeds)
    {
        writeln!(
            file_contents,
            "{}",
            installer_source_line(packaged_file, PackagedFilePlatform::Windows)?
        )
        .map_err(|error| eyre!(error))?;
    }

    if try_exists(&staged_docs_directory).await? {
        remove_dir_all(&staged_docs_directory).await?;
    }

    for staged_document in stage_packaged_files(
        workspace_root,
        &staged_docs_directory,
        &packaged_files,
        PackagedFilePlatform::Windows,
    )
    .await?
    {
        writeln!(
            file_contents,
            "{}",
            installer_document_source_line(workspace_root, &staged_document)?
        )
        .map_err(|error| eyre!(error))?;
    }

    let parent_directory_path = generated_include_path
        .parent()
        .ok_or_else(|| eyre!("Generated installer include path has no parent directory."))?;
    create_dir_all(parent_directory_path).await?;
    write(generated_include_path, file_contents).await?;

    Ok(())
}

fn installer_source_line(
    packaged_file: &PackagedFile,
    platform: PackagedFilePlatform,
) -> Result<String> {
    let mut source_line = format!(
        "Source: \"..\\{}\"; DestDir: \"{}\"",
        inno_path(&packaged_file.source_path),
        packaged_file.destination_dir
    );

    if packaged_file.destination_name_for(platform)
        != packaged_file.source_path.rsplit('/').next().unwrap_or("")
    {
        write!(
            source_line,
            "; DestName: \"{}\"",
            packaged_file.destination_name_for(platform)
        )
        .map_err(|error| eyre!(error))?;
    }

    source_line.push_str("; Flags: ignoreversion");
    Ok(source_line)
}

fn installer_document_source_line(
    workspace_root: &Path,
    staged_file: &StagedPackagedFile,
) -> Result<String> {
    let source_path = staged_file
        .source_path
        .strip_prefix(workspace_root)
        .map_err(|_| {
            eyre!(
                "Staged installer document is outside the workspace: {}",
                staged_file.source_path.display()
            )
        })?
        .to_str()
        .ok_or_else(|| eyre!("Invalid UTF-8 path: {}", staged_file.source_path.display()))?;
    Ok(format!(
        "Source: \"..\\{}\"; DestDir: \"{{app}}\"; DestName: \"{}\"; Flags: ignoreversion",
        inno_path(source_path),
        staged_file.destination_name
    ))
}

fn inno_path(path: &str) -> String {
    path.replace('/', "\\")
}

fn inno_sign_tool_argument(file_description: &str) -> String {
    let mut sign_tool_definition = vec!["signtool".to_owned()];
    sign_tool_definition.extend(
        signing_arguments(file_description)
            .into_iter()
            .map(|argument| quote_inno_argument(&argument)),
    );
    sign_tool_definition.push("$f".to_owned());

    format!("/S{INNO_SIGN_TOOL_NAME}={}", sign_tool_definition.join(" "))
}

fn quote_inno_argument(argument: &str) -> String {
    if argument.contains(' ') || argument.contains('\t') {
        format!("$q{argument}$q")
    } else {
        argument.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{
        StagedPackagedFile, WorkspacePackageInfo, installer_document_source_line,
        installer_output_base_filename,
    };

    #[test]
    fn installer_output_name_includes_version_and_architecture() {
        let package_info = WorkspacePackageInfo {
            version: "1.2.3".to_owned(),
            file_version: "1.2.3.0".to_owned(),
            publisher: "Publisher".to_owned(),
            documentation_url: "https://example.com".to_owned(),
        };

        assert_eq!(
            installer_output_base_filename(&package_info),
            "actiona-1.2.3-x86_64-setup"
        );
    }

    #[test]
    fn installer_document_source_line_uses_workspace_relative_path() {
        let workspace_root = Path::new(r"C:\rust\actiona4");
        let staged_file = StagedPackagedFile {
            source_path: PathBuf::from(r"C:\rust\actiona4\target\package-docs\windows\README.md"),
            destination_name: "README.md".to_owned(),
        };

        let source_line = installer_document_source_line(workspace_root, &staged_file).unwrap();

        assert_eq!(
            source_line,
            r#"Source: "..\target\package-docs\windows\README.md"; DestDir: "{app}"; DestName: "README.md"; Flags: ignoreversion"#
        );
    }

    #[test]
    fn installer_document_source_line_rejects_paths_outside_workspace() {
        let workspace_root = Path::new(r"C:\rust\actiona4");
        let staged_file = StagedPackagedFile {
            source_path: PathBuf::from(r"C:\elsewhere\README.md"),
            destination_name: "README.md".to_owned(),
        };

        let error = installer_document_source_line(workspace_root, &staged_file).unwrap_err();

        assert!(
            error
                .to_string()
                .contains("Staged installer document is outside the workspace")
        );
    }
}

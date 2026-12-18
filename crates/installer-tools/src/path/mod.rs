use std::{
    env::{join_paths, split_paths},
    path::Path,
};

use eyre::{Result, eyre};

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use unix::{
    expand_environment_variables, normalize_path_entry, read_path_entries, strings_equal,
    write_path_entries,
};
#[cfg(windows)]
use windows::{
    expand_environment_variables, normalize_path_entry, read_path_entries, strings_equal,
    write_path_entries,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathScope {
    User,
    System,
}

pub fn add_directory_to_path(path_scope: PathScope, directory_path: &str) -> Result<bool> {
    let directory_entry = normalize_path_entry(directory_path);
    if directory_entry.is_empty() {
        return Err(eyre!("Directory path cannot be empty."));
    }

    let path_entries = read_path_entries(path_scope)?;
    if path_contains_entry(&path_entries, &directory_entry) {
        return Ok(false);
    }

    let mut updated_path_entries = path_entries;
    updated_path_entries.push(directory_entry);
    write_path_entries(path_scope, &updated_path_entries)?;
    Ok(true)
}

pub fn remove_directory_from_path(path_scope: PathScope, directory_path: &str) -> Result<bool> {
    let normalized_directory_path = normalize_path_entry(directory_path);
    if normalized_directory_path.is_empty() {
        return Err(eyre!("Directory path cannot be empty."));
    }

    let path_entries = read_path_entries(path_scope)?;
    let mut updated_path_entries = Vec::with_capacity(path_entries.len());
    let mut removed_any_entry = false;

    for path_entry in path_entries {
        // Removing one PATH entry must not remove other aliases the user configured.
        if path_entry_matches(&path_entry, &normalized_directory_path, strings_equal) {
            removed_any_entry = true;
            continue;
        }

        updated_path_entries.push(path_entry);
    }

    if !removed_any_entry {
        return Ok(false);
    }

    write_path_entries(path_scope, &updated_path_entries)?;
    Ok(true)
}

pub fn is_directory_in_path(path_scope: PathScope, directory_path: &Path) -> Result<bool> {
    let directory_entry = normalize_path_entry(&directory_path.to_string_lossy());
    let path_entries = read_path_entries(path_scope)?;
    Ok(path_contains_entry(&path_entries, &directory_entry))
}

/// Whether `executable_name` exists in any user or system PATH directory other than
/// `excluded_directory`.
pub fn is_executable_in_path(executable_name: &str, excluded_directory: &str) -> Result<bool> {
    let mut path_entries = read_path_entries(PathScope::User)?;
    path_entries.extend(read_path_entries(PathScope::System)?);
    Ok(path_entries_contain_executable(
        &path_entries,
        executable_name,
        excluded_directory,
    ))
}

fn path_entries_contain_executable(
    path_entries: &[impl AsRef<str>],
    executable_name: &str,
    excluded_directory: &str,
) -> bool {
    path_entries
        .iter()
        .map(AsRef::as_ref)
        .filter(|path_entry| !path_entry_matches(path_entry, excluded_directory, same_directory))
        .any(|path_entry| {
            Path::new(&expand_environment_variables(path_entry))
                .join(executable_name)
                .is_file()
        })
}

fn path_contains_entry(path_entries: &[impl AsRef<str>], directory_path: &str) -> bool {
    path_entries
        .iter()
        .any(|path_entry| path_entry_matches(path_entry.as_ref(), directory_path, same_directory))
}

fn path_entry_matches(
    path_entry: &str,
    directory_path: &str,
    matches: fn(&str, &str) -> bool,
) -> bool {
    let normalized_entry = normalize_path_entry(path_entry);
    if normalized_entry.is_empty() {
        return false;
    }

    let normalized_directory_path = normalize_path_entry(directory_path);
    if normalized_directory_path.is_empty() {
        return false;
    }

    let expanded_entry = normalize_path_entry(&expand_environment_variables(&normalized_entry));
    let expanded_directory_path =
        normalize_path_entry(&expand_environment_variables(&normalized_directory_path));

    matches(&expanded_entry, &expanded_directory_path)
}

fn same_directory(left: &str, right: &str) -> bool {
    // PATH may contain missing directories or unexpanded environment variables.
    if Path::new(left).is_dir()
        && Path::new(right).is_dir()
        && let Ok(same) = same_file::is_same_file(left, right)
    {
        return same;
    }
    strings_equal(left, right)
}

pub(super) fn strip_surrounding_quotes(path_entry: &str) -> &str {
    path_entry
        .strip_prefix('"')
        .and_then(|unquoted| unquoted.strip_suffix('"'))
        .unwrap_or(path_entry)
}

pub(super) fn split_path_entries(path_value: &str) -> Vec<String> {
    split_paths(path_value)
        .map(|path_entry| normalize_path_entry(&path_entry.to_string_lossy()))
        .filter(|path_entry| !path_entry.is_empty())
        .collect()
}

pub(super) fn join_path_entries(path_entries: &[impl AsRef<str>]) -> Result<String> {
    join_paths(
        path_entries
            .iter()
            .map(|path_entry| path_entry.as_ref())
            .filter(|path_entry| !path_entry.is_empty()),
    )
    .map(|path_value| path_value.to_string_lossy().into_owned())
    .map_err(|error| eyre!("Failed to serialize PATH entries: {error}"))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::{
        path_contains_entry, path_entries_contain_executable, path_entry_matches, strings_equal,
    };

    #[test]
    fn path_entries_resolve_directory_aliases_and_keep_missing_names() {
        let directory = tempdir().unwrap();
        let child = directory.path().join("child");
        fs::create_dir(&child).unwrap();
        let alias = child.join("..");
        let entries = [alias.to_str().unwrap()];
        let path = directory.path().to_str().unwrap();
        assert!(path_contains_entry(&entries, path));
        assert!(!path_entry_matches(entries[0], path, strings_equal));
        fs::write(directory.path().join("actiona-run.exe"), "").unwrap();
        assert!(!path_entries_contain_executable(
            &entries,
            "actiona-run.exe",
            path
        ));
        let missing = directory.path().join("missing");
        let missing = missing.to_str().unwrap();
        assert!(path_contains_entry(&[missing], missing));
    }

    #[test]
    fn path_entries_contain_executable_ignores_the_excluded_directory() {
        let excluded = tempdir().unwrap();
        let other = tempdir().unwrap();
        let empty = tempdir().unwrap();
        fs::write(excluded.path().join("actiona-run.exe"), "").unwrap();

        let excluded_path = excluded.path().to_string_lossy().into_owned();
        let other_path = other.path().to_string_lossy().into_owned();
        let empty_path = empty.path().to_string_lossy().into_owned();

        assert!(!path_entries_contain_executable(
            &[&excluded_path, &empty_path],
            "actiona-run.exe",
            &excluded_path,
        ));

        fs::write(other.path().join("actiona-run.exe"), "").unwrap();
        assert!(path_entries_contain_executable(
            &[&excluded_path, &empty_path, &other_path],
            "actiona-run.exe",
            &excluded_path,
        ));
        assert!(path_entries_contain_executable(
            &[&excluded_path],
            "actiona-run.exe",
            &other_path,
        ));
    }
}

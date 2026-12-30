# Actiona 4 — Filesystem roadmap

**Next milestone — 1. Read and write files, with catalogue aliases.** Add the Filesystem category and let users find Append to text file through search.

Users should be able to rename a file, process a directory tree or wait for a download without writing JavaScript. Keep the common choices visible and put advanced options in collapsed sections.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | Read and write files, with catalogue aliases | Next |
| 2 | Create directories, check paths and inspect entries | Planned |
| 3 | Copy, move and rename | Planned |
| 4 | Trash and permanent deletion | Planned |
| 5 | List and iterate over directory entries | Planned |
| 6 | Wait for path changes | Planned |

### Shared conventions

Pair every visual action with a typed API in core. Share the Rust implementation between both entry points. Build on the existing APIs below. The examples describe the intended API as each milestone lands.

- Use `File` for text and binary contents, `Directory` for creation and traversal, `Filesystem` for operations on either kind of entry, and `Path` for manipulating path strings.
- Accept scriptable paths. Offer native pickers for existing files, folders, either kind of entry and new output paths. Allow users to type paths that do not yet exist.
- Resolve relative paths against the script's directory. For an unsaved script, use the execution working directory. Apply the same rule to actions and TypeScript.
- Include the operation and relevant paths in errors. Keep missing entries distinct from permission and I/O failures.

## 1. Read and write files, with catalogue aliases

| Action | Inputs | Result |
| --- | --- | --- |
| Read text file | File, encoding, remove BOM | String variable |
| Read binary file | File | `Uint8Array` variable |
| Write text file | File, multiline text, mode | Written file |
| Write binary file | File, byte data, mode | Written file |

Use `File.readText()`, `readBytes()`, `writeText()` and `writeBytes()`. Preserve binary data through a read and write round trip. Default text to UTF-8, strip a leading BOM on read and preserve line endings. Offer encoding, line endings and an optional final newline as advanced text write settings.

Support Overwrite (default), Append and Create only if absent. Enforce exclusive creation when opening the file. Make creation of missing parent directories optional and off by default for writes.

### Catalogue aliases and presets

Let any action declare localized search aliases with optional initial parameter values. Start with Append to text file and add the other presets alongside their actions.

| Search result | Action inserted | Initial settings |
| --- | --- | --- |
| Append to text file | Write text file | Append |
| If file exists | If path exists | File |
| If directory exists | If path exists | Directory |
| Move | Move or rename | Directory |
| Rename | Move or rename | New name |
| Move to trash / Move to Recycle Bin | Delete | Move to trash |
| Permanently delete | Delete | Permanently delete |
| For each file in directory | For each directory entry | Files |
| For each folder in directory | For each directory entry | Directories |

Show each action once when browsing. Rank an exact alias match first in search and avoid duplicate results for the same action and settings. Apply presets only when the user explicitly inserts the matching result, including by keyboard or drag and drop. Typing a query alone must never change a default.

After insertion, all parameters remain editable. Derive the summary from the current values. Save only the ordinary action and its parameters. Verify that changing a preset, undoing, redoing and reopening the script preserves the user's edits without requiring an alias at runtime.

## 2. Create directories, check paths and inspect entries

**Create directory** uses `Directory.create()`. Create missing parents by default and accept an existing directory in this mode. Fail if a file occupies the requested path.

**If path exists** provides True and False branches. Choose Any (default), File, Directory or Symbolic link and Exists (default) or Does not exist. Apply the type test before negation. A directory at the requested path makes If file exists false.

Use `Filesystem.exists()`, `isFile()`, `isDirectory()` and `isSymlink()`. Follow the target for file and directory checks. Inspect the link itself for symbolic link checks, including broken links. Propagate access failures instead of treating them as absence.

**Get path information** stores the result of `Filesystem.info(path)` in a variable. Share entry properties with directory traversal so both support the same editor property picker.

## 3. Copy, move and rename

Provide **Copy** and **Move or rename** for both files and directories. Use the same destination controls for both. For a source of `/in/report.txt`, the editor resolves the destination as follows.

| Mode | User enters | Destination |
| --- | --- | --- |
| Directory (default) | `/archive` | `/archive/report.txt` |
| New name | `final.txt` | `/in/final.txt` |
| Full path | `/archive/final.txt` | `/archive/final.txt` |

Adapt the label and picker to the mode. New name accepts a single filename and keeps the original parent. Show “Rename report.txt to final.txt” in the script when renaming in place. A search for Rename opens directly in this mode.

Pass complete source and destination paths to `Filesystem.copy()` and `Filesystem.move()`. Copy directory trees recursively. Create missing parents by default. Offer Error (default), Skip, Overwrite and Automatically rename for conflicts. Define directory collision behavior explicitly before enabling overwrite. Reject copying or moving a directory inside itself. For cross-volume moves, remove the source only after a successful copy.

## 4. Trash and permanent deletion

Provide one **Delete** action for files and directories. Default to Move to trash on Linux and Move to Recycle Bin on Windows. Use `Filesystem.moveToTrash(path)`. If the location does not support trash, report the error. Never fall back to permanent deletion.

For Permanently delete, use `Filesystem.remove(path, { recursive: true })`. Enable recursion by default for directories. Turning it off requires an empty directory. Hide the recursion setting for trash. Offer Ignore if missing under Advanced, off by default.

Reject empty paths and filesystem roots. Delete links themselves without walking their targets. Show the selected method in the action summary, especially for permanent deletion.

## 5. List and iterate over directory entries

**List directory** returns an array through `Directory.listEntries()`. **For each directory entry** uses a lazy `Directory.walk()` iterator and a Body branch. Support Break, Continue and cancellation. Release traversal resources on early exit. Keep the existing array-based For Each available for scripts that need a complete list before processing.

Share traversal options and matching rules. Default the loop to files, the list to all entries and recursion to off. Allow files, directories or both. Support multiple filename globs, exclusions, maximum depth, hidden entries, sorting and an error or skip policy for inaccessible subdirectories. Never follow directory links by default. Detect cycles if following links is enabled.

Match filenames independently of descent. A filter of `*.pdf` must still find `invoices/january.pdf`. Sort by name within each directory by default so traversal can begin without collecting the entire tree.

Expose `entry` by default. Let users pick properties such as `path`, `relativePath`, `fileName`, `extension`, `parent`, `isFile`, `isDirectory`, `isSymlink`, `size` and `modifiedTime`. Compute relative paths from the traversal root. Avoid unnecessary metadata requests on network shares.

For example, a user can select For each file in directory, enable recursion, filter for PDFs and choose the entry's path as the source of a Move action. In TypeScript, preserve the original subdirectories with `entry.relativePath`.

```ts
for await (const entry of Directory.walk("inbox", {
    recursive: true,
    patterns: ["*.pdf"],
    include: EntryType.Files,
})) {
    await Filesystem.move(entry.path, Path.join("archive", entry.relativePath));
}
```

## 6. Wait for path changes

Make **Wait for path** waitable so it works with And, Or, timeout and cancellation. Expose the same conditions through `Filesystem.waitForPath()`. Support appearance, disappearance, modification, reaching a minimum size and remaining stable for a duration.

Start with a configurable 200 ms poll interval and a one-second stability window. Require the file to exist and its size and modification time to stay unchanged throughout the window. Restart the window on change or disappearance. Explain that a paused download can also appear stable.

## Verification

For each milestone, test the actions and their TypeScript equivalents on Linux and Windows, document the API and regenerate declarations. Use temporary trees for destructive tests. Cover binary round trips, preset insertion and persistence, broken links, access errors, destination conflicts, early loop exits and cancellation. Verify that a failed trash operation leaves the original entry intact.

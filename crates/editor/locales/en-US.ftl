editor-menu-file =
    .label = File
    .accesskey = F

editor-menu-file-new =
    .label = New Script
    .accesskey = N

editor-menu-file-open =
    .label = Open Script…
    .accesskey = O

editor-menu-file-recent =
    .label = Open Recent

editor-menu-file-clear-recent =
    .label = Clear Recent Scripts

editor-menu-file-save =
    .label = Save Script
    .accesskey = S

editor-menu-file-save-as =
    .label = Save As…
    .accesskey = A

editor-menu-file-save-copy-as =
    .label = Save Copy As…
    .accesskey = C

editor-menu-file-quit =
    .label = Quit
    .accesskey = Q

editor-menu-edit =
    .label = Edit
    .accesskey = E

editor-menu-edit-undo =
    .label = Undo
    .history-label = { editor-menu-edit-undo.label } { $edit }
    .accesskey = U

editor-menu-edit-redo =
    .label = Redo
    .history-label = { editor-menu-edit-redo.label } { $edit }
    .accesskey = R

editor-history-insert = inserting an action
editor-history-move =
    { $count ->
        [one] moving an action
       *[other] moving { $count } actions
    }
editor-history-copy =
    { $count ->
        [one] copying an action
       *[other] copying { $count } actions
    }
editor-history-cut =
    { $count ->
        [one] cutting an action
       *[other] cutting { $count } actions
    }
editor-history-paste =
    { $count ->
        [one] pasting an action
       *[other] pasting { $count } actions
    }
editor-history-duplicate =
    { $count ->
        [one] duplicating an action
       *[other] duplicating { $count } actions
    }
editor-history-delete =
    { $count ->
        [one] deleting an action
       *[other] deleting { $count } actions
    }
editor-history-edit-label = editing a label
editor-history-edit-comment = editing a comment

editor-menu-edit-cut =
    .label = Cut
    .accesskey = T

editor-menu-edit-copy =
    .label = Copy
    .accesskey = C

editor-menu-edit-paste =
    .label = Paste
    .accesskey = E

editor-menu-edit-duplicate =
    .label = Duplicate
    .accesskey = L

editor-menu-edit-filter =
    .label = Filter Script Actions
    .accesskey = F

editor-menu-edit-select-all =
    .label = Select All
    .accesskey = A

editor-menu-edit-select-none =
    .label = Select None
    .accesskey = N

editor-menu-edit-invert-selection =
    .label = Invert Selection
    .accesskey = I

editor-menu-edit-delete-action =
    .label = Delete Action
    .accesskey = D

editor-menu-edit-move-up =
    .label = Move Action Up
    .accesskey = P

editor-menu-edit-move-down =
    .label = Move Action Down
    .accesskey = W

editor-menu-tools =
    .label = Tools
    .accesskey = T

editor-menu-tools-command-palette =
    .label = Command Palette…
    .accesskey = C

editor-menu-tools-settings =
    .label = Settings…
    .accesskey = S
editor-menu-tools-keyboard-shortcuts =
    .label = Keyboard Shortcuts…
    .accesskey = K

editor-command-palette-placeholder = Search commands…
editor-command-palette-empty = No matching commands

editor-menu-script =
    .label = Script
    .accesskey = S

editor-menu-window =
    .label = Window
    .accesskey = W

editor-menu-window-toolbar =
    .label = Toolbar
    .accesskey = T

editor-menu-help =
    .label = ?
    .accesskey = ?

editor-panel-actions = Actions
editor-action-filter-placeholder = Filter actions…
editor-panel-script = Script
editor-script-filter-placeholder = Filter script actions…
editor-script-filter-scope = Filter by
editor-script-filter-everything = Everything
editor-script-filter-name = Action name
editor-script-no-matches = No matching actions
editor-script-empty = Drag an action here to start your script
editor-untitled = Untitled
editor-opening = Opening script…
editor-open-failed = Couldn’t open the script
editor-new-question = Save changes before creating a new script?
editor-copy-suffix = Copy
editor-save-copy-same-path = Choose a different file. This path points to the current script.
editor-open-question = Save changes before opening another script?
editor-open-invalid = Select a single .actiona file.
editor-save-preparing = Preparing script…
editor-save-copying = Copying script…
editor-save-writing = Saving script…
editor-save-failed = Couldn’t save the script
editor-save-conflict = The file changed on disk. Use Save As to save your changes to another file.
editor-save-cancel = Cancel
editor-close-question = Save changes before quitting?
editor-close-save = Save
editor-close-discard = Discard

editor-settings-title = Settings
editor-settings-general = General
editor-settings-updates = Updates
editor-settings-recent-files = Maximum recent files
editor-settings-recent-files-help = Set to 0 to stop recording recent files.
editor-settings-undo-history-limit = Undo history limit
editor-settings-undo-history-limit-help = Maximum number of script edits kept for undo and redo. Set to 0 to disable the history.
editor-settings-update-check = Check for updates automatically
editor-settings-update-check-help = Checks if a new version of Actiona is available.
editor-settings-update-check-now = Check for Updates Now
editor-settings-update-checking = Checking…
editor-settings-update-current = Actiona is up to date.
editor-settings-update-available = Update available
editor-settings-update-failed = Couldn’t check for updates. Try again.
editor-settings-language = Language
editor-settings-language-system = System
editor-settings-theme = Theme
editor-settings-theme-system = System
editor-settings-theme-light = Light
editor-settings-theme-dark = Dark
editor-settings-save-failed = Couldn’t save the change. Check the configuration file and try again.
editor-shortcuts-title = Keyboard Shortcuts
editor-shortcuts-scope-editor = Editor
editor-shortcuts-scope-script = Script Panel
editor-shortcuts-search = Search commands or shortcuts
editor-shortcuts-empty = No matching shortcuts
editor-shortcuts-command-column = Command
editor-shortcuts-binding-column = Shortcut
editor-shortcuts-scope-column = Scope
editor-shortcuts-change = Change Shortcut
editor-shortcuts-recording = Press a key combination
editor-shortcuts-clear = Clear
editor-shortcuts-reset = Reset to default
editor-shortcuts-unassigned = Unassigned
editor-shortcuts-save = Save
editor-shortcuts-cancel = Cancel
editor-shortcuts-reassign = Reassign
editor-shortcuts-conflict = Already assigned to { $command }.
editor-shortcuts-invalid-key = Choose another key combination.
editor-shortcuts-invalid-settings = The saved shortcuts contain invalid or conflicting bindings. The default shortcuts are active.

editor-script-label = Label
editor-script-type = Action type
editor-script-parameters = Summary
editor-script-comment = Comment
editor-script-cut = { editor-menu-edit-cut.label }
editor-script-copy = { editor-menu-edit-copy.label }
editor-script-duplicate = { editor-menu-edit-duplicate.label }
editor-script-cut-contents = Cut contents
editor-script-copy-contents = Copy contents
editor-script-paste-before = Paste before
editor-script-paste-branch = Paste into branch
editor-script-paste-end = Paste at end
editor-script-delete = Delete
editor-script-expand = Expand
editor-script-collapse = Collapse
editor-script-edit-label = Edit label
editor-script-edit-comment = Edit comment
editor-script-comment-edit-keys = Enter to apply · Shift+Enter for a new line
editor-script-duplicate-label = This label is already in use.
editor-script-edit-failed = This row is no longer available.
editor-script-reset-column-layout = Reset Column Layout
editor-script-fit-column = Fit Column to Contents
editor-script-drag-more = … and { $count } more

editor-branch =
    .body = Body
    .ok = OK
    .yes = Yes
    .no = No
    .cancel = Cancel
    .true = True
    .false = False
    .timeout = Timeout
    .pressed = Pressed
    .released = Released
    .default = Default

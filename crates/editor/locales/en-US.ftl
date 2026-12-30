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
editor-history-invert-enabled = inverting enabled states
editor-history-enable = enabling rows
editor-history-disable = disabling rows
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

editor-menu-edit-selection =
    .label = Selection

editor-menu-edit-enabled-state =
    .label = Enable/Disable

editor-menu-edit-enable-selection =
    .label = Enable Selection

editor-menu-edit-disable-selection =
    .label = Disable Selection

editor-menu-edit-invert-enabled =
    .label = Invert Selected States

editor-menu-edit-enable-all =
    .label = Enable All

editor-menu-edit-disable-all =
    .label = Disable All

editor-menu-edit-toggle-enabled =
    .label = Enable or Disable
    .accesskey = E

editor-menu-edit-filter =
    .label = Filter Actions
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

editor-menu-script-run =
    .label = Run
    .accesskey = R

editor-menu-script-stop =
    .label = Stop
    .accesskey = S

editor-interactive-unavailable = Interactive tools unavailable
editor-execution-starting = Starting…
editor-execution-running = Running
editor-execution-stopping = Stopping…
editor-execution-completed = Completed
editor-execution-stopped = Stopped
editor-execution-forced = Worker terminated after timeout
editor-execution-failed = Script failed
editor-execution-worker-failed = Worker failed

editor-menu-window =
    .label = Window
    .accesskey = W

editor-menu-window-toolbar =
    .label = Toolbar
    .accesskey = T

editor-menu-window-actions =
    .label = Actions
    .accesskey = A

editor-menu-window-parameters =
    .label = Parameters
    .accesskey = P

editor-panel-detach = Detach
editor-panel-dock = Dock
editor-panel-close = Close

editor-menu-help =
    .label = ?
    .accesskey = ?
editor-menu-help-help =
    .label = Help
    .accesskey = H
editor-menu-help-about =
    .label = About…
    .accesskey = A

editor-about-title = About Actiona
editor-about-tagline = Desktop automation since 2005
editor-about-license = { $license } License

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
editor-close-question = Save changes before quitting?
editor-close-save = Save
editor-close-discard = Discard

editor-settings-title = Settings
editor-settings-search = Search settings…
editor-settings-empty = No matching settings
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
editor-script-enable = Enable
editor-script-disable = Disable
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

editor-panel-parameters = Parameters
editor-param-empty = Select one or more actions of the same type.
editor-param-branches = Branches don't have parameters.
editor-param-none = No parameters
editor-param-pick-file = Choose a file…
editor-param-pick-folder = Choose a folder…
editor-param-text-hint = Enter text
editor-param-modified = { $count } modified
editor-param-mixed = Multiple values
editor-param-variable-hint = e.g. my_variable
    .help = Enter `my_variable` to access the result as `vars.my_variable` in scripts.
editor-param-expression-hint = JS/TS expression
editor-param-label-hint = Choose or enter a label
editor-param-duration-hint = e.g. 500 ms
    .help = Enter a duration such as 500 ms or 1 min 30 s. Numbers alone mean milliseconds.
editor-param-durations = Choose a duration
# Unit labels are also accepted as input. Use .aliases for other spellings,
# separated by commas. Keep each spelling a single word.
editor-duration-ns = ns
editor-duration-us = µs
editor-duration-ms = ms
editor-duration-s = s
editor-duration-min = min
editor-duration-hour = hour
editor-param-clear = Unset value
editor-param-value = Value
editor-param-script = Script expression
editor-param-expr = Expr
editor-param-coordinates = Coordinates
editor-param-expand = Open multiline editor
editor-param-apply = Apply
editor-param-labels = Choose a label
editor-param-required = Choose a value.
editor-param-integer = Enter a whole number.
editor-param-unsigned-integer = Enter a non-negative whole number.
editor-param-decimal = Enter a finite number.
editor-param-min = Enter a value of at least { $limit }.
editor-param-max = Enter a value of at most { $limit }.
editor-param-length = Enter at most { $limit } characters.
editor-param-schema-invalid = Invalid JSON Schema. { $detail }
editor-param-schema-object = Native structured output requires a JSON Schema object.
editor-param-position = Enter a whole number for both X and Y.
editor-param-pick-position = Hold and drag to pick a screen position. Release to select or press Esc to cancel.
editor-param-insert-position = Hold and drag to pick a screen position. Release to insert new Point(x, y) or press Esc to cancel.
editor-param-pick-position-wayland = Position picking is unavailable on Wayland. Enter X and Y manually.
editor-param-duration = Enter a duration such as 500ms or 2s.
editor-param-no-undo = Undo is disabled. Removing a branch permanently deletes its actions.
editor-history-edit-parameter = editing a parameter
editor-platform-supported = Supported on { $platform }
editor-platform-unsupported = Not supported on { $platform }

editor-array-edit = Edit array items
editor-branches-edit = Edit branches
editor-cases-edit = Edit cases
editor-cases-add = Add case
editor-cases-empty = No cases
editor-cases-expression = Case expression
editor-cases-required = Enter an expression for this case.
editor-cases-hint = The first matching case runs. If none match, the Default branch runs.
editor-cases-example = e.g. "ready", 42 or vars.status
editor-input-name = { $index }. { $name }
editor-input-edit = Edit wait conditions
editor-input-add = Add condition
editor-input-group = Add group
editor-input-required = Add at least one condition to this group.
editor-input-invalid = Remove this action. It cannot be used as a wait.
editor-input-all = Wait until all conditions are met.
editor-input-any = Continue when any condition is met.
editor-input-timeout = Timeout { $value }

editor-list-empty = No items
editor-list-add = Add item
editor-list-up = Move up
editor-list-down = Move down
editor-list-remove = Remove
editor-list-mixed = Multiple values. Applying this list replaces the lists on all selected actions.
editor-branches-add = Add branch
editor-branch-name = Branch name
editor-branches-empty = Enter a branch name.
editor-branches-duplicate = Each branch needs a unique name.
editor-array-text = Text
editor-array-number = Number
editor-array-boolean = Boolean
editor-array-null = Null
editor-array-expression = Expression
editor-array-expression-required = Enter an expression for this item.
editor-array-first = First value
editor-array-second = Second value

editor-ai-disabled = AI is disabled
editor-ai-refresh = Refresh the public catalogue from models.dev. No API key is sent.
editor-ai-image-refresh = Refresh models.dev. If OpenAI image suggestions are missing, also list models with the saved OpenAI key.
editor-ai-image-failed = Could not refresh image models. Check the saved connection and retry.
editor-ai-server-refresh = List models using the saved server and its credentials. Save changes first.
editor-ai-server-failed = Could not list models. Check the saved connection and retry.
editor-ai-installed-models = Installed models
editor-ai-available-models = Available models
editor-ai-local-refresh = Refresh local models
editor-ai-local-failed = Could not list local models. Check that the server is running and retry, or enter a model ID manually.
editor-ai-server-models = Models on this server
editor-ai-server-unverified = Text support unverified
editor-ai-cancel = Cancel loading models
editor-ai-failed = Could not refresh models.dev. The offline catalogue is still available. Click to retry.
editor-ai-selection = Public catalogue · Access depends on your account
editor-ai-default = Connection default
editor-ai-manual = Enter a model ID manually…
editor-ai-empty = No suggested text models for this connection
editor-ai-snapshots = Dated snapshots
editor-ai-browse = Return to the model list
editor-ai-search = Search by model name or ID
editor-ai-rates = Base USD per million tokens (input / output)
editor-ai-context-short = context
editor-ai-context = context tokens
editor-ai-output = maximum output tokens
editor-settings-ai = AI
editor-settings-disable-ai = Disable AI
editor-settings-disable-ai-help = In the editor and runner, AI actions fail when a script reaches them. Saved connections and API keys are kept.
editor-ai-manage = Manage connections…
editor-ai-connections = AI connections
editor-ai-connections-help = Manage accounts, API keys and models for the editor and runner on this computer.
editor-ai-first = Connect your first AI provider
editor-ai-add = Add connection…
editor-ai-choose-provider = Choose a provider
editor-ai-generation = Generate text and numbers
editor-ai-discovery = Discovery only. These connections cannot run generation actions yet.
editor-ai-name = Connection name
editor-ai-endpoint = Server URL
editor-ai-reset = Reset
editor-ai-endpoint-warning = Changing servers clears saved defaults. Replace or remove the previous key before saving.
editor-ai-key = API key
editor-ai-configured = Configured
editor-ai-add-key = Add key…
editor-ai-replace-key = Replace key…
editor-ai-remove-key = Remove key
editor-ai-removing = Key will be removed on save
editor-ai-undo-key = Undo
editor-ai-text-model = Default text model
editor-ai-no-model = No default model
editor-ai-default-account = ★ Default account
editor-ai-make-default = Make default account
editor-ai-defaults = Automatic defaults
editor-ai-size-suggestions = Size suggestions
editor-ai-quality-suggestions = Quality suggestions
editor-ai-image-model = Default image model
editor-ai-empty-images = No suggested image models. Refresh a saved connection or enter a model ID.
editor-ai-text-defaults = Text, number and JSON generation
editor-ai-image-defaults = Image generation
editor-ai-defaults-help = These choices apply immediately when a script leaves the provider unspecified.
editor-ai-automatic = Automatic
editor-ai-unsupported-default = The current default cannot run generation actions.
editor-ai-no-match = No matching connection.
editor-ai-ambiguous = Several providers match. Choose a connection below.
editor-ai-test = Test connection
editor-ai-stop-test = Cancel test
editor-ai-test-ok = Model catalogue accessible. No generation request was sent.
editor-ai-delete = Delete
editor-ai-delete-help = Delete this connection, its stored key and its defaults? Scripts that refer to this account by name will need another connection.
editor-ai-replacement = Choose the new default account.
editor-ai-save = Save
editor-ai-working = Working…
editor-ai-saved = Changes saved.
editor-ai-discard-question = Discard your unsaved changes to this connection?
editor-ai-discard = Discard changes
editor-ai-keep = Keep editing
editor-ai-empty-name = Enter a connection name.
editor-ai-duplicate = This provider already has an account with that name.
editor-ai-key-required = Enter a valid API key on a single line.
editor-ai-invalid-url = Enter an HTTP or HTTPS URL without credentials, a query or a fragment.
editor-ai-insecure = An API key requires HTTPS unless the server is on this computer.
editor-ai-change-key = Replace or remove the key when changing servers.
editor-ai-invalid-model = Check the model ID.
editor-ai-unsupported = API key storage is currently available only on Linux.
editor-ai-locked = Unlock your system keyring and try again.
editor-ai-cancelled = Authentication cancelled.
editor-ai-keyring = The system keyring is unavailable. Check your Secret Service session.
editor-ai-rollback = Changes were not saved. A new key may remain in the system keyring.
editor-ai-cleanup = Changes saved. The old key could not be removed from the keyring.
editor-ai-changed = The connection or defaults changed. Reopen the connection manager to see the latest settings.
editor-ai-auth = The server rejected the API key (401).
editor-ai-forbidden = Access to the catalogue was denied (403).
editor-ai-rate = Rate limit reached. Try again later (429).
editor-ai-timeout = The server took too long to respond.
editor-ai-redirect = The server redirected the request. Check the URL.
editor-ai-response = The server returned an invalid or oversized catalogue.
editor-ai-network = Could not access the catalogue. Check the server URL and network.
editor-ai-save-failed = Could not save connections. Check file permissions.
editor-ai-load-failed = Could not load connections. Check the settings and reopen the connection manager.

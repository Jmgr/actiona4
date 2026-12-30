run-no-args =
    Actiona Run is a command-line tool.

    Use it from a terminal, for example:
      actiona-run script.ts
      actiona-run script.actiona
      actiona-run repl

    For full help, run:
      actiona-run --help
run-exit-status = actiona-run exited with status { $status }
run-setup = First time setup
run-add-path = Add actiona-run to the PATH?
run-check-updates = Enable automatic update checks?
run-telemetry = Help us improve Actiona by sharing anonymous usage data?
run-export-path = To use actiona-run in this session, run:
run-restart-terminal = Please restart your terminal for the PATH change to take effect.
run-setup-finished = Setup finished
run-hidden = hidden
run-repl-welcome = Actiona Run 💻 REPL (Read-Eval-Print-Loop)
run-repl-help =
    Use Ctrl+D or enter ".exit" to exit.
    Enter ".help" to display help.
run-repl-keyboard =
    Keyboard:
      Ctrl+C  Cancel current input
      Ctrl+D  Exit the REPL
run-repl-await = (hint: call { $code })
run-repl-exit = (hint: press Ctrl+D to exit)

ai-key = Enter API key for { $provider } ({ $name })
ai-remove = Remove { $provider } ({ $name }) and its saved key?
ai-tested = Model catalogue accessible for { $provider } ({ $name }).
ai-added = Connection added.
ai-rename-warning = Warning: scripts using the previous connection name may need updating.
ai-updated = Connection updated.
ai-remove-warning = Warning: scripts using this connection name may stop working.
ai-cancelled = Cancelled.
ai-removed = Connection removed.
ai-provider-updated = Provider default updated.
ai-capability-updated = Capability default updated.
ai-capability-cleared = Capability default cleared.
ai-catalogue = catalogue
ai-unsupported = unsupported
ai-unknown = unknown
ai-model-warning = Warning: could not read details for { $model } ({ $error })
ai-empty = The model catalogue is empty.
ai-context = Context window { $count } tokens
ai-pricing = Base USD per million tokens  input { $input }  output { $output }
ai-kind = KIND
ai-model-name = DISPLAY NAME
ai-capabilities = CAPABILITIES (others unknown)
ai-provider = PROVIDER
ai-name = NAME
ai-locality = LOCALITY
ai-api-key = API KEY
ai-default = DEFAULT
ai-models = ENDPOINT  TEXT MODEL  IMAGE MODEL
ai-configured = Configured
ai-none = None
ai-provider-capabilities = CAPABILITIES (? = unknown)
ai-required = Required
ai-optional = Optional
ai-scope = SCOPE
ai-capability = CAPABILITY

update-available = Actiona Run update available
update-available-body = Version { $version } is available. Download: { $url }
update-failed = Unable to check for Actiona Run updates
update-failed-body = Actiona Run has been unable to check for updates recently. Visit { $url } to see if a new version is available.
update-download = Download
update-website = Open website
update-current = { $app } is up to date (version { $version }).
update-heading = NEW VERSION AVAILABLE
update-now = just now
update-ago = { $duration } ago
update-details =
    You are running { $app } version { $current }. The latest version is { $latest },
    released { $when }.
update-summary = New version available for { $app }: { $latest } (current { $current }). Download: { $url }

init-created = Created { $path }
init-updated = Updated { $path }
init-skip-config = Skipped tsconfig.json (already exists)
init-skip-types = Skipped index.d.ts (already up to date)
macro-recording = Recording… Press { $keys } to stop.
macro-timeout = (timeout: { $duration })
macro-recorded = Recorded { $count } events ({ $duration }).
macro-saved = Saved to { $path }
macro-loaded = Loaded macro: { $count } events, { $duration }.
macro-replay = Replaying at { $speed }x speed…
macro-playing = Playing: { $done }/{ $total } events ({ $percent }%)
macro-done = Done.

ai-unknown-provider = unknown AI provider, see `actiona-run ai providers`
ai-scope-error = expected scope any, local or cloud
ai-unknown-capability = unknown capability, see `actiona-run ai providers`
ai-invalid-url = invalid server URL
ai-key-read = could not read API key from stdin
ai-key-encoding = API key must be UTF-8
ai-key-lines = expected a single line containing the API key
ai-key-empty = expected a non-empty API key
ai-key-redirect = redirect stdin for --key-stdin or use --with-key
ai-key-required = API key required, use --key-stdin with redirected input
ai-edit-empty = specify a change, see `actiona-run ai edit --help`
ai-remove-confirm = use --yes to remove a connection without an interactive terminal

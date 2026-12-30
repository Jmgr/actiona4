action-category =
    .ai = AI
    .mouse = Mouse
    .keyboard = Keyboard
    .window = Window
    .file-system = File system
    .data = Data
    .flow = Control flow
    .random = Random
    .system = System
    .clipboard = Clipboard
    .ui = UI

action-click =
    .name = Click
    .description = Click at a position on the screen.

action-click-position =
    .name = Position
    .description = Leave empty to click at the current cursor position.
    .placeholder = Current position

action-click-button =
    .name = Button
    .description = The mouse button to click.

action-click-relative-position =
    .name = Relative position
    .description = Whether the position is relative to the current cursor position.

action-click-amount =
    .name = Amount
    .description = The number of times to click.

action-click-interval =
    .name = Interval
    .description = The delay between consecutive clicks.

action-click-duration =
    .name = Duration
    .description = How long to hold each click.

enum-mouse-button =
    .left = Left
    .middle = Middle
    .right = Right
    .back = Back
    .forward = Forward

action-button-condition =
    .name = Button condition
    .description = Continue based on whether a mouse button is pressed.

action-double-click =
    .name = Double-click
    .description = Double-click at a position on the screen.

action-double-click-delay =
    .name = Delay
    .description = The delay between the two clicks.

action-get-cursor-position =
    .name = Get cursor position
    .description = Store the current mouse cursor position.

action-get-cursor-position-result =
    .name = Result
    .description = The variable that receives the cursor position.

action-message-box =
    .name = Message box
    .description = Show a message box and continue based on the selected button.

action-message-box-title =
    .name = Title
    .description = The title shown in the message box.
    .placeholder = No title

action-message-box-text =
    .name = Text
    .description = Enter text in the selected format or use a script expression to return text or an image.

action-message-box-format =
    .name = Format
    .description = Automatic detects HTML. Choose Plain text to display tags literally. Embed an image variable with <img src="vars.image"> in HTML or ![Preview](vars.image) in Markdown.

enum-message-box-format =
    .automatic = Automatic
    .plain-text = Plain text
    .html = HTML
    .markdown = Markdown

action-message-box-buttons =
    .name = Buttons
    .description = The set of buttons shown in the message box.

enum-message-box-buttons =
    .ok = OK
    .ok-cancel = OK / Cancel
    .yes-no = Yes / No
    .yes-no-cancel = Yes / No / Cancel

action-message-box-icon =
    .name = Icon
    .description = The icon shown in the message box.

enum-message-box-icon =
    .info = Info
    .warning = Warning
    .error = Error

action-message-box-button-labels = Button labels

action-message-box-ok-label =
    .name = OK label
    .description = The custom label for the OK button.
    .placeholder = Default label

action-message-box-yes-label =
    .name = Yes label
    .description = The custom label for the Yes button.
    .placeholder = { action-message-box-ok-label.placeholder }

action-message-box-no-label =
    .name = No label
    .description = The custom label for the No button.
    .placeholder = { action-message-box-ok-label.placeholder }

action-message-box-cancel-label =
    .name = Cancel label
    .description = The custom label for the Cancel button.
    .placeholder = { action-message-box-ok-label.placeholder }

action-move-cursor =
    .name = Move cursor
    .description = Move the mouse cursor to a position.

action-move-cursor-position =
    .name = Position
    .description = The screen position to move the cursor to.

action-move-cursor-speed =
    .name = Speed
    .description = The cursor movement speed in pixels per second.

action-move-cursor-tween =
    .name = Tween
    .description = The easing function used for cursor movement.

enum-tween =
    .back-in = Back in
    .back-in-out = Back in/out
    .back-out = Back out
    .bounce-in = Bounce in
    .bounce-in-out = Bounce in/out
    .bounce-out = Bounce out
    .circ-in = Circular in
    .circ-in-out = Circular in/out
    .circ-out = Circular out
    .cubic-in = Cubic in
    .cubic-in-out = Cubic in/out
    .cubic-out = Cubic out
    .elastic-in = Elastic in
    .elastic-in-out = Elastic in/out
    .elastic-out = Elastic out
    .expo-in = Exponential in
    .expo-in-out = Exponential in/out
    .expo-out = Exponential out
    .linear = Linear
    .quad-in = Quadratic in
    .quad-in-out = Quadratic in/out
    .quad-out = Quadratic out
    .quart-in = Quartic in
    .quart-in-out = Quartic in/out
    .quart-out = Quartic out
    .quint-in = Quintic in
    .quint-in-out = Quintic in/out
    .quint-out = Quintic out
    .sine-in = Sine in
    .sine-in-out = Sine in/out
    .sine-out = Sine out

action-move-cursor-perlin-scale =
    .name = Perlin scale
    .description = The scale of cursor movement noise.

action-move-cursor-perlin-amplitude =
    .name = Perlin amplitude
    .description = The amplitude of cursor movement noise.

action-move-cursor-target-randomness =
    .name = Target randomness
    .description = The maximum random offset from the target in pixels.

action-move-cursor-interval =
    .name = Interval
    .description = The delay between movement updates.

action-set-cursor-position =
    .name = Set cursor position
    .description = Set the mouse cursor position immediately.

action-set-cursor-position-position =
    .name = Position
    .description = The screen position to set the cursor to.

action-press =
    .name = Press
    .description = Press and hold a mouse button.

action-press-position =
    .name = Position
    .description = Leave empty to press at the current cursor position.
    .placeholder = { action-click-position.placeholder }

action-press-button =
    .name = Button
    .description = The mouse button to press.

action-release =
    .name = Release
    .description = Release a mouse button.

action-release-button =
    .name = Button
    .description = The mouse button to release. If unset, releases the most recently pressed button.
    .placeholder = { summary-last-button }

action-scroll =
    .name = Scroll
    .description = Scroll the mouse wheel.

action-scroll-amount =
    .name = Amount
    .description = Number of mouse wheel notches to scroll. Positive values scroll down or right, negative values scroll up or left. For example, −3 scrolls three notches up on the vertical axis. The distance depends on your system settings and the application.

action-scroll-axis =
    .name = Axis
    .description = The scroll axis.

enum-axis =
    .horizontal = Horizontal
    .vertical = Vertical

action-wait-for-button =
    .name = Wait for button
    .description = Wait until a mouse button is pressed or released.

action-wait-for-button-button =
    .name = Button
    .description = The mouse button to wait for. If unset, waits for any button.
    .placeholder = Any button

action-wait-for-button-direction =
    .name = Direction
    .description = The button direction to wait for. If unset, waits for either press or release.
    .placeholder = Any direction

enum-button-direction =
    .press = Press
    .release = Release

action-wait-for-movement =
    .name = Wait for movement
    .description = Wait until the mouse cursor moves.

action-wait-for-scroll =
    .name = Wait for scroll
    .description = Wait until the mouse wheel is scrolled.

action-wait-for-scroll-axis =
    .name = Axis
    .description = The scroll axis to wait for. If unset, waits for any axis.
    .placeholder = Any axis

enum-clipboard-mode =
    .clipboard = Standard
    .selection = Selection

-clipboard-modes = Use Ctrl+V to paste from the standard clipboard. On Linux, middle-click to paste the last text you selected.

action-clear-clipboard =
    .name = Clear clipboard
    .description = Clear the clipboard contents.

action-clear-clipboard-mode =
    .name = Clipboard
    .description = Choose which clipboard to clear. { -clipboard-modes }

action-get-clipboard-text =
    .name = Get clipboard text
    .description = Store the current clipboard text.

action-get-clipboard-text-result =
    .name = Result
    .description = The variable that receives the clipboard text.

action-get-clipboard-text-mode =
    .name = Clipboard
    .description = Choose which clipboard to read from. { -clipboard-modes }

action-set-clipboard-text =
    .name = Set clipboard text
    .description = Set the clipboard text.

action-set-clipboard-text-text =
    .name = Text
    .description = The text to write to the clipboard.

action-set-clipboard-text-mode =
    .name = Clipboard
    .description = Choose which clipboard to write to. { -clipboard-modes }

action-wait-for-clipboard-changed =
    .name = Wait for clipboard changed
    .description = Wait until the clipboard contents change.

action-wait-for-clipboard-changed-check-interval =
    .name = Check interval
    .description = The delay between clipboard checks.

action-wait-for-clipboard-changed-mode =
    .name = Clipboard
    .description = Choose which clipboard to watch for changes. { -clipboard-modes }

action-code =
    .name = Code
    .description = Run source code and continue through any named branches it defines.

action-code-source =
    .name = Source
    .description = The source code to run.

action-code-branches =
    .name = Branches
    .description = The named branches that the source code can select.

action-open =
    .name = Open
    .description = Open a file, folder or URL and continue without waiting for the application to close.

action-open-path =
    .name = Path or URL
    .description = Choose a file or folder, or enter a URL such as https://example.com or mailto:hello@example.com.

action-open-with-app =
    .name = Open with
    .description = The program name or executable path. Leave blank to use the default application.
    .placeholder = Default application

action-test =
    .name = Test
    .description = Prototype action for testing editor behavior.

action-test-percent =
    .name = Percent
    .description = The percentage value used by the test action.

action-test-simulation = Simulation

action-test-duration =
    .name = Duration
    .description = The duration value used by the test action.

action-goto =
    .name = Go to label
    .description = Continue execution at a labeled action.

action-goto-target =
    .name = Target
    .description = The label to continue execution at.

action-stop =
    .name = Stop
    .description = Stop execution.

action-exit =
    .name = Exit
    .description = Stop execution and exit the application.

action-marker =
    .name = Marker
    .description = Mark a place in the action list that other flow actions can jump to.

action-wait =
    .name = Wait
    .description = Wait for a duration.

action-wait-duration =
    .name = Duration
    .description = The amount of time to wait.

action-wait-until =
    .name = Wait until
    .description = Wait until a condition becomes true.

action-wait-until-condition =
    .name = Condition
    .description = Enter a JavaScript or TypeScript expression that returns true or false. The wait ends when it returns true.

action-wait-until-poll-interval =
    .name = Poll interval
    .description = The delay between condition checks.

action-wait-while =
    .name = Wait while
    .description = Wait while a condition remains true.

action-wait-while-condition =
    .name = Condition
    .description = Enter a JavaScript or TypeScript expression that returns true or false. The wait ends when it returns false.

action-wait-while-poll-interval =
    .name = Poll interval
    .description = The delay between condition checks.

action-random-branch =
    .name = Random branch
    .description = Choose one branch at random.

action-random-branch-branches =
    .name = Branches
    .description = The branches from which to choose.

action-random-item =
    .name = Random item
    .description = Store one randomly selected item from an array.

action-random-item-array =
    .name = Array
    .description = The array from which to select an item.

action-random-item-result =
    .name = Result
    .description = The variable that receives the selected item.

action-random-integer =
    .name = Random integer
    .description = Store a random integer from an inclusive range.

action-random-integer-minimum =
    .name = Minimum
    .description = The inclusive lower bound.

action-random-integer-maximum =
    .name = Maximum
    .description = The inclusive upper bound.

action-random-integer-result =
    .name = Result
    .description = The variable that receives the random integer.

action-random-number =
    .name = Random number
    .description = Store a random number from a range.

action-random-number-minimum =
    .name = Minimum
    .description = The inclusive lower bound.

action-random-number-maximum =
    .name = Maximum
    .description = The exclusive upper bound.

action-random-number-result =
    .name = Result
    .description = The variable that receives the random number.

action-random-string =
    .name = Random string
    .description = Store a random string assembled from a character pool.

action-random-string-length =
    .name = Length
    .description = The number of characters in the result.

action-random-string-characters =
    .name = Characters
    .description = The characters from which to build the string.

action-random-string-result =
    .name = Result
    .description = The variable that receives the random string.

action-for =
    .name = For
    .description = Run its body once for every index below a count.

action-for-count =
    .name = Count
    .description = The number of times to run the body.

action-for-index-variable =
    .name = Index variable
    .description = The variable that receives the current zero-based index.

action-for-each =
    .name = For each
    .description = Run its body once for every item in an array.

action-for-each-array =
    .name = Array
    .description = The array whose items to iterate.

action-for-each-item-variable =
    .name = Item variable
    .description = The variable that receives the current array item.

action-loop =
    .name = Loop
    .description = Repeat the body until it is stopped, exited, or broken out of.

action-while =
    .name = While
    .description = Repeat the body while a condition is true.

action-while-condition =
    .name = Condition
    .description = A JavaScript or TypeScript expression that must return true or false on each iteration.

action-break =
    .name = Break
    .description = Leave the nearest enclosing loop.

action-continue =
    .name = Continue
    .description = Skip to the next iteration of the nearest enclosing loop.

action-and =
    .name = Wait for all
    .description = Start all inputs together and wait for every one to succeed.

action-and-inputs =
    .name = Inputs
    .description = The actions that must complete.

action-or =
    .name = Wait for any
    .description = Start all inputs together and run the branch of the first one to succeed.

action-or-inputs =
    .name = Inputs
    .description = The actions that can complete.

action-if =
    .name = If
    .description = Branch execution depending on whether a value is true.

action-if-value =
    .name = Value
    .description = The value to evaluate; execution continues through the true or false branch depending on whether it is truthy.

action-switch =
    .name = Switch
    .description = Branch execution depending on which case a value matches.

action-switch-value =
    .name = Value
    .description = The value to compare against each case; execution continues through the matching case branch, or the default branch if none match.

action-switch-cases =
    .name = Cases
    .description = Give each branch a name and a JS/TS expression. The first matching case runs.

parameter-section-advanced = Advanced
parameter-section-timing = Timing

action-group-timeout =
    .name = { action-timeout.name }
    .description = The maximum time for the whole group. Individual input deadlines can also trigger the Timeout branch even when this field is empty.
    .placeholder = No overall timeout

action-timeout =
    .input-description = How long this input can wait. If it expires, Wait for all times out immediately. Wait for any keeps waiting for the other inputs. If the whole group times out, the script follows its Timeout branch.
    .name = Timeout
    .description = The maximum time this action can run before continuing through the timeout branch.
    .placeholder = No timeout

summary-input-count = { $value ->
    [one] { $value } input
   *[other] { $value } inputs
}

summary-pair = { $first } · { $second }
summary-default = { $value } (default)
summary-expression = = { $value }
summary-quoted-text = “{ $value }”
summary-destination = → { $value }
summary-clipboard = Clipboard { $value }
summary-coordinates = ({ $x }, { $y })
summary-at = At { $value }
summary-offset = Offset { $value }
summary-position = Position { $value }
summary-position-with-mode = Position { $position } (relative { $mode })
summary-last-button = Last pressed button
summary-click-count = ×{ $value }
summary-true = True
summary-false = False
summary-repeat-count =
    { $value ->
        [one] { $value } time
       *[other] { $value } times
    }
summary-minimum = Min { $value }
summary-maximum = Max { $value }
summary-length = Length { $value }
summary-percent = { $value }%

action-pause-before =
    .name = Pause before
    .description = Wait this long before running the action.
    .placeholder = No pause

action-pause-after =
    .name = Pause after
    .description = Wait this long after running the action.
    .placeholder = { action-pause-before.placeholder }

summary-array-items = { $value ->
    [one] { $value } item
   *[other] { $value } items
    }

ai-any-connection = Any connection
ai-cloud-connection = Any cloud connection
ai-local-connection = Any local connection
ai-provider-connection = Any { $value } account

action-generate-text =
    .name = Generate text
    .description = Send a prompt to an AI provider and store the response. Requests may incur charges.

action-generate-number =
    .name = Generate number
    .description = Ask an AI provider for one number. The action fails if the answer includes units or other text. Requests may incur charges.

action-generate-json =
    .name = Generate JSON
    .description = Ask an AI provider for a single JSON value. Requests may incur charges.

action-generate-json-result =
    .name = Result
    .description = The variable that receives the parsed value, including objects, arrays, numbers, strings, booleans or null.

action-generate-json-schema =
    .name = JSON Schema
    .description = Optional self-contained Draft 2020-12 schema. Actiona sends it to the model and checks the result locally.
    .placeholder = Any JSON value

action-generate-json-native-schema =
    .name = Native structured output
    .description = Send an object schema through the provider’s structured output API. The request can fail if the model does not support it.

action-generate-image =
    .name = Generate image
    .description = Ask OpenAI, Gemini or xAI for one image. Requests may incur charges.

action-generate-image-result =
    .name = Result
    .description = The variable that receives the generated Image. You can save or edit it in a script.

action-generate-image-aspect-ratio =
    .name = Aspect ratio
    .description = The requested shape. The exact dimensions depend on the provider.

enum-image-aspect-ratio =
    .square = Square (1:1)
    .landscape = Landscape (3:2)
    .portrait = Portrait (2:3)
    .wide = Widescreen (16:9)
    .tall = Mobile (9:16)
    .classic = Classic (4:3)
    .vertical = Vertical (3:4)
    .ultrawide = Ultrawide (21:9)

action-generate-image-size =
    .name = Size
    .description = OpenAI accepts auto or pixel dimensions such as 1536x1024, which override the aspect ratio. Gemini accepts 512, 1K, 2K or 4K. xAI accepts 1K or 2K.
    .placeholder = Default

action-generate-image-quality =
    .name = Quality
    .description = OpenAI accepts auto, low, medium, high, xhigh or max depending on the model. Supported xAI models accept auto, low or medium. Leave blank for Gemini.
    .placeholder = Default

action-generate-connection =
    .name = Connection
    .description = Use a saved AI connection. Only the selection is stored in the script.

action-generate-model =
    .name = Model
    .description = Choose a model or enter its ID. Choosing a public catalogue model also selects its provider.
    .placeholder = Connection default

action-generate-prompt =
    .name = Prompt
    .description = The task and input to send to the provider. Do not include secrets.

action-generate-text-result =
    .name = Result
    .description = The variable that receives the generated text.

action-generate-number-result =
    .name = Result
    .description = The variable that receives the number. You can use it directly in calculations.

action-generate-system-instructions =
    .name = System instructions
    .description = Guidance on how to respond, such as a role, tone or output format.
    .placeholder = No additional instructions

action-generate-temperature =
    .name = Temperature
    .description = Lower values favor predictable wording. Some models do not support this setting.
    .placeholder = Provider default

action-generate-metadata =
    .name = Metadata
    .description = Optional variable for the provider, model, response ID, duration, token usage and estimated cost in USD when available.

action-generate-max-output-tokens =
    .name = Maximum output tokens
    .description = Limit the response length in tokens. Claude uses 4,096 when unset.
    .placeholder = Provider default

action-show =
    .name = Show
    .description = Display an image or text and wait for the window to close.

action-show-value =
    .name = Value
    .description = An expression evaluated once. Images open in a zoomable viewer and other values appear as selectable text.

action-show-title =
    .name = Title
    .description = Optional window title.
    .placeholder = Actiona

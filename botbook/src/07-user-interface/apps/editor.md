# Editor

The Editor workspace exposes file editing, search, formatting, and source-control status. When users select changed files quickly, the most recent changed-file selection owns the rendered Git diff while its request is pending; stale responses and errors are ignored.

## Local code editor

Editor and Vibe share the General Bots editor engine. It highlights code based on the file extension and uses an editable text area if the engine fails to load. Save with **Ctrl+S** or **Command+S**. In a project buffer, use **Alt+Down** and **Alt+Up** to move between changes and **Alt+Shift+C** to toggle comparison.

The engine ships under the repository’s MIT license. It uses five local JavaScript and CSS assets totaling 33,123 bytes. The previous Monaco bundle contained 225 files totaling 24,880,025 bytes. The new editor requires no Node.js runtime or network download. The [asset manifest](../../../../botui/ui/suite/editor/vendor/editor-assets.toml) records the source revision and SHA-256 digest of each file.

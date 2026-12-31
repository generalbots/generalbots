# Editor

The Editor workspace exposes file editing, search, formatting, and source-control status. When users select changed files quickly, the most recent changed-file selection owns the rendered Git diff while its request is pending; stale responses and errors are ignored.

The sample project is seeded only for the dedicated sample branch. For another signed-in branch, `POST /api/editor/workspace/init` initializes an empty workspace with starter files and a local Git repository without overwriting existing files; a non-empty workspace is returned unchanged.

## Local code editor

Editor and Vibe share the General Bots editor engine. It highlights code based on the file extension and uses an editable text area if the engine fails to load. Save with **Ctrl+S** or **Command+S**. In a project buffer, use **Alt+Down** and **Alt+Up** to move between changes and **Alt+Shift+C** to toggle comparison.

The engine ships under the repository’s MIT license. It uses five local JavaScript and CSS assets totaling 33,123 bytes. The previous Monaco bundle contained 225 files totaling 24,880,025 bytes. The new editor requires no Node.js runtime or network download. The [asset manifest](../../../../botui/ui/suite/editor/vendor/editor-assets.toml) records the source revision and SHA-256 digest of each file.

## Workspace files

Open a file, edit it, select **Format**, then **Save**. Search for a saved
value to find its file and line. Select a change under **Source Control**
to compare the working copy with Git. Enter a commit message and choose
**Commit** to record the change in the workspace repository.

Each branch has its own workspace. The file record stores a Drive mapping
under the branch bot's Drive prefix in the organization's bucket. The local
Git commit does not push to a remote repository.

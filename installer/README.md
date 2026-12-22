# Rust installer

Build a self-contained, offline Windows x64 setup executable for an application
that can run from a folder. The builder reads TOML. Double-clicking the output
opens a native setup window. Automation can use the same installation engine
through JSON commands. The installer has its own Cargo workspace and lockfile.

## NoteStackX example

From this folder on x64 Windows with Rust MSVC and the Windows SDK installed,
run the following in PowerShell 7. The first step builds the editor and its
publishable ZIP. The second embeds only the files listed in the
[example configuration](examples/notestackx/installer.toml) and tests setup in
a private registry hive. The editor executable supplies the release version.

```powershell
../scripts/package.ps1
./build-notestackx.ps1
./dist/NoteStackX-Setup.exe install --dry-run --json | Out-String
```

## Package another app

Run the builder from a fresh project folder or specify an absolute configuration
path. Paths in `payload.files` use forward slashes and are relative to the config
directory unless you pass `--source`. Supply a Windows x64 executable and its
redistributable dependencies, assets and license notices. Use a unique product
ID and keep it stable across updates. No installation scripts are executed.

```powershell
cargo build --release --workspace --locked
$builder = (Resolve-Path ./target/release/installer-builder.exe).Path
& $builder init --config ./installer.toml
# Edit installer.toml and put the files listed there in ./payload.
& $builder schema --json
& $builder validate --config ./installer.toml --source ./payload --json
& $builder plan --config ./installer.toml --source ./payload --json
& $builder build --config ./installer.toml --source ./payload --output ./MyApp-Setup.exe --json
```

`init` and `build` refuse to overwrite existing outputs. Keep the builder beside
its matching runtime or specify `--runtime`. To brand the runtime, set
`SETUP_ICON` to an absolute ICO file path and set `SETUP_PRODUCT` and
`SETUP_VERSION` before the Cargo build. The accent comes from the TOML file.
Use `argument_separator = true` only if the application supports `--` before a path.
With `schema_version = 2`, `associations.extensions` defines the primary group.
Use up to three optional `[[associations.groups]]` tables with a name and
extensions. Each group can have up to 20 entries, with 64 unique types overall.
Use `default_icon` and the `icons` map for positive icon resource IDs embedded
in the app executable. See the [example](examples/notestackx/installer.toml).
The builder also accepts version 1 configurations.
Only explicitly named regular files are supported, up to 4,096 files and 2 GiB
total. Setup rejects links, traversal, conflicting names and unknown options.

## Installation commands

Use `install`, `status`, `verify`, `repair`, `upgrade` or `uninstall`. No arguments
opens graphical setup. Specify an action for noninteractive use. Pipe JSON output
in PowerShell so that it waits for the Windows executable. Check `$LASTEXITCODE`.

```powershell
$setup = './dist/NoteStackX-Setup.exe'
& $setup install --desktop false --start-menu true --associations true --dry-run --json | ConvertFrom-Json
& $setup status --json | ConvertFrom-Json
```

* `--silent` suppresses normal output. `--json` emits one JSON result, including
  for silent requests. Exit codes are 0 for success, 1 for failure, 2 for invalid
  arguments and 3 for failed verification or a closed setup without completion.
* `--dir` selects an absolute, local install folder. Reuse the same location
  for subsequent versions. Defaults are per-user under Local AppData/Programs.
* `--sandbox` takes an existing absolute test folder. It redirects registry and
  shortcut writes there. Use a fresh disposable folder for each test. Sandbox
  setup disables launching the application and opening Default Apps.
* `--interactive` opens the wizard for install, upgrade, repair or uninstall.
  Reopening the same package offers repair. Newer versions offer upgrade.
  Close the target app first. Setup never terminates the editor.
* `--extensions txt,md,rs` selects exactly those declared types on a version 2
  package. Use `--associations false` to clear registration or
  `--associations true` to restore the primary group. Omit both options to
  retain supported selections on upgrades. Use `status --json` to inspect
  `registered_extensions`. Only the interactive wizard offers to open Windows
  Settings after successful setup.
* `verify` checks owned files and registration. Explicit repair replaces damaged
  managed files. Uninstall keeps unrelated files and modified payloads.
  File type registration leaves Windows default choices to the user.

## Recovery and limits

Setup stores its receipt and maintenance package in `.setup` beside the app.
Keep that folder intact. The per-user RustSetup folder holds an operation lock
and a pending journal during changes. Rerun the same setup after interruption
to retry recovery. If Windows locks the running maintenance image during
uninstall, setup moves it to a cache and checks its digest before cleanup on a
later operation. An image locked on another drive may require manual cleanup.

Current builds are unsigned. SHA-256 checks detect corruption but do not
authenticate the publisher. Use trusted setup packages and staging directories.
The package format expects its trailer at the end of the executable. Appending
a signature after packaging requires a future format change. System services,
drivers, machine-wide installs and external runtime provisioning are outside
this version's scope.

## Check the workspace

Run these commands from this folder.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

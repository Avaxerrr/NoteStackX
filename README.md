# NoteStackX

NoteStackX is a Windows desktop text editor built with Rust and Iced. It starts with a blank note or the tabs from your last session. The app uses a custom title bar, a native editing surface and an offline-first Markdown preview. Opening a note never requests remote pictures. A user can review and approve an individual HTTPS picture in Split or Reading Mode.

## Start here

[Download NoteStackX for Windows x64](https://github.com/Avaxerrr/NoteStackX/releases/latest)

For a per-user installation on Windows x64, run **NoteStackX-Setup.exe**. Choose your shortcuts and [file types for Explorer](docs/GUIDE.md#choose-file-types), then select **Install**. For a portable copy with the guides, extract **NoteStackX-Windows-x64.zip**. The GPU and Compact editions are experimental portable builds.

The v0.1.0 binaries are unsigned. Windows may display a publisher warning. The release includes **SHA256SUMS.txt** so you can check your download with `Get-FileHash` in PowerShell.

On Windows, launching NoteStackX again brings the existing window forward. Files open in that window as tabs. Reopening a file selects its tab and keeps unsaved edits. Use `--private` for a separate window without session recovery.

Launch **NoteStackX.exe**. In a source checkout the packaged executable is under `dist`. To open an existing file, use **Ctrl+O**, drop it onto the window, or pass its path as an argument. Try **Ctrl+Shift+N** for a Markdown tab and choose **Split** to see edits rendered beside the source.

Press **Ctrl+Shift+P** to search commands. Use **Ctrl+Shift+O** to jump to a heading or symbol. With two documents open, choose **View → Compare tabs** and switch sides with **F6**. **Ctrl+Shift+H** opens recent files and local version history.

Click the status bar language to highlight an unsaved note. Code gets line numbers and an active-line tint. Middle-click the editor to scroll, then press **Esc** to stop. On Windows, **Settings → Spelling → Check while typing** controls red spelling underlines in prose.

Open a Markdown file or press **Ctrl+Shift+N** to [edit formatted Markdown directly](docs/GUIDE.md#editing-formatted-markdown). Use **Source** to show or hide Markdown syntax and **Reading Mode** beside **Split** to read without editing. Try **File → New rich note** for styles, per-paragraph alignment and embedded pictures. Drop a picture onto either type of note or paste a copied bitmap. **Ctrl+P** opens [print preview](docs/PRINTING.md) with formatting for Markdown and rich notes. Settings includes system appearance, accent colors, a personal dictionary, optional Ctrl+Alt+N quick capture and Explorer registration.

Closing the window preserves drafts in a local session. **Ctrl+S** writes the actual file. Autosave to originals and Windows account protection for recovery are separate, optional settings. By default anyone with access to the recovery folder can read the drafts. Use `NoteStackX.exe --private` to skip session recovery.

## Updates

Open **View → About & updates** for the installed version, [what’s new](docs/WHATS-NEW.md) and [update options](docs/GUIDE.md#about-and-updates). Update checks use public GitHub releases and require no sign-in or extra software. Checking at startup is optional. The app asks before downloading and again before applying an update.

[GitHub releases](https://github.com/Avaxerrr/NoteStackX/releases) · [Report an issue](https://github.com/Avaxerrr/NoteStackX/issues) · [Avaxerrr](https://github.com/Avaxerrr)

## Documentation

- [User guide and shortcuts](docs/GUIDE.md)
- [Rich writing and embedded pictures](docs/RICH.md)
- [Markdown pictures, privacy and limits](docs/IMAGES.md)
- [Folding, multiple cursors and reading positions](docs/EDITOR-TOOLS.md)
- [Encoding, autosave and recovery protection](docs/FILE-OPTIONS.md)
- [Printing and print preview](docs/PRINTING.md)
- [NoteStackX file format (.nsx and legacy .nsxd)](docs/NSXD.md)

## Build

Install a current stable Rust toolchain. Windows MSVC builds also use the Visual C++ build tools and Windows SDK.

```powershell
cargo run --locked --release
```

Run `./scripts/package.ps1` in PowerShell to test the workspace and create a standalone Windows executable and a ZIP with the guides in `dist`. Add `-Gpu` or `-CompactGpu` to build one of the [experimental GPU variants](docs/GUIDE.md). The standard build uses software rendering.

To reproduce the v0.1.0 installer, copy the contents of the [pinned installer directory](https://github.com/Avaxerrr/NoteStackX/tree/3c885f4d771cf17445a71ea6eba3aac9aa3932c6/installer) into a folder named `SetupWeave` inside the editor checkout. After packaging the standard editor, run `./SetupWeave/build-notestackx.ps1`. The result is `SetupWeave/dist/NoteStackX-Setup.exe`. To package all editions with this snapshot, run `./scripts/release.ps1 -SetupWeaveRoot ./SetupWeave`.

For development with the standalone SetupWeave workspace, place it alongside the editor checkout and run `../SetupWeave/build-notestackx.ps1 -EditorRoot .` after packaging the standard editor.

NoteStackX runs without an installer or a cloud account. This is a development release. Keep independent backups of important files.

## License

NoteStackX is available under the [MIT License](LICENSE). Copyright (c) 2026 Avaxerrr.

Third-party components retain their own licenses. The Windows packages include notices for [Iced](docs/ICED-LICENSE.txt), [cosmic-text](docs/COSMIC-TEXT-LICENSE.txt), [Spellbook](docs/SPELLBOOK-LICENSE.txt) and the [English spelling dictionary](docs/SCOWL-LICENSE.txt).

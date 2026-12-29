<p align="center"><img src="assets/icon.png" width="88" alt="NoteStackX icon"></p>

<h1 align="center">NoteStackX</h1>

<p align="center">A lightweight Windows editor for quick notes, Markdown and code.<br>Built with Rust and Iced. · <a href="https://avaxerrr.github.io/NoteStackX/">Website</a></p>

<p align="center">
  <a href="https://github.com/Avaxerrr/NoteStackX/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/Avaxerrr/NoteStackX?color=7054df"></a>
  <a href="https://github.com/Avaxerrr/NoteStackX/actions/workflows/desktop.yml"><img alt="Windows desktop checks" src="https://github.com/Avaxerrr/NoteStackX/actions/workflows/desktop.yml/badge.svg?branch=main"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-188477"></a>
</p>

<p align="center">
  <a href="https://github.com/Avaxerrr/NoteStackX/releases/latest/download/NoteStackX-Installer.exe"><img alt="Download installer for Windows x64" src="https://img.shields.io/badge/Download_Installer-Windows_x64-6545d9?style=for-the-badge"></a>
  <a href="https://github.com/Avaxerrr/NoteStackX/releases/latest/download/NoteStackX-Portable.exe"><img alt="Download portable executable for Windows x64" src="https://img.shields.io/badge/Download_Portable-Windows_x64-087c70?style=for-the-badge"></a>
</p>

![NoteStackX in dark mode with Markdown source and a live preview of a weekend journal side by side](assets/markdown.png)

## Choose your download

| Windows x64 | Best for |
| --- | --- |
| [Installer](https://github.com/Avaxerrr/NoteStackX/releases/latest/download/NoteStackX-Installer.exe) | Everyday use on one PC. Choose shortcuts and [file types for Explorer](docs/GUIDE.md#choose-file-types). |
| [Portable EXE](https://github.com/Avaxerrr/NoteStackX/releases/latest/download/NoteStackX-Portable.exe) | A single executable for a writable folder or USB drive. |
| [Portable ZIP](https://github.com/Avaxerrr/NoteStackX/releases/latest/download/NoteStackX-Portable.zip) | The same portable executable with offline guides and license notices. Extract before launching. |

Portable keeps tabs, drafts, preferences, personal words and history in **NoteStackX-data** beside the app. Close the editor and take the whole folder with you. Saved documents stay in the locations you choose. [Moving profiles and upgrading from v0.1.0](docs/GUIDE.md#portable-edition)

Builds are unsigned, so Windows may show a publisher warning. Compare the output of PowerShell’s `Get-FileHash` with **SHA256SUMS.txt** on the [release page](https://github.com/Avaxerrr/NoteStackX/releases/latest).

## What you can do

Version 0.1.2 adds a choice of **Just me** or **All users** on a fresh Windows install. [See the format guide](docs/GUIDE.md#tables-office-files-and-pdf) for CSV and TSV tables, editable Office imports, Word export, offline HTML text preview and the Windows PDF reader.

- **Pick up where you left off.** Close the window with unfinished drafts and reopen your tabs later. Press **Ctrl+S** to write a file.
- **Write Markdown your way.** Press **Ctrl+Shift+N** for a Markdown tab. Edit formatted text directly, show the syntax, split the view or switch to Reading Mode.
- **Create rich notes.** Style paragraphs, embed pictures and preview printed pages with **Ctrl+P**.
- **Navigate large files.** Find commands with **Ctrl+Shift+P**, jump to a heading or symbol with **Ctrl+Shift+O**, or compare two tabs with **View → Compare tabs**.
- **Edit code.** Choose a language in the status bar for syntax highlighting, line numbers and code folding.

![NoteStackX in light mode showing Rust syntax highlighting and indentation guides](assets/code.png)

## Privacy and updates

NoteStackX works offline. Opening a note never downloads remote pictures. You can approve individual HTTPS images in Split or Reading Mode.

Recovery is unencrypted by default. Use **Settings → Saving** to enable Windows account protection. Protected drafts require the original Windows account and keys. Use `--private` to skip session recovery for a window.

**View → About & updates** checks GitHub for stable releases. Startup checks are off by default. You choose when to download and apply an update.

## Guides

[User guide and shortcuts](docs/GUIDE.md) · [Saving and recovery](docs/FILE-OPTIONS.md) · [Editor tools](docs/EDITOR-TOOLS.md) · [Markdown images](docs/IMAGES.md) · [Rich notes](docs/RICH.md) · [Printing](docs/PRINTING.md) · [File format](docs/NSXD.md)

[What’s new](docs/WHATS-NEW.md) · [Report an issue](https://github.com/Avaxerrr/NoteStackX/issues) · [Developer](https://github.com/Avaxerrr)

## Build from source

Use stable Rust with the MSVC toolchain, Visual C++ build tools, the Windows SDK and PowerShell 7.

```powershell
cargo run --release --locked
./scripts/package.ps1 -Portable
```

The portable files appear in `dist`. Run `./scripts/package.ps1` without flags to build the standard payload for the installer. The optional `-Gpu` and `-CompactGpu` flags are for local renderer experiments.

To reproduce the Windows installer from a full Git clone, run these commands at the root of a clean checkout. They apply the installer changes for this release to the pinned source snapshot used by GitHub Actions.

```powershell
git archive --format=zip -o setupweave-base.zip 3c885f4d771cf17445a71ea6eba3aac9aa3932c6:installer
Expand-Archive -LiteralPath setupweave-base.zip -DestinationPath SetupWeave
git apply --directory=SetupWeave scripts/setupweave.patch
./scripts/release.ps1 -SetupWeaveRoot ./SetupWeave
```

The release files go to `target/release-assets`. The script also supports a compatible standalone SetupWeave workspace beside the editor checkout.

## License and acknowledgments

[MIT License](LICENSE) · Copyright (c) 2026 Avaxerrr

Third-party components retain their own licenses. See the notices for [Iced](docs/ICED-LICENSE.txt), [cosmic-text](docs/COSMIC-TEXT-LICENSE.txt), [Spellbook](docs/SPELLBOOK-LICENSE.txt) and the [English spelling dictionary](docs/SCOWL-LICENSE.txt).

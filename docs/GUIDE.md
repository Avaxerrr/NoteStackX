# Using NoteStackX

## Install on Windows

Run **NoteStackX-Installer.exe** for the Windows x64 edition. On a fresh install, choose **Just me** (the default) for your account or **All users** to share the program on this PC. Just me uses your Local AppData Programs folder and allows a custom destination. All users uses Program Files, creates shared shortcuts if selected and requests administrator approval when needed.

Each Windows account keeps its own drafts, preferences, history and default apps. Reopening setup maintains the existing installation. To switch scope, save your work, close the app, uninstall the old copy and run setup again. If a portable copy already owns the Open with entry, remove the registration in that copy first or turn off registration during setup.

### Choose file types

1. Leave **Add NoteStackX to “Open with”** checked to register the editor for `.txt`, `.md`, `.nsx` and `.nsxd`. Clear it to skip registration.
2. Select **File types** to customize the list. Check a group to select all its extensions or click the group name to expand it and choose individual types. A dash means some types are selected. Choose **Apply** to return to setup.
3. **Office imports and PDF reader** is optional. Select only the types you want to open in NoteStackX. Choose your defaults separately under **Windows Settings → Apps → Default apps** for each account. Personal setup can open Settings for you.

When NoteStackX is your default, Explorer's **Type** column can show **Text Document** for `.txt`, **Markdown Document** for `.md` and `.markdown`, **CSV File** for `.csv`, **Python Script** for `.py`, and **NoteStackX Document** for `.nsx` and `.nsxd`. The installer supplies distinct icons for PDF, DOCX, XLSX, CSV, TSV, RTF and ODT. HTML and HTM share a globe. The portable registration covers TXT, MD, NSX and NSXD. The app shown under **Opens with** remains NoteStackX.

Run **Upgrade** to update an installed copy, or register the updated portable copy again under **Explorer · Open with**. Windows keeps your default app choices. If an older association still shows a shared label or icon, reselect NoteStackX for that extension in **Settings → Apps → Default apps**.

### Repair or remove

Close the installed editor before upgrading, repairing or uninstalling. Reopen the same setup package to repair managed files or change shortcuts and registered file types. Upgrades retain your selections for supported extensions. Repair replaces modified application files. Keep your own notes outside the program folder. To remove NoteStackX, use **Windows Settings → Apps → Installed apps → NoteStackX → Uninstall**. Setup leaves your notes, recovery profile and preferences in place. A Windows-locked maintenance copy may remain in the per-user setup cache until the next setup run.

## Portable edition

Run **NoteStackX-Portable.exe** in a dedicated writable folder, or extract **NoteStackX-Portable.zip** for offline guides. Both contain the same editor. **NoteStackX-data** beside the executable holds your drafts, settings, personal words and local history. Anyone who can read the folder can read unencrypted drafts.

Close NoteStackX before disconnecting a drive. If recovery fails, save your work separately before closing. If the folder cannot be opened at startup, you can choose a private window without recovery. The app never silently redirects portable recovery into your Windows profile.

Move the entire folder. Original documents and linked pictures stay at their saved paths. Check the paths on another PC before saving, or use **Save As**. Leave **Encrypt recovery** off to move between Windows accounts. If already enabled, turn it off on the original PC and let both checkpoints finish updating before moving the folder.

### Upgrading from v0.1.0

The v0.1.0 updater can show the new version but only recognizes the old download names. Use **Release history** for this upgrade. Installed users should close the editor and run **NoteStackX-Installer.exe**. Choose **Upgrade** to retain the installed profile.

For a standalone copy, save important drafts separately, close all editor windows and keep your previous copy until you verify the new one.

- If you used the `notestackx.portable` marker, place **NoteStackX-Portable.exe** alongside the existing **NoteStackX-data**. The portable build needs no marker.
- If your old copy used the default Windows profile, the new portable edition starts separately. To bring settings and drafts with you, copy the closed profile folder `%LOCALAPPDATA%\NoteStackX` beside the executable as **NoteStackX-data** before first launch. Keep the original. Never merge or overwrite two profiles. Only copy personal data to a location you trust.

## About and updates

Open **View → About & updates** or choose **About & updates** at the bottom of Settings. Check the installed version and build, read [what’s new](WHATS-NEW.md), or open the GitHub repository, release history, developer profile or issue tracker in your browser.

**What’s new** shows highlights for your installed version, even offline. **Updates** shows highlights for a newer stable release when one is available. Choose **Show more** for additional highlights or **Full release notes** to open that version on GitHub. Check for any **Before updating** instructions before downloading.

**Installed edition.** Check for updates and download the matching setup package. Choose **Open setup**, close the editor normally to finish saving drafts, then choose **Upgrade** in the setup window. If the setup download is missing, use Release history. Avoid copying a portable executable over an installation.

**Portable edition**

1. Choose **Check for updates** to look for a newer stable release on GitHub. The app checks public releases without signing in. If the repository is private or unavailable, open **Release history** in your browser.
2. Review the release notes and choose **Download**. The Windows x64 updater selects NoteStackX-Portable.exe. Keep the packaged executable’s original name in a writable local folder. If the right download or its SHA-256 digest is missing, use **Release history** instead.
3. Choose **Apply update** or **Discard**. The app checks the file against GitHub’s SHA-256 digest before applying it. This checks the download against the published file. Builds are currently unsigned.
4. Close NoteStackX normally and reopen it from the same location. The previous executable stays in a folder beginning with `NoteStackX-backup-` beside the app. Keep it until the new version works. For a manual rollback, close the app and restore that executable. Export important drafts before downgrading because older versions may not read newer sessions.

**Check at startup** is off by default. Checks contact GitHub without sending notes, filenames, account credentials or recovery data. GitHub receives your network address. Private windows allow manual checks only. You can also download a ZIP from **Release history** to refresh the offline guides.

Select **MIT License** at the bottom of **About & updates** to read the [project license](../LICENSE) offline.

## Tables, Office files and PDF

Use **File → Open** or drop a file into the editor. Editable files open in the editor. Each PDF opens in a separate reader window on Windows.

| File | How to use it |
| --- | --- |
| CSV and TSV | Switch between **Source** and **Table**. Use the arrows beside the row and column counts to move through groups of 20 rows and up to 8 columns. Edit a cell directly. Select a column heading to resize or sort it. Sorting is alphabetical, keeps the first row fixed and includes filtered rows. Filter searches text and keeps the first row visible. Change the filter to refresh matches after editing a cell. Add rows or columns at the end. Use Source for multiline fields, very long cells and bulk paste. |
| DOCX | Import an editable copy with text, basic direct styles, paragraph alignment and supported PNG/JPEG pictures. Table cells become tab-separated text. Use **File → Export Word copy** to create a **new** .docx file. Export never replaces an existing file or changes the tab's save destination. |
| RTF and ODT | Import an editable copy. RTF understands Unicode and Windows-1252 with basic emphasis and alignment. ODT imports paragraph text, headings, spaces, line breaks and tabs. |
| XLSX | Open the first visible worksheet as a TSV draft. Values use their stored representation. Dates may appear as numbers. Formulas are never run and cells without a cached result show [uncalculated]. Save the copy as TSV. |
| HTML and HTM | Choose **Text preview** to read the page offline without running scripts or fetching resources. Return to **Source** to edit. |
| PDF | Scroll through pages with the wheel, touchpad or scroll bar. Enter a page number and press Enter to jump. Use **Fit width**, **Fit page**, **−**, **+** or Ctrl+wheel to zoom. Choose **Print** or Ctrl+P for the Windows print dialog. |

**Reading PDFs on Windows**

Opening a PDF by itself leaves editor drafts and recovery untouched. If the editor is already open, you can continue editing alongside the reader. **Close**, Esc and Ctrl+W close only that reader. Use Page Up and Page Down to navigate, Home and End to reach the beginning and end, and Ctrl+0 to fit the width.

The reader uses a read-only snapshot. Reopen the PDF to see external changes. The reader prints rendered page images. To create a PDF from an editable note, use **Print preview → Print → Microsoft Print to PDF**.

**Keep the original Office file.** Save a converted rich copy as .nsx. Conversion can omit styles, links, comments, revision history, pictures, other sheets and page layout. Word export uses the current text and supported rich styles. Review the result before sharing. Legacy .doc and .xls files and encrypted Office files are unsupported.

Office and PDF inputs are limited to 32 MiB. RTF, individual XML parts and converted text have a 16 MiB limit. Rich notes allow eight PNG/JPEG pictures totaling up to 4 MiB. Thumbnails load as you approach them. Open the picture gallery to see them all. Table view accepts up to 2 MB, 100,000 cells and 128 columns. CSV detects a comma, semicolon or tab from the first record. HTML preview accepts up to 2 MB.

## Tabs and the custom title bar

Use the plus button to make a note. Drag a tab label across the strip to reorder it. The colored label follows the pointer, the outline marks its new slot and the counter shows its position among all tabs. The arrow beside the plus button opens all tabs and offers pin, duplicate and move actions. Pinned tabs stay in their own group. A colored dot marks unsaved changes. Click the small × on a tab or middle-click the tab to close it.

Drag the NoteStackX logo or empty title-bar space to move the window. Double-click there to toggle maximization. The right side has custom minimize, maximize and close controls. Use an edge or corner to resize. **F11** hides the menus and status bar for writing. Use it again to return.

In Settings, Spelling and Files and history, drag the scrollbar just inside the right edge. The slim Settings handle also responds along both sides of the visible bar. The narrow strip at the very edge still resizes the window.

Pause over **File**, **Edit**, **Format**, **View** or **Tools** to open that menu. Move across the headings to switch immediately. Move away to dismiss a hover menu, or click a heading to keep the menu open until you choose an action, click outside or press **Esc**.

Click **Settings** or **Spelling** on the toolbar to show the right panel. Click the same button again to hide it, or the other button to change panels. The spelling count in the status bar also toggles the spelling panel. **F7** and **Check again** still run a spelling check.

## Commands and two documents

**Ctrl+Shift+P** searches commands by action or shortcut. Use the arrow keys and Enter, or click a result. **Esc** closes the list. **Tools → Keyboard shortcuts** lets you select an action and press a new key combination. Use Ctrl with a letter or number, or F1 through F12. Shift is optional. Conflicting assignments and common clipboard shortcuts are protected. Press Esc to cancel capture or choose Reset all to restore defaults. Override settings are local to the regular profile.

**Ctrl+Shift+O** opens the outline. It recognizes Markdown headings outside fenced code, INI and TOML sections, and common code declarations. It uses text patterns, so some language constructs can be missing or appear as false matches. Search the list and select a result to move the caret to that source line.

With two tabs open, **View → Compare tabs** places the active tab beside its previous neighbor, or the next one for the first tab. Click a pane or press **F6** to edit on that side. Both panes have independent selection, undo and scrolling. Choosing another tab replaces the active side. The × in a pane header ends comparison and leaves both tabs open. The × on a title-bar tab closes that tab. Comparison is temporary and shows source on both sides. Markdown preview modes exit comparison.

Click the encoding and line endings beside the language in the bottom bar, such as **UTF-8 · CRLF**. Select both options and click **Save as…** to [convert a text file](FILE-OPTIONS.md). Press Esc to cancel. Ctrl+S keeps the current format.

## Appearance and Windows integration

Open **Settings** with Ctrl+, and click a section heading to collapse or expand it. In **Appearance**, choose **System** to follow the OS, or select **Light** or **Dark**. The square **App** swatches set the window and editor colors. The round **Accent** swatches set highlights, switches and buttons. A checkmark shows each choice. Neither setting changes saved text.

- **Quick note** reserves **Ctrl+Alt+N** while this app is running. It brings the window forward and creates a plain note. If a prompt or print preview is open, finish it first. Another application using the shortcut can prevent activation. Turn off Quick note to release it.
- **Explorer · Open with** registers a portable copy for `.txt`, `.md`, `.nsx` and `.nsxd` in your Windows account. Choose the default app yourself through Windows. Use **Remove** before moving the executable or switching to a different registered build. Installed copies manage registration through Setup.

## Printing

Use **File → Print preview** or **Ctrl+P** for the current tab, including unsaved changes. Rich notes and Markdown use [formatted pages](PRINTING.md). Load any Markdown pictures you need in Split or Reading Mode first. Left and right arrows or Page Up and Page Down change pages. Choose **Print…** to open the Windows print dialog. Press Esc to exit preview. To print the original Markdown or just the words in a rich note, run **Print as plain text or Markdown source** from Ctrl+Shift+P.

## Drafts, files and recovery

Close the **window** to resume its tabs on your next launch. Close an **individual tab** to remove it from the session. For an unsaved tab choose Save, Discard or Cancel. Reopen Closed Tab works on recent clean tabs in the current regular process. Discarded edits cannot be recovered with this command.

While the app is active it periodically checkpoints pending changes, usually about once per second. If only the scroll position changes, the app waits for a pause of about one second or checkpoints roughly every ten seconds during continuous scrolling. A normal close waits for the final checkpoint. A crash can lose edits since the last successful checkpoint. Undo history lasts for the current open tab. Adjacent typing usually undoes as a group. Each tab keeps up to 150 undo steps and 150 redo steps. Large edits can reduce that number. Cursor and selection are stored with the draft. The last rendered line and wrapped offset, horizontal scrolling and Markdown reading position can be restored. A change in window width, wrapping or font can move the text. See [reading positions](EDITOR-TOOLS.md#restoring-the-view).

**Draft saved** means a recovery copy exists. Use **Save** to write a document you can open outside this app. If the original changes elsewhere, saving is blocked. Use Save As to preserve your edits in a different file before reloading the original. Reload asks for confirmation and discards local edits. Clean tabs reopen from disk. If a file is missing, the app keeps the recovered text for saving elsewhere.

The normal Windows folder is `%LOCALAPPDATA%\NoteStackX`. It contains `session.sqlite3`, `session-backup.sqlite3` and a lock file. Checkpoints include notes, file paths, preferences and personal words. They are unencrypted by default. **Settings → Saving** offers [Windows account protection and opt-in autosave](FILE-OPTIONS.md). Recovery protection does not encrypt saved documents. The previous checkpoint may still contain a closed note. **Settings → Clear recovery and go private** removes both checkpoints and disables recovery for this launch. It also removes preferences stored in those checkpoints. Save anything you want to keep first. Clearing recovery is not secure erasure.

### Recent files, versions and disk changes

**Ctrl+Shift+H** shows or hides Files and history. When you enter from Settings, use the back arrow or Esc to return to the previous scroll position. The × closes the sidebar. When opened directly from the editor, Esc closes it too. It lists up to 12 recently opened or saved paths and up to eight clean tabs closed during this run. Reopening a named tab reads the current file. Clearing the recent list also clears the recently closed list.

Choose **Save checkpoint** to keep the current text, including an untitled draft. **Keep file versions** is off by default. Enabling it also captures the active clean file and records eligible versions when opening and successfully saving files. Choosing a version opens a new unsaved draft. The original stays untouched. Identical consecutive versions of a document are skipped.

The archive keeps up to eight versions per document and 24 overall, with 256 KiB of UTF-8 text per version and 2 MiB combined. Larger versions are skipped in full. Use Save As for larger copies. Version limits do not reduce the text in regular recovery. Turning off automatic capture leaves existing versions in place. **Clear history** removes the archived copies after confirmation. Recent paths and versions use the same protection as the rest of the session. The previous recovery slot can still contain older entries. Private windows skip these lists.

The active file is checked in the background about every three seconds. For files over 64 KiB with unchanged timestamps and sizes, verification can take about 30 seconds. Explicit Windows UNC paths are skipped. Offline placeholders may show as unavailable. Click **Changed on disk** or **File unavailable** for options. **Compare disk copy** puts a detached draft on the left and keeps your edits on the right. Review changes and use Save As or Reload as appropriate. Saving still checks the original separately.

### Launch options

- On Windows, launching again restores the existing window for that profile, including when minimized. Opening a file from Explorer adds a tab or selects the existing tab without reloading your draft. If a prompt or print preview is open, finish it first. Installed and portable profiles open independently.
- `NoteStackX.exe "C:\Notes\Plan.md" "C:\Notes\Tasks.txt"` opens files in tabs.
- `NoteStackX.exe --private` opens a separate window that skips session reads and writes. Explicit file saves still work. Private windows never receive launches from Explorer.
- If the regular window cannot accept a launch, Windows builds offer to open a private window. Choose **No** to cancel and try again. Older builds need a restart to enable this feature. The temporary `window-v1.bin` file in the profile identifies the running window and contains no document paths or text.
- A process-level `NSX_DATA_DIR` overrides these default locations. Use this for isolated testing.

## Writing and formatting

Choose **File → New rich note** for direct editing with styles, colors, fonts and alignment. **Format → Edit rich text copy** converts a copy and keeps the original open. See [rich text and pictures](RICH.md) for embedded pictures, displaying local Markdown images and the differences between .nsx versions. Save important rich documents before switching app versions. Older builds cannot read sessions containing rich documents or rich versions in history.

New notes are plain text. **Format** offers Markdown emphasis, headings, lists, tasks, links, quotes, code, a table template and a horizontal rule. Applying markup to an existing plain text or source file offers a new Markdown copy. Formatting a fresh untitled tab switches it to Markdown. Font, theme, zoom and wrapping are display preferences.

### Editing formatted Markdown

Open a Markdown file or press **Ctrl+Shift+N** for a new Markdown note. Click anywhere in the formatted text and type. For example, type `# Hello` at the beginning of a line to create a heading, or `**Hello**` to make a word bold. The markers disappear as Markdown recognizes the formatting. Saving, undo and recovery use the original Markdown. The status bar counts visible text while editing the formatted note.

**Source** shows the literal syntax. **Split** places a live preview beside the source. Click the highlighted button again or press **Ctrl+Alt+M** to return to formatted editing.

Click **Reading Mode** beside **Split** on the Markdown toolbar or choose **View → Reading Mode** to read without editing. Click **Reading Mode** again or press **Esc** to return to the editor. Formatted editing, Reading Mode and the reading pane in Split share heading sizes, fonts, link colors and inline code styling. Changing the accent color affects controls and selections. While editing, spelling marks appear and each source line stays editable. Reading Mode and Split can reflow paragraphs and scroll wide tables horizontally. Links in these reading panes copy their destinations. The Reading Mode status bar counts the Markdown source, including its syntax.

Each tab remembers its view when you switch tabs. After a restart, Split and Reading Mode reopen as saved. Other Markdown tabs reopen formatted. Notes larger than 256 KiB use the source editor, with Split and Reading Mode available.

Export HTML makes an offline reading copy, omits link and image destinations and treats embedded HTML as text.

- Select text and use the toolbar or **Format** menu. With no selection, click **Bold**, **Italic**, **Strikethrough** or **Inline code** and start typing. No placeholder is saved. Press the same button at the end of a formatted span to leave it.
- Press **Ctrl+K** on selected text or inside an inline link. Edit the label and destination, remove the link while keeping its label, or cancel with Esc. Use Source to edit shared reference definitions.
- Click a checkbox or press **Ctrl+Enter** to toggle a task. Enter continues a list or quote and resets new tasks to unchecked. Press Enter again on an empty item to finish. Backspace at the beginning of an item or heading removes its prefix.
- Choose **Format → Insert table**. Tab and Shift+Tab navigate cells. Press Enter in a cell to add a row. Simple rows align automatically. Long, wrapped or right-to-left rows can use natural text spacing. Use Source for column alignment and complex structures.
- Choose **Format → Code block**. The shaded block keeps its original language and delimiters while you edit the code. **Ctrl+Enter** moves to the following line, creating it if necessary. Choose Code block again inside a fenced block to unwrap it.
- Click a displayed picture and choose **Remove reference**, or press Delete or Backspace. Undo with **Ctrl+Z**. The image file stays on disk.

Some advanced syntax, raw HTML, incomplete delimiters and reference definitions remain visible. Use Source to control exact punctuation or to work with unsupported extensions.

To insert a picture, drop it onto the active Markdown or rich note at the current caret, or paste a copied bitmap with Ctrl+V. Use **Edit → Paste picture** when the clipboard also contains text. Markdown offers **Format → Insert picture…** and stores a relative link. If the note has no filename, choose where to save it first. A new link is an edit, so save the note again to keep it on disk. Pictures outside the note folder and pasted bitmaps get a separate file alongside the note. Removing the link leaves that file in place. Rich notes embed the picture after the current paragraph. Click a picture and press Delete or Backspace to remove it. You can also right-click it and choose **Remove picture**. Ctrl+Z restores it. WebP, GIF and SVG imports into rich notes use a static PNG thumbnail.

**Split** and **Reading Mode** automatically load nearby local images, including images in subfolders. Review references outside the note folder and HTTPS pictures individually before clicking **Load once**. The site receives the request URL and your network address. See [picture loading and privacy](IMAGES.md) for supported formats and limits.

For ordinary notes, use **File → Save as NoteStackX (.nsx)** for a UTF-8 JSON document containing Markdown source. Existing `.nsxd` files open and save in place. To keep a separate `.nsx` copy, choose Save As and accept the suggested new extension. Use **Save As** with a `.md` extension to share editable Markdown. Saving source as `.txt` keeps literal Markdown punctuation. NSXD v1 does not store per-word colors, font families or attachments. See the [format](NSXD.md).

## Scrolling and zoom

Hold **Ctrl** over the document and scroll the wheel up to enlarge the text or down to shrink it. **Ctrl+middle-click** resets it to 16 px (100%). Zoom applies to all tabs, both comparison panes and Markdown preview. The text size ranges from 10 to 40 px. Zoom leaves file contents unchanged.

In Markdown Split, large notes refresh their formatted preview in the background as you edit. The previous preview stays visible until the new one is ready. The link button synchronizes the approximate position in both directions. Headings, lists, wrapping and different font sizes can shift the text at a given percentage. Toggle the link button or **Settings → Sync Markdown scrolling** to scroll the panes independently.

Drag the vertical thumb or click the track to jump through a long note. Turn off word wrap to pan horizontally when a long line comes into view. The thumb size adjusts as wrapped lines are measured.

Middle-click in the source or preview pane and move away from the marker. Move farther for faster scrolling. Click again or press **Esc** to stop. In the source pane you can also hold the middle button, move and release to stop. Scrolling leaves the caret in place. Middle-clicking a tab still closes that tab.

## Editing and spelling

Click the language label at the bottom to select a language before saving. **Auto detect** uses the file extension for named documents. In an untitled plain note it recognizes strong patterns such as a Rust main function, a Python function definition or a complete small JSON object. Choose **Plain text** to turn colors off. Manual choices survive Save As and session recovery. When reopening a file outside that session, its extension determines the language again.

**Ctrl+[** folds a code block and **Ctrl+]** expands all. **Alt+click** toggles a cursor. **Ctrl+Shift+K** and **Ctrl+Shift+J** add cursors above and below. See [folding and multiple cursors](EDITOR-TOOLS.md) for supported operations and limits.

Code tabs show line numbers and highlight the current line. JSX uses the TSX grammar. PowerShell recognizes multiline block comments and here-strings. Highlighting pauses above 1,500,000 characters and skips individual source lines over 64 KiB.

Code tabs carry indentation onto a new line and add an indent after common opening delimiters. **Settings** controls line numbers, indent guides, automatic bracket and quote pairs and visible whitespace. In code, type an opening delimiter to insert a pair or wrap a selection. Type the automatically inserted closer to step past it. Choose one to eight spaces per indent or literal tabs. The renderer displays literal tabs at eight-column stops. Tab and Shift+Tab also indent and outdent blocks. Tools can format JSON, sort lines, remove duplicates, trim trailing whitespace, change case and toggle `//` comments. Review syntax before applying the comment tool. Use Undo to reverse a transformation.

Select a complete word to highlight matching occurrences. Opening Find gives search highlights priority. For documents above 300,000 UTF-8 bytes or 60,000 lines, decorations are limited to visible literal matches within the rendering budget. Regular expression navigation continues to search the source.

Find supports case, whole words, regular expressions and **All tabs**. Use `$1` for a capture in a regex replacement. Replace operates on a selected match. **Replace all in tab** always affects only the active document, even when searching all tabs.

Right-click in the editor for Undo, Redo, Cut, Copy, Paste, Select all and Check spelling. Right-click inside a selection to keep it selected. In split view, use the source pane.

Right-click a misspelled word to see up to three suggestions and **Ignore**. Pick a suggestion to replace the word. **Ctrl+Z** undoes the correction. Right-clicking can request a local spelling check even with live checking off in plain text and Markdown under 300,000 characters. Suggestions may take a moment to appear.

Open **Settings → Spelling → Personal dictionary** to find, add or remove words. Click the back arrow in the fixed header or press Esc to return to your previous position in Settings. The × closes the sidebar. **Ignore** also adds a word here. Case variants match across all tabs. Private windows keep these additions only until close.

Press **F7** or click the spelling indicator in the status bar to see the full spelling panel. Click a flagged word to select it, a suggestion to replace it, or Ignore to remember that spelling. In Settings choose an installed language tag such as `en-US`. **Check while typing** starts enabled for new Windows profiles. Existing profiles keep their preference. After a pause, red waves mark spelling errors in plain text and Markdown source under 300,000 characters. Finish the current word or move the caret to see its underline. Links, email addresses and inline or fenced code are skipped. When the Windows US English provider is unavailable, the app uses a built-in US English dictionary for en-US or en. Other languages require an installed provider. No online spelling service is required.

## Keyboard guide

| Shortcut | Action |
| --- | --- |
| Ctrl+N or Ctrl+T | New plain text tab |
| Ctrl+Shift+N | New Markdown tab |
| Ctrl+O | Open one or more files |
| Ctrl+S / Ctrl+Shift+S | Save / Save As |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Ctrl+1 through Ctrl+8 / Ctrl+9 | Select a tab by position / select the last tab. Custom assignments take priority. |
| Ctrl+W / Ctrl+Shift+T | Close / reopen a clean tab |
| Ctrl+Q | Close window |
| Ctrl+P | Print preview |
| Ctrl+Alt+N | Quick note from any app when enabled |
| Ctrl+[ / Ctrl+] | Toggle a code fold / expand all |
| Ctrl+Shift+K / Ctrl+Shift+J | Add an insertion point above / below |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+D | Duplicate selection or current line |
| Ctrl+F or Ctrl+H | Find and replace |
| F3 / Shift+F3 | Next / previous match |
| Ctrl+G | Go to line |
| Ctrl+B / Ctrl+I / Ctrl+K | Bold / italic / link |
| Ctrl+Enter | Toggle task |
| Ctrl+Shift+P | Search commands |
| Ctrl+Shift+M | Markdown split view, previously Ctrl+Shift+P |
| Ctrl+Shift+O | Document outline |
| Ctrl+Shift+H | Recent files and history |
| Ctrl+\ | Toggle side by side |
| F6 | Switch editing panes or focus the editor |
| Ctrl++ / Ctrl+− / Ctrl+0 | Zoom in / out / reset |
| Ctrl+wheel / Ctrl+middle-click | Adjust text size / reset to 100% |
| Ctrl+, | Show or hide Settings |
| F7 / F11 | Spellcheck / focus mode |
| Esc | Dismiss a menu, prompt or panel, or leave focus mode |

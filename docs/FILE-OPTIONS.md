# Saving and protecting notes

Use the status bar for the active document’s format. Open **Settings → Saving** for autosave and recovery protection.

## Choose how to save text

1. With a text, Markdown or code tab active, click the current encoding and line endings beside the language in the bottom bar, for example **UTF-8 · CRLF**. You can also run **Encoding and line endings** from the command palette (Ctrl+Shift+P).
2. Select UTF-8, UTF-8 BOM, UTF-16 LE, UTF-16 BE or Windows-1252. Choose Windows CRLF or Unix LF endings.
3. Click **Save as…** and choose the destination. To replace the original, choose its existing name and confirm replacement.

Press Esc or click outside the menu to discard your choices. The status bar continues to show the current format until the new file is saved. Ctrl+S and autosave keep the current file format. Cancel leaves the original file unchanged. After a successful conversion the tab uses the destination and remembers its format for future saves. Mixed line endings are normalized on save. UTF-16 includes a byte order mark. An ASCII-only Windows-1252 file may reopen as UTF-8 because its bytes match exactly. If the text cannot round-trip through Windows-1252, use UTF-8. For text starting with a literal U+FEFF character, choose UTF-8 BOM to preserve that first character.

The conversion controls are for text. Native NoteStackX containers use UTF-8 JSON.

## Autosave original files

**Autosave original files** starts off. Turn it on to write subsequent edits to existing files after roughly two seconds without editing that tab. A tab remains eligible when you switch to a different one. Opening the app or enabling the setting alone does not write old drafts back to their original files.

Saving checks the original fingerprint. If a file has changed on disk or cannot be written, the draft stays open. Review the disk version and save a separate copy before reloading. A later edit can schedule another attempt. Turning autosave off cancels waiting writes. An already running save may finish.

Use Ctrl+S before closing the window if you need the original file updated immediately. Normal close still flushes recovery even when the delay has not elapsed. Untitled notes stay in recovery until you assign a filename. Private windows have no autosave or shared recovery.

## Encrypt recovery on Windows

**Encrypt recovery** starts off. When enabled, Windows protects the two local recovery payloads, including draft contents, paths, history and preferences, under your Windows account. Wait for the protection change to finish before closing or copying the profile. The app rewrites both slots. A failed or interrupted change can leave an older copy in its previous state. If a warning appears, save important notes separately and check recovery before relying on protection.

Recovery needs the original Windows user profile and keys. For a move to another computer, first save your documents separately or turn protection off under the original account and let both copies finish updating. This also applies to a portable profile. If Windows cannot unlock the latest valid recovery payload, the app preserves the files and opens a private window. NoteStackX has no recovery password or independent key backup.

Ordinary saved documents and exported files remain readable. Other software running under your Windows account can access recovered data. Encryption cannot erase past disk copies or backups. The names and approximate sizes of recovery files remain visible. Turning the switch off rewrites both current recovery slots as readable JSON.

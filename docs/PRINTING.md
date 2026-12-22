# Print preview

Open **File → Print preview** or press **Ctrl+P**. The preview captures the active tab, including unsaved changes. If the tab or revision changes while pages are being prepared, the result is discarded. Opening preview does not save the document.

Use the left and right arrows or Page Up and Page Down to change pages. Choose **Print…** to open the Windows print dialog. Pick your printer or Microsoft Print to PDF and optionally select a page range. Use **Esc** to return to the editor after completing or cancelling the dialog.

## Formatted documents

- **Rich notes** keep their type styles, colors and paragraph alignment on white paper. Positioned pictures print after the associated paragraph. Older gallery attachments appear at the end of the document.
- **Markdown** prints formatted headings, emphasis, strikethrough, lists, tasks, quotes and code. Tables use text separators. Links print as text. Raw HTML prints literally. A picture gets its own line. Only already loaded pictures can appear in a preview. For missing pictures, close Print preview, load them in Markdown Split or Reading Mode, then open Print preview again. Printing never requests files or remote images.
- **Plain text and code** keep the fixed 80-column, 60-row layout. For Markdown source or just the words of a rich note, open the command palette with **Ctrl+Shift+P** and run **Print as plain text or Markdown source**.

Formatted pages use a fixed portrait layout scaled to the printable area. The Windows driver receives one raster image per selected page. A PDF made this way preserves appearance but its text may not be selectable. Print colors depend on the device. Pictures use the same bounded resolution as the editor.

Formatted printing accepts up to 4 MiB of source text, 128 KiB per paragraph, 350,000 shaped glyphs, 2,000 pages and 256 Markdown picture placements. If the document exceeds these limits, use the plain text command or copy a smaller section into a separate tab. The app keeps the original document intact.

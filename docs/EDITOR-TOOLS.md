# Folding, multiple cursors and reading positions

## Code folding

Choose a code language at the bottom of the window. Put the caret on the first line of a block and press **Ctrl+[** or choose **Tools → Toggle code fold**. With line numbers enabled, click that line's gutter to do the same thing. A minus hints at a block opener. A plus marks a collapsed block. Click again to expand it, or press **Ctrl+]** to expand all folds.

The editor recognizes a run of more deeply indented lines. It also checks for a closing delimiter on its own line after an opening brace, bracket or parenthesis. This is a visual aid and can miss unconventional layouts or identify a block inside a comment.

You can keep several blocks closed and edit visible lines. Changes to line structure, undo, a jump to a search hit, adding extra cursors or selecting across hidden lines reveal the full text. Backspace or Delete at a hidden join first reveals the text. Save and recovery always include every line. Reopening starts with all folds expanded.

## Multiple insertion points

In plain text, Markdown source and code, hold **Alt** and click where you want another cursor. Alt-click it again to remove it. **Ctrl+Shift+K** adds a cursor above and **Ctrl+Shift+J** adds one below. These commands also appear in **Tools** and the command palette. The keyboard commands use the primary cursor's character position, stopping at the end of a shorter line.

Type, paste, press Enter or Tab, delete, or move the cursors with the arrow keys. All points receive the same inserted text. Paste is limited to 16 MiB of inserted text across up to 128 cursors. Automatic pair insertion and code indentation on Enter apply only to single-cursor editing.

Click the cursor count in the status bar, press **Esc**, click normally or start selecting to return to one cursor. Undo and redo operate on all changes from one multi-cursor edit together and leave one cursor. A reopened draft keeps the text and primary cursor. Extra cursors and folds are temporary. Rich documents support single-cursor editing.

## Restoring the view

Close the regular window with your tabs open. Source recovery stores the top document line, its vertical offset within wrapped text and the horizontal offset when wrapping is off. The Markdown reading pane keeps its vertical position. The last drawn source position is restored with the same font, wrapping and window layout, even if you scrolled away from the caret.

Resizing, changing fonts, reopening a changed file or expanding previously folded text can change what fits. Positions are constrained to the available content. Linked Markdown scrolling still tracks relative progress when you scroll either pane. Older sessions without the new positions use their approximate row counts.

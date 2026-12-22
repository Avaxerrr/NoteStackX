# Writing with rich text

## Start a rich note

Choose **File → New rich note**. Select words, then choose bold, italic, a typeface or a color from the toolbar. **Ctrl+B** and **Ctrl+I** work here too. Without a selection the choice applies to subsequent typing. The first color follows the theme. **Format → Clear styling** restores the defaults. Rich notes always wrap. Use **Left**, **Center** or **Right** to align the current paragraph. A selection applies the change to each paragraph it covers. Select all to change the entire note. Enter starts a new paragraph with the current alignment.

Use **Ctrl+S** to save a [rich .nsx document](NSXD.md#version-2). Its text, styles, alignment and pictures travel together. Undo and redo include styling changes. Close the window normally to keep a rich draft in an ordinary session. The version history size limit includes styling and picture data.

## Convert a copy

Use **Format → Edit rich text copy** on a text file or Markdown document. Markdown bold and italic emphasis become direct formatting. Other Markdown syntax remains editable source, including headings, lists and image references. Use Markdown Split for a full Markdown preview.

Use **Format → Plain text copy** to extract the words into another draft. Saving that draft as plain text omits styles and pictures. Clipboard text also carries no formatting. Bulk text replacements inherit the style at the beginning of the changed region. Use Undo to restore the original spans. **File → Export HTML** keeps rich styling and images in an offline reading copy.

## Pictures

In a rich note choose **Format → Embed picture** and select a local PNG or JPEG. Up to eight pictures can be stored in the document with a combined size of 4 MiB. Pictures retain their original file bytes, including any embedded metadata. The picture appears after the paragraph where the cursor was when you added it, using that paragraph’s alignment. Press Enter at the end of the paragraph to type below the picture.

Click an embedded picture to select it. The outline and the toolbar identify the selected picture. Choose **Remove picture**, press **Delete** or **Backspace**, or right-click the picture and choose **Remove picture**. **Ctrl+Z** restores the picture and its placement. Press **Esc**, click **Done**, or click in the text to cancel the selection.

Use **Pictures** or **Show gallery** to open the gallery. Click a paragraph, then choose **Place at cursor** in the gallery to move a picture or position an older attachment. Closing the gallery leaves positioned pictures visible. Deleting text keeps the pictures. Choose **Remove** in the gallery to delete one. Placement and removal can be undone. A note with individual paragraph alignment or placed pictures uses [version 3](NSXD.md#version-3), which older readers cannot open.

In Markdown, **Split** and **Reading Mode** load visible local pictures automatically. Use **Format → Show pictures** for a gallery in Source. Relative links may include subfolders. Outside-folder and remote references require a separate approval. See [Pictures in Markdown](IMAGES.md) for supported formats, privacy controls and limits.

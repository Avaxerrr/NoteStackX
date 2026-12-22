# NoteStackX documents

The preferred extension is `.nsx`. Legacy `.nsxd` files use exactly the same representation. Both extensions are recognized case-insensitively. Saving in place keeps the original path. Save As suggests `.nsx` for a legacy file and leaves the original intact when you choose a different path.

Use version 1 for Markdown and versions 2 or 3 for directly styled text. All are open JSON formats. See the [rich text guide](RICH.md).

## Version 1

A version 1 `.nsx` file stores one complete Markdown document in a UTF-8 JSON object.
Anyone can read or write the format with a JSON library. To extract a regular
`.md` file, decode the JSON and write the string at `blocks[0].markdown` as UTF-8.

```json
{"v":1,"blocks":[{"markdown":"# Release\n\n- [x] Test **saving**\n- [ ] Package\n"}]}
```

## Reading and writing

1. Require an object with exactly two keys, `v` and `blocks`. Key order and
   whitespace outside strings have no significance. Reject duplicate keys.
2. Require the integer `1` for `v`. Require an array with exactly one object
   for `blocks`. That object contains exactly one key, `markdown`, whose value
   is a string. An empty document uses the empty string.
3. Keep the Markdown source intact. This includes blank lines, trailing spaces,
   link definitions, code fences, Unicode characters and the final newline if
   present. The codec preserves line endings inside the string. A JSON writer
   may change indentation or string escaping without changing that source.
4. Refuse unsupported versions, extra fields and unexpected block types.
   Preserve the original file when the reader cannot represent its contents.

## Formatting and portability

The Markdown string carries paragraphs, headings, emphasis, links, lists,
quotes and code. Task lists, tables and strikethrough use the corresponding
[GitHub Flavored Markdown](https://github.github.com/gfm/) syntax. Keeping
the entire source in one block allows references to work across sections.
Readers may display unsupported syntax as text.

Version 1 has no separate fields for fonts, colors, layout or embedded images.
A Markdown image stores a reference and its alternative text. External files
do not travel with the document. Tab order, cursor positions, recovery data
and theme preferences stay outside the file.

The offline HTML export escapes raw HTML, including inline formatting tags,
and shows link labels and image descriptions without their destinations.
Export creates a reading copy. Keep the source document for further edits.

## Version 2

This example stores a centered paragraph with one bold word.

```json
{"v":2,"text":"Hello","rich":{"spans":[{"start":0,"end":5,"style":{"face":"serif","bold":true,"italic":false,"color":3368652}}],"alignment":"center","images":[]}}
```

- Require a UTF-8 JSON object with integer `v` equal to 2, string `text` and object `rich`. The editable text is literal Unicode with LF line endings. Carriage returns and null characters are unsupported. To extract plain text, decode JSON and read `text`.
- `spans` is an ordered list of nonoverlapping styled ranges. Require `0 <= start < end <= utf8_length(text)`. Both offsets must fall on UTF-8 scalar boundaries. The range includes its start and excludes its end.
- A span stores `start`, `end` and `style`. Store `face` as `sans`, `serif` or `mono`, `bold` and `italic` as booleans and `color` as a 24-bit RGB integer or null to inherit the theme. Unstyled text uses sans, regular weight, upright and inherited color. Actual typefaces depend on the platform.
- `alignment` is `left`, `center` or `right` for the entire text. Each string in `images` is standard padded Base64 for a PNG or JPEG attachment. Array order determines gallery order. No external path is stored. Limit the document to eight pictures and 4 MiB of combined binary file bytes before Base64. Viewers apply separate limits when decoding pixels.
- Reject unknown versions, extra fields, duplicate keys, invalid ranges and unknown style values. Unsupported files remain unchanged. Style edits may merge adjacent identical spans. Whitespace inside the text stays significant.

## Version 3

Version 3 supports mixed alignment and pictures placed after paragraphs. It retains the version 2 text, spans, alignment and image rules. It uses integer `v` equal to 3 and adds one or both of these fields inside `rich`.

- `paragraphs` maps zero-based paragraph indices to alignment overrides. For example, `{"1":"right"}` right-aligns the second paragraph. Other paragraphs inherit `alignment`.
- `positions` maps zero-based image indices to the zero-based paragraphs they follow. For example, `{"0":1}` places the first picture after the second paragraph. Pictures at the same paragraph follow gallery order. Images without a position remain gallery attachments.

Count paragraphs by splitting the literal text on LF. The empty string is one paragraph and a trailing LF starts a final empty paragraph. Map keys are unique decimal integer strings. Paragraph and image indices must exist. Omit empty maps. If both maps are absent, write version 2. Older builds cannot restore sessions containing these layouts. Export copies before downgrading.

### Interoperability

A regular Markdown save continues to write v1. Rich notes save as v2 unless they need v3 paragraph or picture layout. Use **Format → Edit rich text copy** to import Markdown emphasis into a separate draft. The original remains available. **Format → Plain text copy** extracts text only. Per-span styling, alignment and pictures have no v1 representation. Older v1 readers must reject v2. Export HTML for a standalone styled reading copy with embedded pictures.

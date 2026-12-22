# Pictures in Markdown

Open a saved Markdown file to see local pictures in the formatted editor. **Split** and **Reading Mode** also load local pictures as their placeholders scroll into view. Editing text keeps decoded pictures available. Select a picture and press Delete to remove that occurrence of its Markdown reference. The file and other references stay in place. **Source** shows the original Markdown. Use **Format → Show pictures** in Source to see a gallery. The close button stays above the scrolling pictures.

| Example | Behavior |
| --- | --- |
| `![Plan](plan.png)` | Reads a file beside the note |
| `![Logo](./assets/note%20logo.svg)` | Reads a picture in a subfolder |
| `![Plan](../plans/photo.jpg)` | Requires **Review external picture** and **Load once** |
| `![Map](https://example.org/map.webp)` | Requires **Review remote picture** and **Load once** |
| `![Icon](data:image/png;base64,…)` | Decodes small inline images from the document itself |

Relative files travel separately. When sharing a Markdown note, include the picture files and keep the same folder structure. A [rich note](RICH.md) can store pictures inside its own document.

## Adding and refreshing pictures

Use **Format → Insert picture…**, drop a picture onto a Markdown note, or choose **Edit → Paste picture** for a clipboard bitmap. Save an untitled note first so the app can store a relative reference. Keep the file on disk while you need it. Removing a Markdown reference does not delete the linked file.

To reload a modified file, use **Format → Hide pictures**, then **Format → Show pictures**. Switching tabs also releases cached thumbnails. When a local file cannot be decoded, correct it or the link and choose **Retry**. A missing picture never blocks the document from opening.

## Privacy

Review outside-folder references or HTTPS links in **Split** or **Reading Mode**. The review displays the target. Choosing **Load once** on a remote image sends the URL, including any query, to the site and reveals your network address. Only do this for links you trust. No approval is saved. A cached image can appear at multiple references to the same URL. Hiding pictures or switching tabs releases the cache. A new request requires another approval.

HTTPS downloads use the system certificate store, a ten-second timeout, port 443 and public addresses. The app sends no note contents, referring page, cookies or account credentials. Requests do not follow redirects or use proxies. Plain HTTP, network share paths, absolute image paths, symlinks and Windows junctions are unsupported. Use local copies for sites requiring sign-in, redirects or unsupported formats.

## Limits

- Up to eight decoded thumbnails in the active tab, each up to 800 × 600. **Load picture** can replace the oldest cached picture. The formatted editor and the source gallery scan up to 64 references for the first eight available pictures.
- PNG, JPEG, WebP and GIF files up to 4 MiB each, with an 8,192-pixel limit per side and a decoder memory limit. Animated pictures display the first frame.
- Basic SVG drawings up to 512 KiB. Complex filters, scripts, stylesheets, embedded resources and linked elements are unsupported. External SVG resources never load.
- Inline Base64 data up to 512 KiB of encoded text. Use a separate file for larger pictures.

# NoteStackX website

The Astro site lives alongside the desktop app. It builds static files with local fonts, screenshots and illustrations. See [credits](public/credits.txt).

## Local preview

Run these commands from the website folder with Node.js 24 and npm.

```powershell
npm ci
npm run review
npm run preview -- --host 127.0.0.1 --port 4322
```

Open [the preview](http://127.0.0.1:4322/NoteStackX/) or open `Review.html` directly. The latter embeds artwork, fonts and interactive controls. Its credits link points to the adjacent public folder. Downloads, guides and release notes open GitHub.

For live editing, use `npm run dev`. To refresh the static preview after changes, run `npm run review` again.

## Verification

Run `npm test` for the release links and size labels. With the preview running, use `npm run check:ui` for browser tests. These use Edge on Windows and Playwright Chromium elsewhere. Override `PREVIEW_URL` for a different address. The tests cover seven viewport sizes and include automated accessibility checks in both themes.

## Updating downloads

The release tag, file names and byte counts in [downloads.mjs](src/downloads.mjs) correspond to a specific [NoteStackX release](https://github.com/Avaxerrr/NoteStackX/releases). Update them together and check each file before publishing. The offline build does not query the GitHub API. Only the generated `dist/` folder contains the site for hosting.

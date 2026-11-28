# Collatus

<img src="docs/assets/collatus-icon.png" alt="Collatus logo" width="144" height="144">

![Collatus comparing the 1818 and 1831 editions of Frankenstein side by side](store/screenshots/collatus_screenshot_2560x1600.png)

Collatus is a desktop app for comparing two versions of a text. It is designed for humanities scholars working with textual variants, editorial comparison, and digital humanities materials.

Load two witnesses, compare them side by side, and export the results.

To install Collatus:

- **Mac**: visit the Mac App Store (coming soon)
- **Windows**: [download the .exe installer](https://github.com/erikannotations/collatus-app/releases/tag/v0.2.0)


## Support

For help with Collatus, contact [Erik Ketzan](https://www.kcl.ac.uk/people/erik-ketzan). You can also [report a bug or request a feature on GitHub](https://github.com/erikannotations/collatus-app/issues).

Choose **Compare Frankenstein (1818 and 1831)** on the opening screen to compare Mary Shelley's two editions. Both texts are bundled with the app and work offline. The same files are available as [Variant A, 1818](samples/Frankenstein_1818.txt) and [Variant B, 1831](samples/Frankenstein_1831.txt). They come from Project Gutenberg, with prose reflowed into paragraphs. [1818 edition](https://www.gutenberg.org/ebooks/41445) · [1831 edition](https://www.gutenberg.org/ebooks/42324)

Collatus and Coleto align sentences by similarity, group consecutive changed words into one edit, and identify moved sentences. See the [shared alignment model](ALIGNMENT.md).

## What It Does

- Compares two text witnesses side by side
- Highlights additions, deletions, and substitutions
- Shows connector bars between corresponding variants
- Keeps the two panes synchronized while scrolling
- Opens files by drag-and-drop or file picker
- Displays each loaded filename above its pane
- Exports the comparison for reuse or publication

## Supported Files

Collatus currently supports:

- Plain text files (`.txt`)
- XML or TEI files (`.xml`)

When opening XML, Collatus can either compare the text content only or compare the markup as plain text.

## Running from source

With Node.js, Rust and the [Tauri platform prerequisites](https://v2.tauri.app/start/prerequisites/) installed, run `npm ci`, then `npm run dev`.

## Export Formats

Collatus can export:

- **TEI XML** — both texts with every difference encoded as TEI parallel segmentation, for digital editions
- **Web page** — a self-contained HTML page showing both texts side by side with differences highlighted
- **Spreadsheet** — every difference as a row in a CSV table (an apparatus), for Excel, Numbers or Google Sheets

## License

Collatus is released under the Apache License 2.0. See [LICENSE](LICENSE).

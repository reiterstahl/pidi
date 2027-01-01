<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="arte/pidi-animado-fondo-oscuro.svg">
  <img src="arte/pidi-animado.svg" width="360" alt="Pidi">
</picture>

**Double-click an invoice. Read the total.**

A simple PDF reader for Windows with one obsession: showing your page *now*.

[![Rust](https://img.shields.io/badge/Rust-2024-FF4F2E?style=flat-square&labelColor=343840&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Windows 10 or later](https://img.shields.io/badge/Windows-10%20%7C%2011-FF4F2E?style=flat-square&labelColor=343840)](https://github.com/reiterstahl/pidi/releases/latest)
[![PDFium](https://img.shields.io/badge/Engine-PDFium-FF4F2E?style=flat-square&labelColor=343840)](https://pdfium.googlesource.com/pdfium/)
[![Win32](https://img.shields.io/badge/API-Win32-FF4F2E?style=flat-square&labelColor=343840)](https://github.com/microsoft/windows-rs)
[![Latest release](https://img.shields.io/github/v/release/reiterstahl/pidi?style=flat-square&label=Release&color=FF4F2E&labelColor=343840)](https://github.com/reiterstahl/pidi/releases/latest)
[![License GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-FF4F2E?style=flat-square&labelColor=343840)](LICENSE)

Sibling of **[Zas](https://github.com/reiterstahl/zas)**, the image viewer, and **[Mausi](https://github.com/reiterstahl/mausi)**, which keeps the cursor at the same height between monitors.

**[⬇ Download Pidi 1.4.2 for Windows (.exe, 20.7 MB)](https://github.com/reiterstahl/pidi/releases/download/v1.4.2/Instalar-Pidi-1.4.2.exe)**

**[Install from the Microsoft Store](https://apps.microsoft.com/detail/9N5LNBW64Z6X)**

**[pidi.centeran.com](https://pidi.centeran.com/)** · [Portable version](https://github.com/reiterstahl/pidi/releases/download/v1.4.2/Pidi-portable-1.4.2.zip)

**English** · [Español](README.es.md)

</div>

![Pidi showing a report, in its light and dark themes](docs/img/pidi.png)

<div align="center"><sub>Captured under Wine, so the interface font is not the one you will see on Windows.</sub></div>

## The goal

**To build the fastest PDF reader in the world.**

It is a goal, not a claim. We will only say it once a [public benchmark that anyone can repeat](docs/measuring.md) proves it. That tool is already part of this repository.

## Results

**Exploratory.** A few openings, on one PC. It is not the comparison we want to publish yet.

Milliseconds from launching the reader until the page can be read. Lower is better.

| Reader | Invoice | Scan |
|---|---:|---:|
| **Pidi 1.0.0** | **37** | **59** |
| PDF-XChange 10.4 | 377 | 434 |
| SumatraPDF 3.6.1 portable | 428 | 517 |
| Edge 159 | 578 | 585 |
| Adobe Acrobat 26.1 | 621 | 647 |

Ryzen 9 9900X, 3840×2160 at 240 Hz, Windows 11, December 27, 2026. Median of 15 openings, each one a new process with the file already in the Windows cache; the first opening is left out.

**Read them with care:** it is a single PC and few runs. Programs that change how Windows draws text, such as MacType, [delay Pidi by about 20 ms](docs/resultados/2026-12-26-pidi-0.3.0-ryzen-9900x.md). Also, each reader opened at its own window size and zoom, and the detector still has to be checked against a recording. We make Pidi and we ran the test. [Full report](docs/resultados/2026-12-27-pidi-1.0.0-ryzen-9900x.md) · [Every opening](docs/resultados/2026-12-27-pidi-1.0.0-ryzen-9900x.csv)

## The rule

**If it doesn't help you read the page, it stays out.**

- Open, read, find, copy, zoom, print, save a copy, close. That's all.
- No editing, no accounts, no cloud. [Signing](#signing-documents) is a separate add-on: if you don't install it, Pidi never brings it up.
- Your documents never leave your computer. Pidi only goes online to [confirm a digital signature](#digital-signatures) or, if you install the add-on, to [sign](#signing-documents). It doesn't look for new versions on its own either: the last line of the menu opens a page that tells you, and your version stays in the browser.
- Nothing may delay the first page. Not even our own logo.

## Features

- **Straight to reading:** the window appears with the page already drawn, not empty.
- **Readable from the start:** it opens on the whole page or, if the text would be too small, on its full width.
- **Zoom:** from 5% to 3200%, towards the cursor. Memory use does not grow with zoom: only what you see is drawn.
- **Your way:** right-click to see one page or two, one screen at a time or continuously. Pidi remembers it.
- **Smooth movement:** the wheel and the arrow keys glide through pages instead of jumping. Right-click to turn it off.
- **Opening effect, if you want it:** the page grows from where you double-clicked. It's off by default, because reading comes first.
- **Find** with <kbd>F</kbd>, across the whole document and as you type. Accents and capitals don't matter, and it also finds words split between two lines.
- **Bookmarks:** if the document has a table of contents, it shows up beside the page. Close it and Pidi remembers. Click a section to go there; the one you are reading stays highlighted as you move.
- **Follow links** with a click, also web addresses that are only written in the text. The corner of the window says where each one goes.
- **Select and copy** with the mouse, even from one page to the next. Double-click picks a word; triple-click, a line. Pasting into Word or an email keeps the font, size, bold, colors and links.
- **Print** with <kbd>P</kbd>, using the Windows dialog. You can keep reading while it prints.
- **Save as** with <kbd>Ctrl</kbd>+<kbd>S</kbd>: an exact copy, with its signatures and its password, in the folder you choose. The original is not touched, and Pidi never replaces an existing file.
- **Long documents:** jump to any page. The file is read in parts instead of being loaded whole.
- **Any page:** different sizes in the same document, rotated pages and filled-in forms.
- **Digital signatures:** if the document is signed, a strip tells you who signed it and whether anything changed since, and a click opens the certificate. [What each color means](#digital-signatures).
- **Signing, if you want it:** with Costa Rica's digital signature, on a card or on your phone. [It's optional](#signing-documents).
- **Passwords:** if a document has one, Pidi asks for it in the same window. It is never saved.
- **Clear errors:** a missing or damaged file gets an explanation, and you can open another one right away.
- **Light or dark, in English or Spanish**, following Windows.
- **Keyboard and screen readers:** the toolbar uses native Windows controls.

Scanned documents are images: there is no text to find or copy in them, and Pidi says so.

## Status

**Version 1.4.2**, for 64-bit Windows 10 or later. It has been tried on a Windows 11 PC, on Windows Server and under Wine.

There are three ways to get it:

- **[Microsoft Store](https://apps.microsoft.com/detail/9N5LNBW64Z6X)**: signed by Microsoft, updates itself and already includes [document signing](#signing-documents). New versions may arrive a few days later than here, because Microsoft reviews them.
- **[Installer](https://github.com/reiterstahl/pidi/releases/download/v1.4.2/Instalar-Pidi-1.4.2.exe)**: for your user only, with no administrator rights. Pidi shows up under "Open with", and your default reader doesn't change until you choose it: when the installer finishes, or later with a right-click. A checkbox, off by default, adds [document signing](#signing-documents).
- **[Portable version](https://github.com/reiterstahl/pidi/releases/download/v1.4.2/Pidi-portable-1.4.2.zip)**: unzip the whole folder and drop a PDF on `pidi.exe`. It also includes the benchmark. Signing is not included.

The installer and the portable version are in [Releases](https://github.com/reiterstahl/pidi/releases). They are not code-signed, so SmartScreen may show a warning: "More info", then "Run anyway".

## Controls

| Action | Keyboard | Mouse |
|---|---|---|
| Scroll down / up, then next / previous page | <kbd>Space</kbd> / <kbd>Shift</kbd>+<kbd>Space</kbd>, <kbd>PgDn</kbd> / <kbd>PgUp</kbd>, <kbd>↓</kbd> / <kbd>↑</kbd> | Wheel |
| Next / previous page | <kbd>→</kbd> / <kbd>←</kbd> | <kbd>›</kbd> <kbd>‹</kbd> buttons |
| First / last page | <kbd>Home</kbd> / <kbd>End</kbd> | |
| Go to a page | <kbd>Ctrl</kbd>+<kbd>G</kbd>, number, <kbd>Enter</kbd> | Click the page number |
| Find / next result / previous | <kbd>F</kbd> or <kbd>Ctrl</kbd>+<kbd>F</kbd> / <kbd>F3</kbd> / <kbd>Shift</kbd>+<kbd>F3</kbd> | Find button |
| Show or hide bookmarks, if there are any | <kbd>B</kbd> or <kbd>Ctrl</kbd>+<kbd>B</kbd> | Bookmarks button |
| Move through the bookmarks / open or close a section / go there | <kbd>↑</kbd> <kbd>↓</kbd> / <kbd>→</kbd> <kbd>←</kbd> / <kbd>Enter</kbd> | Click the title or its arrow |
| Copy | <kbd>Ctrl</kbd>+<kbd>C</kbd> | Drag over the text and right-click |
| Select all | <kbd>Ctrl</kbd>+<kbd>A</kbd> | Right-click |
| Zoom | <kbd>+</kbd> <kbd>-</kbd> | <kbd>Ctrl</kbd>+wheel |
| Whole page / actual size / full width | <kbd>0</kbd> / <kbd>1</kbd> / <kbd>2</kbd> | Page and Width buttons |
| Move around a page larger than the window | <kbd>←</kbd> <kbd>→</kbd> <kbd>↑</kbd> <kbd>↓</kbd> | Drag with the hand where there is no text, or with the middle button anywhere |
| Choose how pages are shown, smooth movement and the opening effect | <kbd>Shift</kbd>+<kbd>F10</kbd> | Right-click |
| Print | <kbd>P</kbd> or <kbd>Ctrl</kbd>+<kbd>P</kbd> | Right-click |
| Save a copy in another folder | <kbd>Ctrl</kbd>+<kbd>S</kbd> | Save button |
| Sign, if you installed it | <kbd>S</kbd> | Sign button |
| Open another document | <kbd>Ctrl</kbd>+<kbd>O</kbd> | Drop it on the window |
| Move through the toolbar | <kbd>Tab</kbd> | |
| Close | <kbd>Ctrl</kbd>+<kbd>W</kbd> | |

These are the keys when Pidi is in English. In Spanish the letters follow the words: **B** finds (*buscar*), **M** shows the bookmarks (*marcadores*) and **F** signs (*firmar*). The ones with <kbd>Ctrl</kbd> that every program shares work in both.

## Digital signatures

A document with no signature shows nothing. If it has one, Pidi checks it after showing the page:

| Strip | What it means |
|---|---|
| **Green** | What was signed has not changed, and Windows trusts whoever issued the certificate |
| **Neutral** | Still being checked |
| **Amber** | There is a signature, but something could not be confirmed: the identity, whether the certificate was valid, or what was added after signing |
| **Red** | The document changed after it was signed, or the certificate was revoked |

- **Click the strip** to see the certificate in the Windows viewer: who issued it, its dates and the chain behind it. If several people signed, you choose whose.
- **If Costa Rica's certificates are missing** on your computer, which don't come with Windows, the strip says so in amber and offers the official page that has them. Pidi never installs them for you: who to trust is your decision.
- **It is confirmed online.** Pidi has Windows find out whether the certificate was revoked. Without a connection, the strip stays green and says it could not be confirmed.
- **What is shared:** whoever issued the certificate can see your IP address and which certificate was looked up. Never the document.
- **Who is not contacted:** if Windows doesn't recognize the issuer, Pidi only asks Microsoft for its list of authorities. The addresses inside that certificate are not visited: a PDF can't use its signature to report that you opened it.
- **A revoked or expired certificate** doesn't invalidate what was signed earlier, if a trusted timestamp proves it.
- **Long-term signatures** carry certificates, revocation lists and a timestamp after the signature. Pidi recognizes them and the strip stays green. If anything else was added, it shows in amber.
- Only digital signatures count. A picture of a signature proves nothing, and Pidi doesn't point it out.

## Signing documents

This is an optional add-on for people who have Costa Rica's digital signature. You choose it when installing; to add or remove it later, run the installer again. In the Microsoft Store version, turn it on or off from the menu. You don't need to install [eSign](https://github.com/reiterstahl/esign): its engine is already inside.

1. Press **Sign** in the toolbar.
2. Choose **card** or **phone** and one of the twelve designs for the visible signature, or your own, then drag it into place.
3. Press **Sign here**. With the card, type your PIN; with the phone, approve the signature in GAUDI.

- **A signed copy is saved.** The original is not touched.
- **What you need:** for the card, the reader and the Firma Digital software you already use; for the phone, the Central Bank's GAUDI Agent.
- **Your PIN** goes straight to the card. It isn't saved, and Pidi never retries it on its own.
- **What is shared:** with the card, the timestamp and the certificate's status are requested online, but the document stays on your computer. With the phone, the copy is handed to the GAUDI Agent, which does the signing.
- **Your own handwriting:** draw it with the mouse, a pen or your finger, upload an image, or type it. It is only the picture in the visible signature: what counts is the digital signature, and the name, ID and date always come from it.
- **What it remembers:** your ID number, your name, the last design and your handwritten signature, if you added one, only in your Windows user account. Removing the add-on erases them.
- **Password-protected documents:** Pidi doesn't ask for the password again, and the signed copy keeps it. If whoever protected the document doesn't allow changes, it can't be signed.
- **What it can't do yet:** use the phone to sign a document that has a password or is already signed. The card works for both.

## How it is built to be fast

These are design choices. How much each one helps still has to be measured.

1. **Everything starts at once.** PDFium loads and opens the document while the window is being created.
2. **The first frame doesn't wait for the graphics card.** It is drawn with GDI.
3. **The window is never blocked.** PDFium works on its own thread, and the window never waits for it.
4. **No queue.** Only the latest request matters. A page you already left is abandoned halfway through.
5. **Whatever isn't reading comes later.** The first frame includes a drawing of the toolbar, but its buttons are created once that frame is out. Coming to the front, which is slow on Windows, waits too.
6. **It doesn't ask for what it doesn't need.** PDFium asks for every installed font before the first page. Pidi avoids that unless the document names an uncommon one.
7. **The window gets ready under cover.** When the page arrives, it only has to be painted.
8. **When resizing, it draws first.** The window grows once the sharp page is ready.

## Code signing policy

Releases are not signed yet. The [code signing policy](docs/code-signing.md) says who approves them, what will be signed and how each version is built from this repository.

## Security and privacy

- It uses a PDFium build without V8 or XFA: the JavaScript inside a PDF has nothing to run on.
- An unsigned document never causes a connection. A signed one causes [only what is needed](#digital-signatures).
- A document cannot open anything by itself. A link opens only when you click it, only if it is a web page, an e-mail address or another page of the same document, and Pidi shows first where it goes.
- Pidi never writes to your documents. Signing saves a copy.
- A password stays in memory only, and only while the document is open.
- If the author doesn't allow copying or printing, Pidi respects it.
- Its optional timing log never includes the path or the contents of a document.
- The [privacy policy](docs/privacy.md) lists every connection and everything Pidi remembers.

PDFium still reads untrusted files inside Pidi's own process. Isolating it is [an open decision](docs/decisiones.md).

## How we test it

| Test | What it checks | Result |
|---|---|---|
| Sample documents | Invoice, scan, charts, 800 pages, seven page sizes with rotations, form, damaged and protected files | Pass |
| Bursts | Dozens of page and document changes in a row: the last one always wins | Pass |
| Fonts | With and without the Windows font list, pages come out identical, pixel by pixel | Pass under Wine |
| Signatures | Eighteen documents: valid, long-term, altered, forged, with additions, expired, revoked, from an unknown authority, and with Costa Rica's authority missing or imitated | Pass on Windows Server |
| Hostile documents | Absurd page sizes, hundreds of thousands of links, thousands of pages sharing the same text, bookmarks that loop back on themselves, a file that changes before printing: Pidi always answers, and opens the next one | Pass |
| Disguised changes | More than twenty ways to change a signed document and pass it off as a timestamp: none turns green | Pass |
| Online check | With a test issuer on the same computer: valid, revoked, slow and not answering. Nothing is requested from an unknown authority | Pass on Windows Server. Updating the list of authorities still has to be tested |
| Like a person, under Wine | Opens paths with spaces and Unicode, navigates, zooms, searches, selects and copies, types passwords, recovers from errors, changes the page layout, drags, uses only the keyboard | Pass |
| Text | Letters are where you see them, on rotated pages too. Searches 800 pages without delaying reading, and copies the whole document | Pass |
| Printing | Really prints to a PDF and compares it with the original: invoice, filled-in form, a document with a password, and pages of different sizes and rotations | Pass on Windows Server. Also tried on paper |
| Flicker | Records every frame on screen while opening: none half drawn | Pass over 54 openings on Windows 11. On Windows Server with no graphics card, about 6 in 100 show one, the same as 0.3.1 |
| Smooth movement | Measures how often a frame comes out while the wheel turns, at 4K and 240 Hz | Median of 4.2 ms, one for every screen frame |
| Signing | With a made-up card and a made-up GAUDI: the twelve designs, the handwritten one, a wrong PIN, cancelling, signing twice, and documents with a password. Another program, pyHanko, validates the result | Pass on Linux, under Wine and on Windows Server. Also tried with a real card and a real phone |
| Installer | Installs, opens a PDF by file type, adds and removes signing, updates while Pidi is open, and uninstalls without leaving traces or touching other readers | Pass under Wine and on Windows Server |
| The benchmark itself | Recognizes the sample documents at five zoom levels, and rejects a blurry preview or a page without text | Pass |
| Real Windows | Opens, navigates, zooms, maximizes and closes on Windows 11, at 4K and 150% scaling | Passes |

## Technology

| Technology | What it does here |
|---|---|
| [Rust](https://www.rust-lang.org) | The whole program, compiled to native code with no runtime or UI framework |
| [PDFium](https://pdfium.googlesource.com/pdfium/) | Reads and draws the PDF. It is the engine in Chrome |
| [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) | Its compiled library, at a fixed version with a verified SHA-256 |
| [windows-rs](https://github.com/microsoft/windows-rs) | Direct access to the Windows API |
| Win32 and GDI | Window, toolbar and drawing |
| AppKit, Core Animation and PDFKit, through [objc2](https://github.com/madsmtm/objc2) | On macOS: window, drawing and printing |
| Windows CryptoAPI | Checking digital signatures |
| Direct3D 11 and Desktop Duplication | How the benchmark watches the screen |
| [NSIS](https://nsis.sourceforge.io) | Installer |
| Docker, MinGW-w64 and Wine | Building and testing for Windows from Linux |

## Project layout

| Folder | Contents |
|---|---|
| `crates/nucleo` | Core: PDFium, its worker thread, page layout and interface text. Independent of the operating system |
| `crates/pidi` | The Windows reader |
| `crates/mac` | The macOS reader, in progress |
| `crates/medidor` | The benchmark tool |
| `complementos` | Optional parts, built separately: signing with Costa Rica's digital signature, using the [eSign](https://github.com/reiterstahl/esign) engine |
| `muestras` | Sample PDFs, made up and free to redistribute |
| `instalador` | Installer script |
| `arte` | Logo, icon and animation |
| `tools` | Build and test scripts |
| `docs` | [How we measure](docs/measuring.md) and, in Spanish, [design decisions](docs/decisiones.md) and [technical handoff](docs/handoff-codex.md) |

The code and its comments are written in Spanish.

## Build

You only need Linux and Docker:

```bash
tools/compilar.sh --pruebas   # tests, lints and builds; leaves everything in dist/
tools/probar-wine.sh          # uses the reader, the installer and the benchmark under Wine, saves screenshots
tools/probar-exe.sh           # runs the tests built for Windows under Wine
tools/firmas.sh               # generates the signed sample PDFs again, with new certificates
tools/muestras.sh             # generates the sample PDFs again
```

`tools/pdfium.sh` downloads PDFium the first time. The portable version already includes it: Pidi downloads nothing when it opens.

The macOS version is built on a Mac, with `tools/mac/empaquetar.sh --repartir`.

## Roadmap

- [x] Prototype: open, navigate and zoom
- [x] Benchmark tool and sample documents
- [x] First tests on real Windows
- [x] Recognize signed documents
- [x] Continuous and two-page views, and printing
- [ ] First full comparison, with aligned windows
- [x] Passwords
- [x] Searching and selecting text
- [x] Interface in English
- [x] Default reader
- [x] Following links
- [x] Bookmarks
- [x] Signing with Costa Rica's digital signature, as an add-on
- [x] Signing password-protected PDFs
- [x] Your handwritten signature in the visible one
- [x] Copying text with its formatting
- [ ] macOS version (in progress)

## License

Pidi is free software under the [GPL-3.0](LICENSE): you can use, study, share and modify it. If you distribute your own version, you must share its source code under the same license.

PDFium and the other libraries keep their own licenses, included in the `licencias` folder of the portable version and in the installer's `LICENCIAS.txt`.

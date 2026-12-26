# Third-party components

Citrus Drop source is provided under LICENSE (MIT). Project credits are in
AUTHORS.md. Its dependencies are separate projects with their own licenses:

| Component | Purpose | License |
| --- | --- | --- |
| Slint 1.19 | Desktop UI | Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0 |
| PDFium 7881 and its dependencies | PDF rendering and text | BSD-style and individual third-party licenses |
| Pretendard v1.3.9 by Kil Hyung-jin | Typeface | SIL Open Font License 1.1, see assets/fonts/OFL.txt |
| Rust crates listed in Cargo.lock | Image, PDF, ZIP and system support | Mostly MIT, Apache-2.0 or BSD |

The complete list and license texts of the components inside the executable are
collected by `cargo xtask fetch`, embedded in the executable, and can be opened
from the application's information dialog. The dialog also shows the "Made with
Slint" attribution required by Slint's license. Keep both when redistributing.

PDFium is the prebuilt library from the pdfium-binaries project. The executable
carries it inside and writes it to the user's application data folder before
loading it. The font is bundled unchanged and retains its own license.

FFmpeg is optional and is not included or downloaded by Citrus Drop. Its
license depends on the FFmpeg build that the user selects.

Sources:
- https://slint.dev/
- https://pdfium.googlesource.com/pdfium/
- https://github.com/bblanchon/pdfium-binaries
- https://github.com/orioncactus/pretendard/tree/v1.3.9

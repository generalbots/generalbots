# pdf.js browser distribution

- Version: pdf.js 6.5.438 (Mozilla Foundation)
- License: Apache-2.0; see `LICENSE` and the license files under `wasm/` and `standard_fonts/`.
- Local files used by Assistant: `pdf.min.js` (ES module) and `pdf.worker.min.js` (worker script).
- Served only from `/suite/vendor/pdfjs/`; no CDN, no Node/npm runtime requirement.
- `18b_pdf_view.js` sets `GlobalWorkerOptions.workerSrc` to `pdf.worker.min.js` and loads `pdf.min.js` with dynamic `import()`.

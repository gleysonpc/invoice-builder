# Invoice Builder

Standalone desktop app (Rust + [GPUI](https://gpui.rs)) to create invoices and export them as PDF, laid out like `reference/Invoice - 0051.pdf`.

## Build and run

```sh
cargo build --release
./target/release/invoice-builder
```

The result is a single self-contained executable (the PDF font and the app icon are embedded); running it opens the app.

### macOS app bundle

To get a `.app` with the logo in Finder and the Dock:

```sh
scripts/bundle-macos.sh        # writes dist/Invoice Builder.app
```

The script builds release, generates `AppIcon.icns` from `assets/images/invoice.png`, writes `Info.plist` and ad-hoc signs the bundle.

macOS needs Xcode plus the Metal toolchain: `xcodebuild -downloadComponent MetalToolchain`.
Linux needs the usual GPUI system libraries (see `.github/workflows/build.yml`).

## Features

- Logo (click or drag a PNG/JPEG). Without a logo the sender name is printed in its place.
- From / To blocks; "Save as default sender / client" persists them for new invoices.
- Invoice number (next number suggested automatically, `0051` -> `0052`), invoice date, due date.
- Items: product, optional description, quantity, unit price, tax (fixed amount) and line total.
- Invoice Summary: subtotal, tax, total (USD).
- History of saved invoices: open, duplicate, delete.
- Export PDF (also saves the invoice to the history).

## Data location

Settings, logos and invoice history are JSON files in the user config directory
(on macOS `~/Library/Application Support/com.gleysonpc.invoice-builder`). Set `INVOICE_BUILDER_DIR` to use another folder.

## Tests

`cargo test` also writes sample PDFs to `target/samples/`.

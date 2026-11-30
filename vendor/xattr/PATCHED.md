# Local patch of xattr 0.2.3

Copy of `xattr` 0.2.3 (MIT/Apache-2.0, see the LICENSE files) with one change in
`src/sys/mod.rs`: on Linux and Android `ENOATTR` is defined as `libc::ENODATA`.

Why: recent `libc` releases removed the deprecated `ENOATTR` alias on Linux, which
breaks `xattr` 0.2.3 there (`cannot find value ENOATTR in crate ::libc`). `xattr` is
pulled in through `gpui` -> `gpui_http_client` -> `zed-async-tar`, which pins `xattr = "0.2"`.

Used through `[patch.crates-io]` in the root `Cargo.toml`. Remove both once GPUI's
dependency tree moves to a fixed `xattr`.

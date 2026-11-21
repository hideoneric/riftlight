# Patched xattr 0.2.3

This is xattr 0.2.3 from crates.io with one change in `src/sys/mod.rs`.

gpui 0.2.2 depends on it through `gpui_http_client -> zed-async-tar`. Newer
`libc` releases removed `libc::ENOATTR` on Linux and Android, so the upstream
crate no longer compiles there. On those platforms `ENOATTR` has always been an
alias for `ENODATA`, so the patch uses `libc::ENODATA` on Linux and Android and
keeps `libc::ENOATTR` everywhere else.

Remove this directory and the `[patch.crates-io]` entry in the root
`Cargo.toml` once gpui depends on a fixed xattr release.

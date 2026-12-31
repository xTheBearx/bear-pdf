# Developing Bear PDF

## Build and run

You need a current stable [Rust](https://rustup.rs).

```sh
cargo run --release -- file.pdf
```

On Linux the build also needs `libxkbcommon-dev` and `libwayland-dev` (or your system's
equivalents). The program uses the desktop's file dialogs (XDG portal) and `lp` (CUPS).

The checks are listed in [AGENTS.md](AGENTS.md).

## Publish a release

1. Raise `version` in `Cargo.toml`, run `cargo build` to update `Cargo.lock`, and merge to `main`.
2. In **Actions → Release**, choose **Run workflow** on `main`.

The workflow builds every package for x64 and ARM64, installs and removes them on Linux and
Windows, builds and opens the Mac disk image, then publishes the release with `SHA256SUMS`. A pull request that changes packaging
runs the same tests and publishes nothing.

## Windows signing

A release stops unless the Windows files can be signed. Once, on your own Windows PC, run:

```powershell
powershell -ExecutionPolicy Bypass -File packaging\new-signing-key.ps1
```

It makes a key and has you save it as the repository secrets `WINDOWS_CERTIFICATE` and
`WINDOWS_CERTIFICATE_PASSWORD`. The certificate is self-signed, so Windows still warns people
who download the setup program. Removing that warning needs a certificate bought from a
certificate authority.

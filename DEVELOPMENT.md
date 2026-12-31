# Developing Bear PDF

## Build and run

You need a current stable [Rust](https://rustup.rs).

```sh
cargo run --release -- file.pdf
```

On Linux the build also needs `libxkbcommon-dev` and `libwayland-dev` (or your system's
equivalents). The program uses the desktop's file dialogs (XDG portal) and `lp` (CUPS).

## Test

Tests run on your own computer, not on GitHub. Before committing, and before tagging:

```sh
bash tools/check.sh
```

The commands it runs are listed in [AGENTS.md](AGENTS.md).

## Publish a release

A release is the only thing that runs on GitHub.

1. Raise `version` in `Cargo.toml`, run `cargo build` to update `Cargo.lock`, and merge to `main`.
2. Run `bash tools/check.sh`.
3. Tag the commit with the same version and push the tag:

```sh
git tag v0.1.0
```

```sh
git push origin v0.1.0
```

**Check for updates** in the program finds these files by their names and `SHA256SUMS`, so keep
both unchanged.

The workflow builds every package, checks that each installs on the system it is for, then
publishes the release with `SHA256SUMS`. If a step fails, nothing is published.

## Windows signing

A release stops unless the Windows files can be signed. Once, on your own Windows PC, run:

```powershell
powershell -ExecutionPolicy Bypass -File packaging\new-signing-key.ps1
```

It makes a key and has you save it as the repository secrets `WINDOWS_CERTIFICATE` and
`WINDOWS_CERTIFICATE_PASSWORD`. The certificate is self-signed, so Windows still warns people
who download the setup program. Removing that warning needs a certificate bought from a
certificate authority.

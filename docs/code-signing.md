# Code signing policy

[Español](firma-de-codigo.es.md)

**Releases are not signed yet.** Version 1.4.2 and earlier have no digital signature. In December 2026, Pidi applied to [SignPath Foundation](https://signpath.org/), which signs open source projects. It has not been accepted yet, and we can apply again later. This page says how signed releases will work if it is accepted:

> Free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

## Roles

| Role | Who |
|---|---|
| Committers and reviewers | [@reiterstahl](https://github.com/reiterstahl) |
| Approvers | [@reiterstahl](https://github.com/reiterstahl) |

Changes proposed by anyone else are reviewed before they are merged. Accounts with a role use multi-factor authentication on GitHub and SignPath.

## What is signed

`pidi.exe`, `medidor.exe`, `pidi-firma.exe`, the installer and the uninstaller: only programs built from the source in this repository.

`pdfium.dll` is not signed by us. It comes from [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) at a fixed version, and the build stops if its SHA-256 doesn't match.

## How a release is made

1. A version tag on `main` starts the [Publicar](../.github/workflows/publicar.yml) workflow on GitHub's own runners.
2. It runs the tests and builds the programs with [tools/compilar.sh](../tools/compilar.sh).
3. SignPath checks where they came from, a person approves the request, and SignPath signs them. The key never leaves SignPath.
4. The installer is assembled with the signed programs, then approved and signed the same way.
5. The result waits in a draft release. A person publishes it.

What SignPath has to check in each file is in [.signpath](../.signpath).

## Privacy

Pidi goes online only to check a digital signature, or to sign when you ask it to. See the [privacy policy](privacy.md).

## Reporting a problem

If a signed file looks wrong, [open an issue](https://github.com/reiterstahl/pidi/issues) or write to SignPath at support@signpath.io.

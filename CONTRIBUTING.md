# Contributing to Tabwise

Thanks for helping! Bug reports, ideas, translations, testing on real hardware and pull requests are all welcome.

| You have… | You can help with… |
|---|---|
| **A Mac with Apple silicon** | The Mac app (Swift, SwiftUI and AppKit), the primary version |
| **A Windows PC** | The Windows app in [`windows/`](windows/README.md) (Rust, Tauri 2, Svelte 5). It is built and tested in CI but has had little use on real PCs yet: running it and reporting what works helps a lot |
| **A second language** | The Dutch, German, French and Spanish texts |
| **Ten minutes** | Try Tabwise and open an issue about anything confusing or broken |

If you want to work on something bigger, open an issue first (or comment on one) so nobody does the same work twice.

## Your first pull request

1. Fork the repository and make a branch: `fix/short-description`, `feat/…`, `docs/…` or `i18n/…`.
2. Build and run what you change:
   - **Mac:** Xcode 27 and XcodeGen (`brew install xcodegen`), then `xcodegen` and open `Tabwise.xcodeproj`. See
     the [README](README.md#build-and-run).
   - **Windows:** see [windows/README.md](windows/README.md).
3. Keep the change to one topic.
4. Run the checks for what you touched:
   - **Mac:** `xcodebuild test -project Tabwise.xcodeproj -scheme Tabwise -derivedDataPath .build/DerivedData
     -skipMacroValidation -skipPackagePluginValidation`
   - **Windows:** in `windows/`, `npm run check && npm test`, then `cargo fmt --all --check`,
     `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`
5. Open a pull request with the template. CI builds and tests the Mac app and the Windows app; a maintainer reviews it.
   Everything reaches `main` through a pull request whose checks pass, maintainers' changes included. Once merged it
   ships by itself in the next release (see the README's Download section for the `release:` labels).

## Conventions

- Code, comments, docs, commit messages and branch names are in English.
- Every text the user sees is in all five languages: English, Dutch, German, French and Spanish (Mac:
  `Sources/Support/I18n+*.swift`; Windows: `windows/core/src/i18n.rs` and `windows/src/lib/i18n`). If you do not
  speak one, say so in the pull request and a maintainer fills it in.
- Privacy is the point of the app: nothing typed, read from the screen or learned leaves the computer unless the user
  chose a model outside it, and secrets are filtered before anything is stored (`CompletionPrivacy`).
- Tests never open a window, start the key listener or post input.
- Do not commit screenshots, logs or builds; drag them into the pull request instead.

## Reporting issues

Use the issue forms. Leave out API keys, personal data and text you do not want to share. Security problems go through
[private vulnerability reporting](https://github.com/IAMichan/Tabwise/security/advisories/new), see
[SECURITY.md](SECURITY.md).

By contributing you agree that your contribution is licensed under the [MIT License](LICENSE) and you follow the
[Code of Conduct](CODE_OF_CONDUCT.md).

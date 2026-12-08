## Summary

## Related issues

<!-- `Closes #123` for each issue this resolves, `Part of #123` for one that stays open, or "None". -->

## Release

<!-- Merging releases a new patch version by itself (0.2.0 › 0.2.1) when the apps change. Label the pull request
"release: minor" or "release: major" for a bigger step, or "release: skip" to ship nothing. -->

## Testing

<!-- What you ran and what you saw. For a visible change, a before/after screenshot (drag it in here, never commit it).
Say what you could not check. Made with a coding agent? Name the agent and model. -->

- [ ] Mac: `xcodegen` and `xcodebuild test` pass (see the README), if the Mac app changed
- [ ] Windows: `npm run check && npm test` and `cargo clippy` / `cargo test` in `windows/` pass, if `windows/` changed
- [ ] New texts are in all five languages (English, Dutch, German, French, Spanish)
- [ ] Nothing typed, read from the screen or learned leaves the computer unless the user chose a model outside it

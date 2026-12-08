# Security Policy

Tabwise reads what you type in other apps, the text around the field (through Accessibility or a picture of the
window), and keeps writing samples to learn from. It runs without the App Sandbox because macOS allows none of that
from inside it. We take security issues seriously.

## Reporting a vulnerability

Please **do not** report security vulnerabilities in public issues. Use
[GitHub private vulnerability reporting](https://github.com/IAMichan/Tabwise/security/advisories/new) instead, with:

- a description of the issue and its impact;
- steps to reproduce or a proof of concept;
- the affected version or commit.

You get a first answer within 7 days.

## Of particular interest

- Typed text, screen text or writing samples leaving the computer when no model outside it was chosen, or reaching a
  log or file in plain text.
- Secrets (passwords, API keys, card numbers, tokens) getting past the privacy filter into the prompt or the samples.
- Suggestions in password fields or while Secure Event Input is on.
- The sealed samples (`CompletionSealing`) being readable without the key, or the key leaking from the Keychain or the
  Windows Credential Manager.
- Another process using Tabwise's Accessibility or Input Monitoring permission, or making Tabwise type.
- Prompt injection through screen text that makes Tabwise type something the user did not see as a suggestion.

## Supported versions

Security fixes go into the latest release and `main`.

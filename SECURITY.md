# Security Policy

## Supported Versions

Launchbase is in beta. Security fixes go into the latest release and the
`main` branch. If you found a problem in an older release, please check whether
it still happens in the [latest release](https://github.com/Dhananjaydev84/Launchbase/releases/latest) first.

| Version                         | Supported          |
| ------------------------------- | ------------------ |
| Latest release                  | :white_check_mark: |
| Latest `main`                   | :white_check_mark: |
| Older releases and builds       | :x:                |

## Reporting a Vulnerability

**Please don't open a public issue for security problems.**

Report privately through GitHub instead:

1. Go to the [Security tab](https://github.com/Dhananjaydev84/Launchbase/security) of this repository.
2. Click **Report a vulnerability**.
3. Describe the problem, how to reproduce it, and what an attacker could do with it.
   Include your Windows version and the Launchbase version you're using (or the
   commit you built from).

### What to expect

Launchbase is maintained by one person in their spare time, so these are best-effort:

- **Acknowledgement** within 7 days of your report.
- **Updates** at least every 14 days while it's being looked at.
- **If accepted:** I'll work on a fix, credit you in the fix (unless you'd rather
  not be named), and publish a security advisory once the fix is in a release.
- **If declined:** I'll explain why, for example if it's out of scope or needs
  the attacker to already control your account.

Please give me a reasonable chance to fix the problem before sharing it publicly.

## Scope

Things that are in scope include:

- Getting Launchbase to run a program that the user didn't add to a list.
- Tampering with `%APPDATA%\Launchbase\config.json` in a way that leads to
  running code with more privileges than the attacker already had.
- Closing or force-stopping processes that aren't part of the user's list.
- Problems in the webview UI, such as script injection through app names or paths.

Out of scope:

- Attacks that need someone who is already signed in to your Windows account, or
  who already has admin rights. They can run programs directly anyway.
- The Windows SmartScreen / Smart App Control warning. Launchbase isn't
  code-signed yet; this is known and covered in the README.
- Vulnerabilities in dependencies (Tauri, WebView2, crates, npm packages) that
  don't affect Launchbase. Please report those to the project concerned.

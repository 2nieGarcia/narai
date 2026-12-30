# Code signing policy

**Status: Narai is not signed yet.** This page is the policy signed releases will follow, and part of
what the SignPath Foundation asks for before it accepts a project. Progress:
[#15](https://github.com/2nieGarcia/narai/issues/15).

Once the project is accepted:

> Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
> [SignPath Foundation](https://signpath.org)

Windows will then show **SignPath Foundation** as the publisher, not the author's name.

## Until then

- **SmartScreen** warns that the publisher is unknown. Choose **More info → Run anyway**.
- **Smart App Control** (some Windows 11 PCs) blocks `narai.exe` and offers no way past it. Narai can't
  run on those PCs until it is signed. We don't recommend turning Smart App Control off for this:
  Windows may not let you turn it back on without a reset.

Download only from [this repository's releases](https://github.com/2nieGarcia/narai/releases).

## Roles

| Role | Who |
| --- | --- |
| Authors (commit without extra review) | [2nieGarcia](https://github.com/2nieGarcia) |
| Reviewers (review every outside change) | [2nieGarcia](https://github.com/2nieGarcia) |
| Approvers (approve each signing request) | [2nieGarcia](https://github.com/2nieGarcia) |

Everyone with one of these roles must use multi-factor authentication on GitHub and on SignPath.

## What gets signed, and how

- Only Narai's own Windows files: `narai.exe`, the uninstaller and `Narai-Windows-Setup.exe`. The app
  has to be signed as well as the installer, because Smart App Control checks the app itself.
- Only files built by [`release.yml`](../.github/workflows/release.yml) on GitHub Actions, from a `v*`
  tag in this repository. Nothing built on a personal computer is signed.
- Every release is approved by hand by an approver. Signing is never automatic.
- Product name `Narai`, and the same product version as the tag, on every signed file.
- Linux packages are not covered by this policy and are not signed.

## Privacy

This program will not transfer any information to other networked systems unless specifically
requested by the user or the person installing or operating it.

The only requests Narai makes over the internet:

| When | Where | What is sent |
| --- | --- | --- |
| You click **Check for updates** | `api.github.com` | The installed version, in the `User-Agent` header |
| You click **Download** after that | `github.com`, in your browser | An ordinary browser download |
| You chose a reader for the prompt box and pressed Enter in it | Anthropic, directly or through your Claude Code or OpenCode (which may use another provider you set up) | The sentence and today's list (tasks, habits, counters) |
| You click **Send feedback** or **Report a bug** | `narai-orpin.vercel.app`, in your browser | Narai's version and Windows or Linux, in the address. The form sends nothing until you do |
| You clicked **Download** under Speak to the prompt box | `github.com` and `huggingface.co`, and the file servers they redirect to | An ordinary HTTPS download, once. No sound or text is ever sent |
| You added a calendar feed | The address you added | An ordinary HTTPS request, every 15 minutes while Narai is open |
| You connected Google Calendar | `accounts.google.com` (in your browser), `oauth2.googleapis.com` and `www.googleapis.com` | Your sign-in token and requests for your calendar list and today's events, when Settings or today's events are shown and every 15 minutes after. Disconnect asks Google to revoke the token |

That download is not part of the installer and is not signed by this project:

| What | Source | Licence |
| --- | --- | --- |
| whisper.cpp `whisper-cli.exe` and its libraries | [ggml-org/whisper.cpp releases](https://github.com/ggml-org/whisper.cpp/releases), build b5907 | MIT |
| Whisper `ggml-base-q5_1.bin` model | [ggerganov/whisper.cpp on Hugging Face](https://huggingface.co/ggerganov/whisper.cpp) | MIT |

Those services see your IP address, as with any web request, and their own privacy policies apply.
Narai has no account, telemetry, analytics or crash reporting.

## Changes to your system

- Installs for your user only, with no admin rights.
- **Open Narai when I sign in** adds one entry to your user's startup list. It can be turned off in
  the welcome and in Settings.
- Installing over Keel (the old name) removes Keel and copies its settings.
- Uninstall from **Windows Settings → Apps**. Your vault folder is never removed.

## Steps left

1. ~~Build the installer in GitHub Actions.~~ Done.
2. ~~Publish this policy and link it from the README.~~ Done.
3. Confirm multi-factor authentication for everyone with write access.
4. Apply at [signpath.org](https://signpath.org) and wait for approval.
5. Add the signing step to `release.yml`: sign `narai.exe` before it is packed, then the installer.
6. Check with `signtool verify /pa` on both files, and on a PC with Smart App Control on.
7. Update this page and the install notes in the README.

## Reporting a problem

If a file claims to be Narai and looks wrong, [open an issue](https://github.com/2nieGarcia/narai/issues/new/choose).

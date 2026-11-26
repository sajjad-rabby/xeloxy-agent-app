# Installer install, upgrade and uninstall tests

These are the tests run against an earlier professional NSIS setup revision
in an isolated staging directory on the E: drive. The live profile was never
used as a test target. That earlier setup was superseded by the final
customer-notice rebuild. This file is retained as historical evidence; it is
not evidence for the final published setup. The final artifact's evidence is
in `docs/FINAL_INSTALLER_TEST_REPORT.md`.

## Test environment

| | |
| --- | --- |
| Setup under test | Earlier NSIS revision; superseded and no longer in the release folder |
| Setup SHA-256 | `47369edfd39bd9bd91f016e9757604c954ef5941e65ff6470b0e2f99dd619c05` |
| Staging program folder | `E:\XELOXY-Rust\installer-staging\install` (removed after QA cleanup) |
| Staging profile folder | `E:\XELOXY-Rust\installer-staging\profile` (removed after QA cleanup) |
| Mode | Unattended, with `/PROFILE=` and `/D=` pointing at the staging folders |

## Results for the superseded revision

| Test | Result | Evidence |
| --- | --- | --- |
| Fresh install | PASS | Exit 0, seven files in the program folder including the manifest, the pointer and the uninstaller |
| Payload integrity | PASS | The build verified all four payload hashes before packing |
| Program folder | PASS | Files landed in the folder passed with `/D=` |
| User data folder | PASS | The pointer named the staging profile |
| Start Menu shortcut | PASS | The XELOXY group held the application and uninstall shortcuts |
| Optional Desktop shortcut | NOT TESTED | The unattended run did not select it |
| Apps & Features entry | PASS | HKCU entry with name, version 0.1.0, publisher Symcora, install location and uninstall string |
| First launch | PASS | The window opened and served the UI |
| Fresh profile is unlocked | PASS | `configured=false`, `locked=false`, `has_password=false` |
| Engine readiness | PASS | `model_ready`, version 2.0.26, all four readiness rungs true |
| Real chat | PASS | A question answered through the Rig engine with the NVIDIA transport in 449 ms |
| Clean shutdown | PASS | A close request left no application process and no engine process |
| Upgrade | PASS | A second install exited 0, replaced the program files and kept a marker file in the profile |
| Uninstall | PASS | Exit 0, no program files left, no Start Menu group, no registry entry |
| Uninstaller self-removal | PASS | No file left in the program folder after the uninstall |
| Profile preservation | PASS | The profile was present after uninstall |
| File hash verification | PASS | All four release hashes matched `checksums.txt` |

## Not tested

- WebView2 already installed was observed, but the missing-runtime path was
  not exercised. The setup reports WebView2 and does not download it.
- Dependency download failure and offline install. The payload is bundled, so
  there is no application download to fail.
- Gumroad key responses. The wizard has no key prompt, by owner approval. The
  verification helper has five unit tests but no live API call.
- Installation path with spaces, and installation on another drive.
- A genuinely non-administrator account. The install ran as the current user.
- A clean Windows machine independent of the developer's E: drive.
- Failed upgrade and rollback. The Rust installer keeps the old files until
  the new ones are copied, but a forced failure was not injected.
- Explicit optional user-data removal. No such option exists in this release.

## Blocked or awaiting the person

- The setup is unsigned. No publicly trusted certificate was available.
- The avatar portrait redistribution rights are unresolved.
- A customer Gumroad purchase and download has not been performed.

## Where the evidence lives

The temporary staging directory was removed after the release QA cleanup.
The source script is `installer/nsis/xeloxy.nsi` and the build script is
`installer/nsis/build.ps1`. The final published setup, its sidecar and the
final isolated-install evidence are recorded in
`docs/FINAL_INSTALLER_TEST_REPORT.md` and
`docs/FINAL_RELEASE_REPORT.md`.

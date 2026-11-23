# Installer security and integrity

This records how the setup protects the person's machine and data, and what
it cannot protect against in this release.

## Payload integrity

The build script copies the four release files into a payload folder and
checks each SHA-256 against `checksums.txt` before NSIS packs them. A mismatch
stops the build. The Rust installer checks the files again when it reads the
payload and refuses a package whose engine is not an OpenCode V2 build. The
install manifest records what was written.

## Least privilege

The setup requests `user` execution level. It writes to the user's own
folders and to HKCU. It does not ask for administrator rights, so there is no
elevation prompt and no chance to write into system directories by accident.
If a future dependency genuinely needs elevation, that step must be explained
and asked for on its own.

## Profile protection

The user data folder is separate from the program folder. The installer
writes a pointer beside the program so the application always opens the
profile it was installed with. An upgrade detects an existing profile and
offers it, so conversations, settings and skills survive. Uninstall removes
program files, shortcuts and registration, and leaves the user data folder
untouched. There is no option to delete user data in this release.

A fresh profile never starts locked. The local password lives in a
machine-wide vault entry, so an unconfigured profile ignores a password left
by another profile. Without that rule a new install could open onto a gate
with no way through it. A regression test covers it.

## Process hygiene

The application stops its engine before it exits, and the supervisor refuses
to start a new engine once it has been stopped. A close request leaves no
application process and no engine process. The setup does not leave a console
window flashing, because the Rust installer is called through the NSIS
execution plugin with its output captured.

## Debugging surface

An ordinary install does not open a debugging port. Port 9222 stays closed
unless the remote debugging argument is supplied deliberately. The setup
never passes development flags, fixture mode or debugging arguments when it
launches the application from the completion page.

## Secrets

No credential is placed in the setup, the application configuration or the
repository. The Gumroad product id is a public identifier. The developer's
GitHub token is used only for private source control and is stored in the
Windows credential manager through Git Credential Manager. The licence helper
reads a key from standard input and never prints it. Provider keys stay in
the Windows credential store.

## What is not protected

The setup is not code signed. Windows SmartScreen will warn on a first
download until reputation builds, and an enterprise policy may block the file
entirely. No SmartScreen reputation or Store signing is claimed. The reasons
and the options are in `docs/WINDOWS_CODE_SIGNING_OPTIONS.md`.

The setup does not verify a digital signature on the engine beyond the
SHA-256 recorded in the release. A future signing pipeline should sign the
engine, the executables and the setup with one publisher identity.

A clean Windows machine with no WebView2 runtime was not tested. That path is
recorded as not implemented, not as working.

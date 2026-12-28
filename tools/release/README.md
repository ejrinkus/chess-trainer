# Releases

`.github/workflows/ci.yml` tests and builds every commit on a pull request. When the pull request
is merged, it does the same on `main`, tags the commit `v<version>`, and publishes a release.

**Every pull request has to raise `version` in the top-level `Cargo.toml`.** That's the only place
to change it; run any `cargo` command afterwards to update `Cargo.lock`, and commit both.

If a release run fails because of a passing problem, such as a failed download, re-run it from the
Actions page. The tag is only created at the end, once everything has been built.

## Files

`tools/release/build.sh <platform>` builds one file into `target/dist`, the same way as CI.

| File | Contents |
| --- | --- |
| `linux-x86_64.tar.gz`, `windows-x86_64.zip`, `macos-universal.tar.gz` | The program, `settings.toml`, `scenarios/` and the license |
| `android.apk` | The app, for ARM and x86-64 devices |
| `ios-unsigned.ipa` | The app, which has to be signed before it can be installed |

A desktop copy with a `settings.toml` next to it is portable: it reads and saves its settings
there, and loads `scenarios/` from there. The scenarios are also built into the program, so it
works without either.

Phones don't allow this, since an installed app can't be changed. The scenarios are built in, and
the settings are saved in the app's private storage. The Android and iOS projects in
`src-tauri/gen` are generated for each build and aren't committed.

## Android signing key

Android only installs an update that's signed with the same key as the version before it, so
releases need one permanent key. Without it, the release fails before anything is published.
Pull requests use a throwaway key instead.

To create the key, choose a password and run this in Bash, outside the repository:

```sh
openssl req -x509 -newkey rsa:4096 -sha256 -days 10000 -subj "/CN=Chess Trainer" \
  -keyout key.pem -out cert.pem
openssl pkcs12 -export -inkey key.pem -in cert.pem -name chess-trainer -out chess-trainer.p12
base64 -w0 chess-trainer.p12 | gh secret set ANDROID_KEYSTORE_BASE64 -R ejrinkus/chess-trainer
gh secret set ANDROID_KEYSTORE_PASSWORD -R ejrinkus/chess-trainer   # the export password
```

Keep `chess-trainer.p12` and its password somewhere safe. GitHub can't show them again, and if
they're lost, people have to uninstall the app before they can install a newer version.

# Release signing

The release pipeline reads its keys from **GitHub secrets** (repository → Settings → Secrets and variables → Actions → *New repository secret*). Never commit keys to the repository.

## Android (required for stable releases)

Create an upload key once and **store it safely** (password manager plus an offline copy). If it is lost, existing installations can no longer receive updates.

```sh
keytool -genkeypair -v -keystore mentalibra-release.jks -storetype PKCS12 \
  -keyalg RSA -keysize 4096 -validity 10000 -alias mentalibra
```

| Secret | Content |
| --- | --- |
| `ANDROID_KEYSTORE` | The keystore as Base64: `base64 -w0 mentalibra-release.jks` (Windows PowerShell: `[Convert]::ToBase64String([IO.File]::ReadAllBytes("mentalibra-release.jks"))`) |
| `ANDROID_KEYSTORE_PASSWORD` | Keystore password (for PKCS12 also the key password) |
| `ANDROID_KEY_ALIAS` | `mentalibra` |

Without these secrets a stable release fails.

### Nightly test key

Nightly APKs never use the release key. They are signed with the public test key `.github/android/nightly-test-key.p12` (alias `nightly-test`, password `mentalibra-nightly`, SHA-256 certificate fingerprint `5A:27:08:9C:2C:08:8D:72:7A:34:49:66:16:ED:C6:7B:B3:11:A2:E1:DF:B5:97:D8:57:7C:ED:68:B7:CA:20:83`) and install as the separate app *Mentalibra Nightly* (`org.mentalibra.app.nightly`). The key is not a secret, so a nightly is for testing only and never for real family data. See [ADR 0008](adr/0008-nightly-android-test-key.md).

## Windows (optional)

Without a certificate the installer is built unsigned, and Windows SmartScreen warns on first launch. With an Authenticode certificate (for example free for open source projects via the SignPath Foundation, or your own code signing certificate as `.pfx`):

| Secret | Content |
| --- | --- |
| `WINDOWS_CERTIFICATE` | The `.pfx` file as Base64 |
| `WINDOWS_CERTIFICATE_PASSWORD` | Password of the `.pfx` file |

## Updates (required for the app to update itself)

The app installs a new version only if the project has signed it ([ADR 0021](adr/0021-the-app-updates-itself.md)). Create the key once, with a password, and **store both safely** (password manager plus an offline copy). Whoever loses them cuts off every installed app from updates: each has to be installed by hand once more. Whoever has both can hand an update to every device.

```sh
npx --yes "@tauri-apps/cli@2" signer generate -w "$HOME/mentalibra-keys/update.key"
```

The command asks for the password and writes `update.key` (secret) and `update.key.pub` (public) into a folder outside the repository. It works in PowerShell too; if that refuses to run scripts, use `npx.cmd`.

1. Under Settings → Environments create the environment `release`. Under *Deployment branches and tags* choose *Selected branches and tags* and add the branch `main` and the tag `v*`. Then no other branch can read the key.
2. In this environment add the two secrets:

   | Secret | Content |
   | --- | --- |
   | `UPDATE_SIGNING_KEY` | The whole content of `update.key` |
   | `UPDATE_SIGNING_KEY_PASSWORD` | Its password |

3. Under Settings → Secrets and variables → Actions → *Variables* add the repository variable `UPDATE_PUBLIC_KEY` with the whole content of `update.key.pub`. It is built into the app.
4. Delete the key file from the computer once it is stored safely.

Without the variable, releases still appear, but the apps in them do not update themselves. With it, a release fails if it cannot be signed or if the signature does not belong to this key.

## Verifying downloads

Every release contains `SHA256SUMS.txt`. For a public repository the build provenance can be verified as well:

```sh
gh attestation verify Mentalibra_0.1.0_android.apk --repo mentalibra/mentalibra
```

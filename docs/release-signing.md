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

Without these secrets the nightly ships no APK and a stable release fails.

## Windows (optional)

Without a certificate the installer is built unsigned, and Windows SmartScreen warns on first launch. With an Authenticode certificate (for example free for open source projects via the SignPath Foundation, or your own code signing certificate as `.pfx`):

| Secret | Content |
| --- | --- |
| `WINDOWS_CERTIFICATE` | The `.pfx` file as Base64 |
| `WINDOWS_CERTIFICATE_PASSWORD` | Password of the `.pfx` file |

## Verifying downloads

Every release contains `SHA256SUMS.txt`. For a public repository the build provenance can be verified as well:

```sh
gh attestation verify Mentalibra_0.1.0_android.apk --repo mentalibra/mentalibra
```

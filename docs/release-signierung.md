# Release-Signierung

Die Release-Pipeline liest die Schlüssel aus **GitHub-Secrets** (Repo → Settings → Secrets and variables → Actions → *New repository secret*). Schlüssel nie ins Repo einchecken.

## Android (Pflicht für Stable)

Einmalig einen Upload-Schlüssel erzeugen und **sicher aufbewahren** (Passwortmanager + Offline-Kopie). Geht er verloren, können bestehende Installationen keine Updates mehr bekommen.

```sh
keytool -genkeypair -v -keystore mentalibra-release.jks -storetype PKCS12 \
  -keyalg RSA -keysize 4096 -validity 10000 -alias mentalibra
```

| Secret | Inhalt |
| --- | --- |
| `ANDROID_KEYSTORE` | Keystore als Base64: `base64 -w0 mentalibra-release.jks` (Windows PowerShell: `[Convert]::ToBase64String([IO.File]::ReadAllBytes("mentalibra-release.jks"))`) |
| `ANDROID_KEYSTORE_PASSWORD` | Passwort des Keystores (bei PKCS12 zugleich Schlüsselpasswort) |
| `ANDROID_KEY_ALIAS` | `mentalibra` |

Ohne diese Secrets baut die Nightly kein APK, ein Stable-Release bricht ab.

## Windows (optional)

Ohne Zertifikat wird der Installer unsigniert gebaut; Windows SmartScreen warnt dann beim ersten Start. Für ein Authenticode-Zertifikat (z. B. kostenlos für Open-Source-Projekte über die SignPath Foundation, oder ein eigenes Code-Signing-Zertifikat als `.pfx`):

| Secret | Inhalt |
| --- | --- |
| `WINDOWS_CERTIFICATE` | `.pfx`-Datei als Base64 |
| `WINDOWS_CERTIFICATE_PASSWORD` | Passwort der `.pfx`-Datei |

## Echtheit prüfen

Jedes Release enthält `SHA256SUMS.txt`. Bei öffentlichem Repo kann die Herkunft zusätzlich geprüft werden:

```sh
gh attestation verify Mentalibra_0.1.0_android.apk --repo mentalibra/mentalibra
```

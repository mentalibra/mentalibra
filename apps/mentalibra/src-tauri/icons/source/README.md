# App icon sources

The Mentalibra app icon (same artwork as the organization icon and the website favicon).

- `app-icon.svg`: full icon, used for Windows, macOS, Linux and legacy Android launcher icons.
- `app-icon-fg.svg` / `app-icon-bg.svg`: Android adaptive icon layers. The foreground has extra
  padding so the artwork stays inside the 66 dp safe zone under every launcher mask.
- `icon-manifest.json`: input for the Tauri icon generator.

Regenerate all icons (from `apps/mentalibra`):

```sh
pnpm tauri icon src-tauri/icons/source/icon-manifest.json
rm -rf src-tauri/icons/ios   # no iOS target
```

This writes `src-tauri/icons/*` and the launcher icons in `src-tauri/gen/android/app/src/main/res/`.

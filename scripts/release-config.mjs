// Writes an extra Tauri config for release builds.
// Merged over tauri.conf.json with `tauri build --config <file>`.
//
// Environment variables:
//   MENTALIBRA_VERSION        version of the build (e.g. 0.2.0 or 0.2.0-nightly.20261210.1)
//   WINDOWS_CERT_THUMBPRINT   optional: thumbprint of the code signing certificate
//
// Usage: node scripts/release-config.mjs <output-file>

import { writeFileSync } from "node:fs";

const out = process.argv[2];
if (!out) {
  console.error("Usage: node scripts/release-config.mjs <output-file>");
  process.exit(1);
}

const version = process.env.MENTALIBRA_VERSION;
if (!version || !/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version)) {
  console.error(`Invalid or missing MENTALIBRA_VERSION: "${version ?? ""}"`);
  process.exit(1);
}

const config = { version, bundle: {} };

const thumbprint = process.env.WINDOWS_CERT_THUMBPRINT;
if (thumbprint) {
  config.bundle.windows = {
    certificateThumbprint: thumbprint,
    digestAlgorithm: "sha256",
    timestampUrl: "http://timestamp.digicert.com",
  };
}

writeFileSync(out, JSON.stringify(config, null, 2));
console.log(`Release config written to ${out}`);
console.log(JSON.stringify(config, null, 2));

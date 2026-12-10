// Schreibt eine Tauri-Zusatzkonfiguration für Release-Builds.
// Wird mit `tauri build --config <datei>` über tauri.conf.json gelegt.
//
// Umgebungsvariablen:
//   MENTALIBRA_VERSION          Version des Builds (z. B. 0.2.0 oder 0.2.0-nightly.20261210)
//   WINDOWS_CERT_THUMBPRINT     optional: Fingerabdruck des Code-Signing-Zertifikats
//
// Aufruf: node scripts/release-config.mjs <ausgabedatei>

import { writeFileSync } from "node:fs";

const out = process.argv[2];
if (!out) {
  console.error("Aufruf: node scripts/release-config.mjs <ausgabedatei>");
  process.exit(1);
}

const version = process.env.MENTALIBRA_VERSION;
if (!version || !/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version)) {
  console.error(`Ungültige oder fehlende MENTALIBRA_VERSION: "${version ?? ""}"`);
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
console.log(`Release-Konfiguration geschrieben: ${out}`);
console.log(JSON.stringify(config, null, 2));

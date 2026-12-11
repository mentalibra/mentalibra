// Fails if the Android app pulls in proprietary Google services.
//
// Mentalibra must run on phones without Google Play Services (GrapheneOS,
// LineageOS, /e/OS) and be publishable on F-Droid, see ADR 0007.
//
// Usage:
//   node scripts/check-no-google-services.mjs deps <gradle-dependencies.txt>
//   node scripts/check-no-google-services.mjs apk <app.apk> [more.apk ...]
//
// `deps` reads the output of `./gradlew :app:dependencies`; `apk` lists the
// classes in the APK's dex files (via `unzip`) so that libraries that slipped
// in some other way are caught too.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

/** Maven groups that are proprietary or need Google Play Services. */
export const bannedGroups = [
  "com.google.android.gms", // Play Services (maps, location, auth, …)
  "com.google.firebase", // Firebase incl. FCM push
  "com.google.mlkit", // ML Kit (barcode, OCR, …)
  "com.google.android.play", // Play Core, in-app updates and reviews
  "com.google.android.datatransport", // Firebase telemetry transport
  "com.android.billingclient", // Play Billing
  "com.android.installreferrer", // Play install referrer
];

/** Returns every banned group that `text` mentions (Maven or dex notation). */
export function findBanned(text) {
  const found = new Set();
  for (const group of bannedGroups) {
    const maven = new RegExp(`(^|[^\\w.])${group.replaceAll(".", "\\.")}[.:]`, "m");
    const dex = `L${group.replaceAll(".", "/")}/`;
    if (maven.test(text) || text.includes(dex)) {
      found.add(group);
    }
  }
  return [...found];
}

function dexText(apk) {
  // `unzip -p` concatenates all dex files; class descriptors are plain ASCII.
  return execFileSync("unzip", ["-p", apk, "classes*.dex"], {
    maxBuffer: 1024 * 1024 * 1024,
  }).toString("latin1");
}

function main([mode, ...files]) {
  if (!["deps", "apk"].includes(mode) || files.length === 0) {
    console.error("Usage: check-no-google-services.mjs deps <file> | apk <apk> [...]");
    return 2;
  }
  let failed = false;
  for (const file of files) {
    const text = mode === "deps" ? readFileSync(file, "utf8") : dexText(file);
    const banned = findBanned(text);
    if (banned.length > 0) {
      console.error(`${file}: uses Google services: ${banned.join(", ")}`);
      failed = true;
    } else {
      console.log(`${file}: no Google services found`);
    }
  }
  return failed ? 1 : 0;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  process.exit(main(process.argv.slice(2)));
}

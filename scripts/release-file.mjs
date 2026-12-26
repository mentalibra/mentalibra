// Writes the file that tells the app about a new version (ADR 0021), and
// checks its signature. The app reads it in crates/update.
//
// Usage: node scripts/release-file.mjs create <folder with the packages> <output-file>
//        node scripts/release-file.mjs seal <that file> <its signature> <output-file>
//
// Environment variables:
//   MENTALIBRA_VERSION    version of the build
//   MENTALIBRA_CHANNEL    nightly or stable
//   WINDOWS_SHA256        what the jobs have built. Whatever lies in the
//   ANDROID_SHA256        release has to be the same.
//   MENTALIBRA_UPDATE_KEY for "seal": the public key that the app was built with

import { createHash, createPublicKey, verify } from "node:crypto";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const channels = { nightly: "Nightly", stable: "Stable" };
const endings = { Windows: ".exe", Android: ".apk" };

/** Throws if anything differs from what was built. */
export function createRelease({ version, channel, files, built }) {
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version ?? "")) {
    throw new Error(`Invalid version: "${version ?? ""}"`);
  }
  if (!Object.hasOwn(channels, channel)) {
    throw new Error(`Invalid channel: "${channel ?? ""}"`);
  }
  const packages = Object.entries(endings).map(([platform, ending]) => {
    const file = files.find(({ name }) => name.endsWith(ending));
    if (!file || !built[platform] || file.sha256 !== built[platform]) {
      throw new Error(`The package for ${platform} is not the one that was built.`);
    }
    if (!/^[0-9A-Za-z][0-9A-Za-z._-]*$/.test(file.name)) {
      throw new Error(`Invalid file name: "${file.name}"`);
    }
    return {
      platform,
      file_name: file.name,
      size: file.size,
      sha256: file.sha256,
    };
  });
  const extra = files.find(({ name }) => !packages.some((known) => known.file_name === name));
  if (extra) throw new Error(`Nobody has built ${extra.name}.`);
  return { version, channel: channels[channel], packages };
}

/** One file, so that nobody ever gets the parts of two releases. */
export function sealRelease(content, signature, publicKey) {
  if (!checkSignature(content, signature, publicKey)) {
    throw new Error("The signature does not belong to the public key of the app.");
  }
  return { content, signature };
}

/** Both are Base64 around the text of minisign, like Tauri writes them. */
export function checkSignature(content, signature, publicKey) {
  try {
    const [, signatureLine] = decode(signature).toString().split("\n");
    const [, keyLine] = decode(publicKey).toString().split("\n");
    const signed = decode(signatureLine);
    const key = decode(keyLine);
    // "ED" is the kind that signs a digest. The number of the key follows.
    if (signed.subarray(0, 2).toString() !== "ED") return false;
    if (!signed.subarray(2, 10).equals(key.subarray(2, 10))) return false;
    const digest = createHash("blake2b512").update(content).digest();
    return verify(null, digest, ed25519Key(key.subarray(10)), signed.subarray(10));
  } catch {
    return false;
  }
}

const decode = (text) => Buffer.from(text, "base64");

const ed25519Key = (bytes) =>
  createPublicKey({
    key: { kty: "OKP", crv: "Ed25519", x: bytes.toString("base64url") },
    format: "jwk",
  });

function describeFile(folder, name) {
  const content = readFileSync(join(folder, name));
  const sha256 = createHash("sha256").update(content).digest("hex");
  return { name, size: content.length, sha256 };
}

function run([command, from, to, sealed]) {
  const { env } = process;
  if (command === "create" && from && to) {
    const release = createRelease({
      version: env.MENTALIBRA_VERSION,
      channel: env.MENTALIBRA_CHANNEL,
      files: readdirSync(from).map((name) => describeFile(from, name)),
      built: { Windows: env.WINDOWS_SHA256, Android: env.ANDROID_SHA256 },
    });
    writeFileSync(to, `${JSON.stringify(release, null, 2)}\n`);
    console.log(JSON.stringify(release, null, 2));
  } else if (command === "seal" && from && to && sealed) {
    const [content, signature] = [from, to].map((file) => readFileSync(file, "utf8"));
    const release = sealRelease(content, signature, env.MENTALIBRA_UPDATE_KEY ?? "");
    writeFileSync(sealed, `${JSON.stringify(release)}\n`);
    console.log("The app will accept this signature.");
  } else {
    throw new Error("Usage: see the top of release-file.mjs");
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    run(process.argv.slice(2));
  } catch (error) {
    console.error(`::error::${error.message}`);
    process.exit(1);
  }
}

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { checkSignature, createRelease, sealRelease } from "./release-file.mjs";

const windows = "a".repeat(64);
const android = "b".repeat(64);
const files = [
  { name: "Mentalibra_nightly_android_arm64.apk", size: 5, sha256: android },
  { name: "Mentalibra_nightly_windows_x64_setup.exe", size: 7, sha256: windows },
];
const input = {
  version: "0.1.0-nightly.20261227.43",
  channel: "nightly",
  files,
  built: { Windows: windows, Android: android },
};

test("describes what was built", () => {
  assert.deepEqual(createRelease(input), {
    version: "0.1.0-nightly.20261227.43",
    channel: "Nightly",
    packages: [
      {
        platform: "Windows",
        file_name: "Mentalibra_nightly_windows_x64_setup.exe",
        size: 7,
        sha256: windows,
      },
      {
        platform: "Android",
        file_name: "Mentalibra_nightly_android_arm64.apk",
        size: 5,
        sha256: android,
      },
    ],
  });
  assert.equal(createRelease({ ...input, channel: "stable" }).channel, "Stable");
});

test("signs nothing that was swapped after the build", () => {
  const swapped = [{ ...files[0], sha256: "c".repeat(64) }, files[1]];
  assert.throws(() => createRelease({ ...input, files: swapped }), /Android/);
});

test("signs nothing that was added after the build", () => {
  const added = [...files, { name: "extra.exe", size: 1, sha256: "d".repeat(64) }];
  assert.throws(() => createRelease({ ...input, files: added }), /extra\.exe/);
});

test("needs a package for every platform", () => {
  assert.throws(() => createRelease({ ...input, files: [files[0]] }), /Windows/);
  for (const built of [{ Windows: windows, Android: "" }, { Windows: windows }]) {
    assert.throws(() => createRelease({ ...input, built }), /Android/);
  }
});

test("refuses what the app would refuse", () => {
  const renamed = [{ ...files[0], name: "../x.apk" }, files[1]];
  assert.throws(() => createRelease({ ...input, files: renamed }), /name/);
  assert.throws(() => createRelease({ ...input, channel: "beta" }), /channel/);
  assert.throws(() => createRelease({ ...input, version: "newest" }), /version/);
});

// The Rust tests read the same files, so both sides agree on the format.
const folder = new URL("../crates/update/tests/signed-release/", import.meta.url);
const read = (name) => readFileSync(new URL(name, folder), "utf8");
const sealed = JSON.parse(read("update.json"));

test("accepts the signature of the Tauri command line", () => {
  const { content, signature } = sealed;
  assert.equal(checkSignature(content, signature, read("key.pub")), true);
  assert.deepEqual(sealRelease(content, signature, read("key.pub")), sealed);
});

test("refuses another content, signature or key", () => {
  const { content, signature } = sealed;
  const key = read("key.pub");
  assert.throws(() => sealRelease(`${content} `, signature, key), /signature/);
  assert.equal(checkSignature(`${content} `, signature, key), false);
  assert.equal(checkSignature(content, "", key), false);
  assert.equal(checkSignature(content, signature, ""), false);
  const lines = Buffer.from(key, "base64").toString().split("\n");
  const bytes = Buffer.from(lines[1], "base64");
  bytes[20] ^= 1;
  lines[1] = bytes.toString("base64");
  const other = Buffer.from(lines.join("\n")).toString("base64");
  assert.equal(checkSignature(content, signature, other), false);
});

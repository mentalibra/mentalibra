// Run with: node --test scripts/*.test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";

import { bannedGroups, findBanned } from "./check-no-google-services.mjs";

test("accepts the free AndroidX and Material libraries", () => {
  const deps = `
+--- androidx.appcompat:appcompat:1.7.1
+--- com.google.android.material:material:1.12.0
\\--- com.fasterxml.jackson.core:jackson-databind:2.15.3`;
  assert.deepEqual(findBanned(deps), []);
});

test("finds Play Services in Gradle output", () => {
  const deps = "|    +--- com.google.android.gms:play-services-base:18.5.0";
  assert.deepEqual(findBanned(deps), ["com.google.android.gms"]);
});

test("finds Firebase and ML Kit at once", () => {
  const deps = `
+--- com.google.firebase:firebase-messaging:24.1.0
+--- com.google.mlkit:barcode-scanning:17.3.0`;
  assert.deepEqual(findBanned(deps).sort(), ["com.google.firebase", "com.google.mlkit"]);
});

test("finds classes in dex notation", () => {
  const dex = "\u0000Lcom/google/android/gms/common/GoogleApiAvailability;\u0000";
  assert.deepEqual(findBanned(dex), ["com.google.android.gms"]);
});

test("does not mistake a longer name for a banned group", () => {
  assert.deepEqual(findBanned("org.example:com.google.firebasex-tools:1.0"), []);
  assert.deepEqual(findBanned("Lcom/google/firebasex/Thing;"), []);
});

test("every banned group is detected", () => {
  for (const group of bannedGroups) {
    assert.deepEqual(findBanned(`+--- ${group}:artifact:1.0`), [group], group);
  }
});

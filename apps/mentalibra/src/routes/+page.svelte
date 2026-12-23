<script lang="ts">
  import { current } from "#lib/household/current-page.svelte.ts";
  import { pageAfterStart, startApp } from "#lib/household/setup.ts";
  import { joinRequest } from "#lib/household/join-request.svelte.ts";
  import JoinPage from "#lib/household/JoinPage.svelte";
  import { onJoinRequest } from "#lib/household/pairing.ts";
  import PairingPage from "#lib/household/PairingPage.svelte";
  import PrivatePage from "#lib/household/PrivatePage.svelte";
  import { lockPrivate } from "#lib/household/private-area.svelte.ts";
  import { createAutoLock } from "#lib/household/private.ts";
  import RecoverySheetPage from "#lib/household/RecoverySheetPage.svelte";
  import RestorePage from "#lib/household/RestorePage.svelte";
  import SetupPage from "#lib/household/SetupPage.svelte";
  import StorageProblemPage from "#lib/household/StorageProblemPage.svelte";
  import { onSynced, pageAfterSync } from "#lib/household/sync.ts";
  import TodayPage from "#lib/household/TodayPage.svelte";
  import UnlockPage from "#lib/household/UnlockPage.svelte";

  const page = $derived(current.page);

  // The private area locks after idle minutes and whenever the app is left.
  $effect(() => {
    const autoLock = createAutoLock(lockPrivate, {
      setTimeout: (run, millis) => window.setTimeout(run, millis),
      clearTimeout: (id) => window.clearTimeout(id),
    });
    const onVisibility = () => {
      if (document.visibilityState === "hidden") autoLock.hidden();
    };
    const events = ["pointerdown", "keydown"] as const;
    for (const name of events) window.addEventListener(name, autoLock.activity);
    document.addEventListener("visibilitychange", onVisibility);
    autoLock.activity();
    return () => {
      for (const name of events) {
        window.removeEventListener(name, autoLock.activity);
      }
      document.removeEventListener("visibilitychange", onVisibility);
    };
  });

  // Whoever invited may have moved on to another page: lead them back.
  $effect(() => {
    const listening = onJoinRequest((request) => {
      joinRequest.waiting = request;
      if ("household" in current.page) {
        current.page = { name: "pairing", household: current.page.household };
      }
    });
    return () => void listening.then((stop) => stop());
  });

  // Another device brought changes, or this one fetched them.
  $effect(() => {
    const listening = onSynced((household) => {
      current.page = pageAfterSync(current.page, household);
    });
    return () => void listening.then((stop) => stop());
  });

  $effect(() => {
    if (page.name === "starting") {
      startApp().then((outcome) => (current.page = pageAfterStart(outcome)));
    } else {
      // Marker for the Android smoke test in CI (scripts/android-smoke-test.sh).
      console.info("mentalibra:start-screen-rendered");
    }
  });
</script>

{#if page.name === "setup"}
  <SetupPage />
{:else if page.name === "join"}
  <JoinPage />
{:else if page.name === "restore"}
  <RestorePage />
{:else if page.name === "unlock"}
  <UnlockPage />
{:else if page.name === "storageProblem"}
  <StorageProblemPage problem={page.problem} />
{:else if page.name === "recoverySheet"}
  <RecoverySheetPage household={page.household} />
{:else if page.name === "today"}
  <TodayPage household={page.household} />
{:else if page.name === "private"}
  <PrivatePage household={page.household} />
{:else if page.name === "pairing"}
  <PairingPage household={page.household} />
{/if}

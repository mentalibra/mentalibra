<script lang="ts">
  import { current } from "#lib/household/current-page.svelte.ts";
  import { pageAfterStart, startApp } from "#lib/household/setup.ts";
  import PairingPage from "#lib/household/PairingPage.svelte";
  import PrivatePage from "#lib/household/PrivatePage.svelte";
  import { lockPrivate } from "#lib/household/private-area.svelte.ts";
  import { createAutoLock } from "#lib/household/private.ts";
  import RecoverySheetPage from "#lib/household/RecoverySheetPage.svelte";
  import SetupPage from "#lib/household/SetupPage.svelte";
  import StorageProblemPage from "#lib/household/StorageProblemPage.svelte";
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

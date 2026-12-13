<script lang="ts">
  import { current } from "#lib/household/current-page.svelte.ts";
  import { pageAfterStart, startApp } from "#lib/household/setup.ts";
  import RecoverySheetPage from "#lib/household/RecoverySheetPage.svelte";
  import SetupPage from "#lib/household/SetupPage.svelte";
  import StorageProblemPage from "#lib/household/StorageProblemPage.svelte";
  import TodayPage from "#lib/household/TodayPage.svelte";
  import UnlockPage from "#lib/household/UnlockPage.svelte";

  const page = $derived(current.page);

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
{/if}

<script lang="ts">
  import { current } from "#lib/setup/current-page.svelte.ts";
  import { pageAfterStart, startApp } from "#lib/setup/setup.ts";
  import SetupPage from "#lib/setup/SetupPage.svelte";
  import StorageProblemPage from "#lib/setup/StorageProblemPage.svelte";
  import TodayPage from "#lib/setup/TodayPage.svelte";
  import UnlockPage from "#lib/setup/UnlockPage.svelte";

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
{:else if page.name === "today"}
  <TodayPage household={page.household} sheetMissing={page.sheetMissing} />
{/if}

<script lang="ts">
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t } from "#lib/i18n.ts";
  import { dismissBackupNotice, showBackupStatus } from "./backup.ts";

  type Props = { household: HouseholdSummary; onopen: () => void };

  let { household, onopen }: Props = $props();

  const locale = pickLocale(navigator.language);
  let isDue = $state(false);

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    showBackupStatus()
      .then((status) => (isDue = status.is_notice_due))
      .catch(() => (isDue = false));
  });

  const dismiss = () =>
    dismissBackupNotice()
      .then(() => (isDue = false))
      .catch(() => {});
</script>

{#if isDue}
  <section role="status">
    <p>{t(locale, "backupNotice")}</p>
    <button onclick={onopen}>{t(locale, "backupTitle")}</button>
    <button class="quiet" onclick={dismiss}>{t(locale, "later")}</button>
  </section>
{/if}

<script lang="ts">
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import PrivatePinForm from "#lib/household/PrivatePinForm.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import {
    closeBackup,
    momentText,
    problemAfterRecovery,
    recoverPrivateEntries,
    type BackupPreview,
  } from "./backup.ts";
  import OpenBackupForm from "./OpenBackupForm.svelte";
  import PrivatePartForm from "./PrivatePartForm.svelte";

  type Props = { onrecovered: (count: number) => void; oncancel: () => void };

  let { onrecovered, oncancel }: Props = $props();

  const locale = pickLocale(navigator.language);
  let preview = $state.raw<BackupPreview | null>(null);
  let isPartOpen = $state(false);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  function show(opened: BackupPreview) {
    preview = opened;
    isPartOpen = false;
    problem = null;
  }

  // Whoever leaves this page is done with the opened backup.
  $effect(() => () => void closeBackup());

  async function recover() {
    if (busy) return;
    busy = true;
    try {
      const outcome = await recoverPrivateEntries();
      if (outcome.kind === "Recovered") {
        onrecovered(outcome.value);
        return;
      }
      if (outcome.kind === "Locked") privateArea.open = false;
      // Without a backup it starts again with the file.
      if (outcome.kind === "Outdated") preview = null;
      // The form for the PIN says that already.
      problem =
        outcome.kind === "Locked" ? null : problemAfterRecovery(outcome);
    } catch {
      problem = "recoverPrivateFailed";
    } finally {
      busy = false;
    }
  }
</script>

{#if problem}
  <p role="alert">
    {t(locale, problem).replaceAll(
      "{name}",
      () => preview?.saved_by_member ?? "",
    )}
  </p>
{/if}
{#if !preview}
  <p>{t(locale, "recoverPrivateIntro")}</p>
  <OpenBackupForm onopened={show} {oncancel} />
{:else}
  <p>
    {t(locale, "recoverPrivateDate").replace("{moment}", () =>
      preview ? momentText(locale, preview.saved_at) : "",
    )}
  </p>
  {#if !preview.has_private_part}
    <p role="alert">{t(locale, "recoverPrivateMissing")}</p>
  {:else if !isPartOpen}
    <PrivatePartForm
      memberId={preview.saved_by_member_id}
      intro="recoverPrivateSheet"
      onopened={() => {
        isPartOpen = true;
        problem = null;
        if (privateArea.open) void recover();
      }}
    />
  {:else if !privateArea.open}
    <p>{t(locale, "recoverPrivateLocked")}</p>
    <PrivatePinForm onopen={recover} />
  {:else}
    <button disabled={busy} onclick={recover}>
      {t(locale, "recoverPrivateNow")}
    </button>
  {/if}
  <button class="quiet" disabled={busy} onclick={oncancel}>
    {t(locale, "back")}
  </button>
{/if}

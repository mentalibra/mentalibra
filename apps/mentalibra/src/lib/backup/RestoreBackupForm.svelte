<script lang="ts">
  import { current } from "#lib/household/current-page.svelte.ts";
  import Field from "#lib/household/Field.svelte";
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import type { InputProblem } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import {
    closeBackup,
    restoreHousehold,
    type BackupPreview,
  } from "./backup.ts";
  import BackupPreviewView from "./BackupPreviewView.svelte";
  import OpenBackupForm from "./OpenBackupForm.svelte";
  import PrivatePartForm from "./PrivatePartForm.svelte";

  let { oncancel }: { oncancel: () => void } = $props();

  const locale = pickLocale(navigator.language);
  let preview = $state.raw<BackupPreview | null>(null);
  let memberId = $state<string | null>(null);
  let hasPrivateArea = $state(false);
  let deviceName = $state("");
  let pin = $state("");
  let repeatedPin = $state("");
  let problems = $state<InputProblem[]>([]);
  let pinsDiffer = $state(false);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  function show(opened: BackupPreview) {
    preview = opened;
    memberId = null;
    hasPrivateArea = false;
    problem = null;
  }

  async function goBack() {
    preview = null;
    await closeBackup();
  }

  async function restore(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    problem = memberId === null ? "backupWhoMissing" : null;
    // A mistyped PIN would lock the household for good.
    pinsDiffer = pin !== repeatedPin;
    if (memberId === null || pinsDiffer) return;
    busy = true;
    try {
      const outcome = await restoreHousehold(
        { former_member_id: memberId, device_name: deviceName },
        pin,
      );
      problems = outcome.kind === "Invalid" ? outcome.value : [];
      if (outcome.kind === "Restored") {
        privateArea.open = true;
        // The former sheet does not belong to the new household.
        current.page = { name: "recoverySheet", household: outcome.value };
      } else if (outcome.kind === "Outdated") {
        preview = null;
        problem = "backupOutdated";
      }
    } catch {
      problem = "householdNotSaved";
    } finally {
      busy = false;
    }
  }
</script>

{#if !preview}
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
  <p>{t(locale, "restoreBackupIntro")}</p>
  <OpenBackupForm onopened={show} {oncancel} />
{:else}
  <BackupPreviewView {preview} />
  <fieldset>
    <legend>{t(locale, "backupWho")}</legend>
    {#each preview.members as member (member.member_id)}
      <label>
        <input
          type="radio"
          name="member"
          value={member.member_id}
          bind:group={memberId}
        />
        {member.name}
      </label>
    {/each}
  </fieldset>
  {#if memberId !== null}
    {#if !preview.has_private_part || memberId !== preview.saved_by_member_id}
      <p>{t(locale, "privatePartMissing")}</p>
    {:else if hasPrivateArea}
      <p role="status">{t(locale, "privatePartOpened")}</p>
    {:else}
      <PrivatePartForm {memberId} onopened={() => (hasPrivateArea = true)} />
    {/if}
  {/if}
  <form onsubmit={restore} novalidate>
    <p>{t(locale, "backupOthersJoinAgain")}</p>
    <Field
      label={t(locale, "deviceName")}
      problem={problems.includes("DeviceNameMissing")
        ? t(locale, "nameMissing")
        : undefined}
      bind:value={deviceName}
      autocomplete="off"
    />
    <Field
      label={t(locale, "newPin")}
      problem={problems.includes("PinTooShort")
        ? t(locale, "pinTooShort")
        : undefined}
      bind:value={pin}
      type="password"
      inputmode="numeric"
      autocomplete="off"
    />
    <Field
      label={t(locale, "repeatPin")}
      problem={pinsDiffer ? t(locale, "pinsDiffer") : undefined}
      bind:value={repeatedPin}
      type="password"
      inputmode="numeric"
      autocomplete="off"
    />
    {#if problem}
      <p role="alert">{t(locale, problem)}</p>
    {/if}
    <button disabled={busy}>{t(locale, "restore")}</button>
    <button type="button" class="quiet" disabled={busy} onclick={goBack}>
      {t(locale, "back")}
    </button>
  </form>
{/if}

<style>
  fieldset {
    margin: 1.25rem 0 0;
    padding: 0;
    border: 0;
  }

  legend {
    padding: 0;
    font-weight: 600;
  }

  label {
    display: block;
    padding: 0.5rem 0;
  }
</style>

<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import Field from "./Field.svelte";
  import InvitationView from "./InvitationView.svelte";
  import { joinRequest } from "./join-request.svelte.ts";
  import JoinRequestView from "./JoinRequestView.svelte";
  import PageFrame from "./PageFrame.svelte";
  import {
    inviteOwnDevice,
    invitePerson,
    removeDevice,
    showDevices,
    type DeviceSummary,
    type Invitation,
  } from "./pairing.ts";
  import type { HouseholdSummary } from "./setup.ts";

  let { household }: { household: HouseholdSummary } = $props();

  const locale = pickLocale(navigator.language);
  let devices = $state<DeviceSummary[]>([]);
  let invitation = $state<Invitation | null>(null);
  let personName = $state("");
  let notice = $state<MessageKey | null>(null);
  let busy = $state(false);
  let removalTarget = $state<string | null>(null);
  let needsRecoveryCode = $state(false);
  let recoveryLines = $state(["", "", "", "", ""]);

  function cancelRemoval() {
    removalTarget = null;
    needsRecoveryCode = false;
    recoveryLines = ["", "", "", "", ""];
    notice = null;
  }

  async function invite(create: () => Promise<Invitation>) {
    if (busy) return;
    busy = true;
    notice = null;
    try {
      invitation = await create();
      // A request for an earlier invitation ends with it.
      joinRequest.waiting = null;
    } finally {
      busy = false;
    }
  }

  async function confirmRemoval(deviceId: string) {
    if (busy) return;
    busy = true;
    notice = null;
    try {
      const outcome = await removeDevice(
        deviceId,
        needsRecoveryCode ? [...recoveryLines] : null,
      );
      if (outcome.kind === "Removed") {
        devices = outcome.value;
        cancelRemoval();
        notice = "deviceRemoved";
      } else {
        needsRecoveryCode = true;
        if (outcome.kind === "WrongRecoveryCode") notice = "wrongRecoveryCode";
      }
    } catch {
      notice = "deviceRemovalFailed";
    } finally {
      busy = false;
    }
  }

  function finishInvitation(result: MessageKey) {
    invitation = null;
    personName = "";
    notice = result;
  }

  $effect(() => {
    void showDevices().then((shown) => (devices = shown));
  });
</script>

<PageFrame title={t(locale, "devicesTitle")}>
  <ul>
    {#each devices as device (device.device_id)}
      <li>
        <strong>{device.device_name}</strong>
        <span>{device.member_name || t(locale, "unknownMember")}</span>
        {#if device.joined_with_sheet_at}
          <small>
            {t(locale, "joinedWithSheet")}
            {new Date(
              device.joined_with_sheet_at.unix_millis,
            ).toLocaleDateString(locale)}
          </small>
        {/if}
        {#if device.is_this_device}
          <em>{t(locale, "thisDeviceMark")}</em>
        {:else if removalTarget === device.device_id}
          <p>{t(locale, "confirmDeviceRemoval")}</p>
          {#if needsRecoveryCode}
            <p>{t(locale, "upgradeRecoverySheet")}</p>
            <div class="recovery-lines">
              {#each recoveryLines as line, index (index)}
                <label>
                  {t(locale, "recoveryCodeLine")}
                  {index + 1}
                  <input
                    type="password"
                    inputmode="numeric"
                    autocomplete="off"
                    disabled={busy}
                    value={line}
                    oninput={(event) =>
                      (recoveryLines[index] = event.currentTarget.value)}
                  />
                </label>
              {/each}
            </div>
          {/if}
          <button
            disabled={busy ||
              (needsRecoveryCode && recoveryLines.some((line) => !line.trim()))}
            onclick={() => confirmRemoval(device.device_id)}
          >
            {t(locale, "removeDevice")}
          </button>
          <button class="quiet" disabled={busy} onclick={cancelRemoval}>
            {t(locale, "cancelDeviceRemoval")}
          </button>
        {:else}
          <button
            class="quiet"
            disabled={busy}
            onclick={() => {
              cancelRemoval();
              removalTarget = device.device_id;
            }}
          >
            {t(locale, "removeDevice")}
          </button>
        {/if}
      </li>
    {/each}
  </ul>

  {#if notice}
    <p role="status">{t(locale, notice)}</p>
  {/if}
  {#if joinRequest.waiting}
    {#key joinRequest.waiting.request_id}
      <JoinRequestView
        request={joinRequest.waiting}
        onconfirm={(confirmed) => {
          devices = confirmed;
          finishInvitation("deviceAdded");
        }}
        onreject={() => finishInvitation("deviceTurnedAway")}
        onfail={() => finishInvitation("deviceNotSaved")}
      />
    {/key}
  {:else if invitation}
    <InvitationView {invitation} />
  {:else}
    <button disabled={busy} onclick={() => invite(inviteOwnDevice)}>
      {t(locale, "inviteOwnDevice")}
    </button>
    <form
      onsubmit={(event) => {
        event.preventDefault();
        void invite(() => invitePerson(personName.trim()));
      }}
    >
      <Field
        label={t(locale, "newPersonName")}
        bind:value={personName}
        autocomplete="off"
      />
      <button disabled={busy || personName.trim() === ""}>
        {t(locale, "invitePerson")}
      </button>
    </form>
  {/if}

  <button
    class="quiet"
    onclick={() => (current.page = { name: "today", household })}
  >
    {t(locale, "backToToday")}
  </button>
</PageFrame>

<style>
  ul {
    list-style: none;
    padding: 0;
    margin: 1rem 0 0;
  }

  li {
    padding: 0.6rem 0;
    border-bottom: 1px solid color-mix(in srgb, currentColor 20%, transparent);
  }

  span {
    margin-left: 0.6rem;
    opacity: 0.8;
  }

  .recovery-lines {
    display: grid;
    gap: 0.5rem;
    margin-bottom: 0.75rem;
  }

  .recovery-lines label {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 0.75rem;
    align-items: center;
  }

  .recovery-lines input {
    min-width: 0;
  }

  em {
    margin-left: 0.6rem;
    font-style: normal;
    font-size: 0.85em;
    padding: 0.05em 0.5em;
    border: 1px solid currentColor;
    border-radius: 0.7em;
  }
</style>

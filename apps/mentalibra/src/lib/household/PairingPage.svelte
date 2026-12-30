<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import DisputedRemovalView from "./DisputedRemovalView.svelte";
  import { showDisputedRemovals, type DisputedRemoval } from "./disputes.ts";
  import Field from "./Field.svelte";
  import InvitationView from "./InvitationView.svelte";
  import { joinRequest } from "./join-request.svelte.ts";
  import JoinRequestView from "./JoinRequestView.svelte";
  import {
    showHousehold,
    splitMembers,
    type MemberSummary,
  } from "./members.ts";
  import PageFrame from "./PageFrame.svelte";
  import {
    inviteFormerMember,
    inviteOwnDevice,
    invitePerson,
    removeDevices,
    showDevices,
    type AddedDevice,
    type DeviceSummary,
    type Invitation,
    type JoinRequestSummary,
  } from "./pairing.ts";
  import RemovalView from "./RemovalView.svelte";

  const locale = pickLocale(navigator.language);
  let devices = $state<DeviceSummary[]>([]);
  let invitation = $state<Invitation | null>(null);
  let personName = $state("");
  let notice = $state<MessageKey | null>(null);
  let addedName = $state("");
  let addedId = $state<string>();
  let busy = $state(false);
  let removalTarget = $state<string | null>(null);
  let disputed = $state<DisputedRemoval[]>([]);
  let absent = $state<MemberSummary[]>([]);
  // Only the latest list is shown, however long an earlier call takes.
  let latestList = 0;

  function showList(list: DeviceSummary[]) {
    latestList += 1;
    devices = list;
  }

  async function refreshDevices() {
    const asked = ++latestList;
    const shown = await showDevices();
    if (asked === latestList) devices = shown;
  }

  function cancelRemoval() {
    removalTarget = null;
    notice = null;
  }

  async function refreshAbsent() {
    absent = splitMembers((await showHousehold()).members).absent;
  }

  const inviterName = (device: DeviceSummary) =>
    devices.find((other) => other.device_id === device.added_by)?.device_name;

  /** Nothing is created if the person cannot come back any more. */
  async function createForFormerMember(member: MemberSummary) {
    const outcome = await inviteFormerMember(member.member_id);
    if (outcome.kind === "Invited") return outcome.value;
    notice = "formerMemberUnavailable";
    await refreshAbsent();
    return null;
  }

  async function invite(create: () => Promise<Invitation | null>) {
    if (busy) return;
    busy = true;
    notice = null;
    try {
      const created = await create();
      if (!created) return;
      invitation = created;
      joinRequest.invitationId = created.invitation_id;
      // A request for an earlier invitation ends with it. One for this
      // invitation may be here already.
      if (joinRequest.waiting?.invitation_id !== created.invitation_id) {
        joinRequest.waiting = null;
      }
      await refreshDevices();
      if (devices.some(({ device_id }) => device_id === addedId)) {
        notice = "deviceAddedBefore";
      }
    } finally {
      busy = false;
    }
  }

  async function confirmRemoval(deviceIds: string[]) {
    if (busy) return;
    busy = true;
    notice = null;
    try {
      const outcome = await removeDevices(deviceIds);
      if (outcome.kind === "Removed") {
        showList(outcome.value);
        cancelRemoval();
        notice = deviceIds.length > 1 ? "devicesRemoved" : "deviceRemoved";
        void refreshAbsent();
      } else {
        await refreshDevices();
        removalTarget = null;
        notice = "deviceRemovalUnavailable";
      }
    } catch {
      notice = "deviceRemovalFailed";
    } finally {
      busy = false;
    }
  }

  function showDecided(decided: DisputedRemoval[]) {
    disputed = decided;
    notice = "answerSaved";
    void refreshDevices();
  }

  const isCurrent = (asked: JoinRequestSummary) =>
    asked.invitation_id === joinRequest.invitationId;

  /** A newer invitation may be open by now. Then its page stays as it is. */
  function finishInvitation(result: MessageKey, asked: JoinRequestSummary) {
    if (isCurrent(asked)) {
      invitation = null;
      personName = "";
      notice = result;
    }
    if (result === "requestOutdated") void refreshDevices();
  }

  function showAdded(
    result: MessageKey,
    added: AddedDevice,
    asked: JoinRequestSummary,
  ) {
    if (!isCurrent(asked)) {
      void refreshDevices();
      return;
    }
    addedId = added.device_id;
    addedName = asked.device_name;
    showList(added.devices);
    finishInvitation(result, asked);
    void refreshAbsent();
  }

  $effect(() => {
    void refreshDevices();
    void refreshAbsent();
    void showDisputedRemovals().then((shown) => (disputed = shown));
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
        {:else if inviterName(device)}
          <small>{t(locale, "addedBy")} {inviterName(device)}</small>
        {/if}
        {#if device.is_this_device}
          <em>{t(locale, "thisDeviceMark")}</em>
        {:else if removalTarget === device.device_id}
          <RemovalView
            {devices}
            target={device}
            {busy}
            onremove={confirmRemoval}
            oncancel={cancelRemoval}
          />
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
    <p role="status">
      {t(locale, notice).replace("{device}", () => addedName)}
    </p>
  {/if}
  {#if joinRequest.waiting}
    {#key joinRequest.waiting.request_id}
      <JoinRequestView
        request={joinRequest.waiting}
        onconfirm={showAdded}
        onreject={(asked) => finishInvitation("deviceTurnedAway", asked)}
        onfail={finishInvitation}
      />
    {/key}
  {:else if invitation}
    <InvitationView {invitation} />
  {:else}
    <button disabled={busy} onclick={() => invite(inviteOwnDevice)}>
      {t(locale, "inviteOwnDevice")}
    </button>
    {#if absent.length > 0}
      <p>{t(locale, "formerMembersIntro")}</p>
      {#each absent as member (member.member_id)}
        <button
          class="quiet"
          disabled={busy}
          onclick={() => invite(() => createForFormerMember(member))}
        >
          {t(locale, "inviteFormerMember").replace("{name}", () => member.name)}
        </button>
      {/each}
    {/if}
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

  {#if disputed.length > 0}
    <details>
      <summary>{t(locale, "disputeAnswers")}</summary>
      <p>{t(locale, "disputeAnswersIntro")}</p>
      {#key disputed}
        <DisputedRemovalView removals={disputed} ondecided={showDecided} />
      {/key}
    </details>
  {/if}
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

  small {
    display: block;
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

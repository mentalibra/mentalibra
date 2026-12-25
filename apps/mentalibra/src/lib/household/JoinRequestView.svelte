<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { joinRequest } from "./join-request.svelte.ts";
  import {
    confirmJoin,
    rejectJoin,
    type DeviceSummary,
    type JoinRequestSummary,
  } from "./pairing.ts";
  import PrivatePinForm from "./PrivatePinForm.svelte";

  type Props = {
    request: JoinRequestSummary;
    onconfirm: (devices: DeviceSummary[]) => void;
    onreject: () => void;
    onfail: (reason: "deviceNotSaved" | "deviceNotAllowed") => void;
  };

  let { request, onconfirm, onreject, onfail }: Props = $props();

  const locale = pickLocale(navigator.language);
  let pinNeeded = $state(false);
  let busy = $state(false);

  const question = $derived(
    request.person_name === null
      ? t(locale, "ownDeviceAsks").replace(
          "{device}",
          () => request.device_name,
        )
      : t(locale, "personAsks")
          .replace("{device}", () => request.device_name)
          .replace("{person}", () => request.person_name ?? ""),
  );

  async function confirm() {
    if (busy) return;
    busy = true;
    try {
      const outcome = await confirmJoin(request.request_id);
      pinNeeded = outcome.kind === "PrivateAreaLocked";
      if (outcome.kind === "Confirmed") {
        joinRequest.waiting = null;
        onconfirm(outcome.value);
      } else if (outcome.kind === "Unavailable") {
        joinRequest.waiting = null;
        onfail("deviceNotAllowed");
      }
    } catch {
      joinRequest.waiting = null;
      onfail("deviceNotSaved");
    } finally {
      busy = false;
    }
  }

  async function reject() {
    if (busy) return;
    busy = true;
    await rejectJoin(request.request_id);
    joinRequest.waiting = null;
    onreject();
  }
</script>

<section role="alert">
  <p><strong>{question}</strong></p>
  <p>{t(locale, "confirmOnlyKnown")}</p>
  {#if pinNeeded}
    <p>{t(locale, "pinToShareArea")}</p>
    <PrivatePinForm onopen={confirm} />
  {:else}
    <button disabled={busy} onclick={confirm}>{t(locale, "letIn")}</button>
  {/if}
  <button class="quiet" disabled={busy} onclick={reject}>
    {t(locale, "turnAway")}
  </button>
</section>

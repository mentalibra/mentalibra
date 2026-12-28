<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import Field from "./Field.svelte";
  import { joinRequest } from "./join-request.svelte.ts";
  import {
    confirmJoin,
    isNumberComplete,
    rejectJoin,
    type AddedDevice,
    type JoinRequestSummary,
  } from "./pairing.ts";
  import PrivatePinForm from "./PrivatePinForm.svelte";

  type Props = {
    request: JoinRequestSummary;
    onconfirm: (
      result: "deviceAdded" | "deviceAddedUnheard",
      added: AddedDevice,
      asked: JoinRequestSummary,
    ) => void;
    onreject: (asked: JoinRequestSummary) => void;
    onfail: (
      reason:
        | "deviceNotSaved"
        | "deviceNotAllowed"
        | "requestExpired"
        | "requestOutdated"
        | "tooManyTries",
      asked: JoinRequestSummary,
    ) => void;
  };

  let { request, onconfirm, onreject, onfail }: Props = $props();

  const locale = pickLocale(navigator.language);
  // The view is made anew for every request, and the property is gone as soon
  // as nothing waits any more.
  // svelte-ignore state_referenced_locally
  const asked = { ...request };
  let typedNumber = $state("");
  let triesLeft = $state<number | null>(null);
  let pinNeeded = $state(false);
  let busy = $state(false);
  let isExpired = $state(false);
  let isRejectionFailed = $state(false);
  let isDecided = false;

  const question = $derived(
    asked.person_name === null
      ? t(locale, "ownDeviceAsks").replace("{device}", () => asked.device_name)
      : t(locale, "personAsks")
          .replace("{device}", () => asked.device_name)
          .replace("{person}", () => asked.person_name ?? ""),
  );

  /** A newer request may wait by now. */
  function finish() {
    isDecided = true;
    if (joinRequest.waiting?.request_id === asked.request_id) {
      joinRequest.waiting = null;
    }
  }

  async function confirm() {
    if (busy) return;
    busy = true;
    try {
      const outcome = await confirmJoin(asked.request_id, typedNumber);
      pinNeeded = outcome.kind === "PrivateAreaLocked";
      if (outcome.kind === "Confirmed") {
        finish();
        onconfirm("deviceAdded", outcome.value, asked);
      } else if (outcome.kind === "Unheard") {
        finish();
        onconfirm("deviceAddedUnheard", outcome.value, asked);
      } else if (outcome.kind === "WrongNumber") {
        triesLeft = outcome.value;
        typedNumber = "";
      } else if (outcome.kind === "TooManyTries") {
        finish();
        onfail("tooManyTries", asked);
      } else if (outcome.kind === "Unavailable") {
        finish();
        onfail("deviceNotAllowed", asked);
      } else if (outcome.kind === "Outdated") {
        finish();
        onfail("requestOutdated", asked);
      }
    } catch {
      finish();
      onfail("deviceNotSaved", asked);
    } finally {
      busy = false;
    }
  }

  async function reject(done: () => void) {
    if (busy) return;
    busy = true;
    isRejectionFailed = false;
    try {
      await rejectJoin(asked.request_id);
    } catch {
      // An invitation whose time is up ends by itself.
      if (!isExpired) {
        isRejectionFailed = true;
        return;
      }
    } finally {
      busy = false;
    }
    finish();
    done();
  }

  // The invitation runs out while somebody still looks for the number.
  $effect(() => {
    const timer = setTimeout(
      () => (isExpired = true),
      Math.max(0, asked.expires_at.unix_millis - Date.now()),
    );
    return () => clearTimeout(timer);
  });

  // A confirmation that runs at that moment may still succeed.
  $effect(() => {
    if (isExpired && !busy && !isDecided) {
      void reject(() => onfail("requestExpired", asked));
    }
  });
</script>

<section role="alert">
  <p><strong>{question}</strong></p>
  <p>{t(locale, "confirmOnlyKnown")}</p>
  {#if pinNeeded && !isExpired}
    <p>{t(locale, "pinToShareArea")}</p>
    <PrivatePinForm onopen={confirm} />
  {:else if !isExpired}
    <form
      onsubmit={(event) => {
        event.preventDefault();
        void confirm();
      }}
      novalidate
    >
      <Field
        label={t(locale, "numberOnOtherDevice")}
        problem={triesLeft === null
          ? undefined
          : t(locale, triesLeft === 1 ? "wrongNumberLast" : "wrongNumber")}
        bind:value={typedNumber}
        inputmode="numeric"
        autocomplete="off"
      />
      <p>{t(locale, "readNumberYourself")}</p>
      <button disabled={busy || !isNumberComplete(typedNumber)}>
        {t(locale, "letIn")}
      </button>
    </form>
  {/if}
  {#if isRejectionFailed}
    <p role="status">{t(locale, "rejectionFailed")}</p>
  {/if}
  <button
    class="quiet"
    disabled={busy}
    onclick={() => reject(() => onreject(asked))}
  >
    {t(locale, "turnAway")}
  </button>
</section>

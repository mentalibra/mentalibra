<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import Field from "./Field.svelte";
  import { privateArea } from "./private-area.svelte.ts";
  import { openPrivateArea } from "./private.ts";

  let { onopen }: { onopen?: () => void } = $props();

  const locale = pickLocale(navigator.language);
  let pin = $state("");
  let problem = $state<string | undefined>();
  let busy = $state(false);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    problem = undefined;
    try {
      const outcome = await openPrivateArea(pin);
      pin = "";
      switch (outcome.kind) {
        case "Opened":
          privateArea.open = true;
          onopen?.();
          break;
        case "WrongPin":
          problem = t(locale, "wrongPin");
          break;
        case "Wait":
          problem = t(locale, "waitSeconds").replace(
            "{seconds}",
            String(outcome.value),
          );
          break;
        case "Unreadable":
          current.page = { name: "storageProblem", problem: outcome.value };
          break;
      }
    } catch {
      problem = t(locale, "attemptNotSaved");
    } finally {
      busy = false;
    }
  }
</script>

<form onsubmit={submit}>
  <Field
    label={t(locale, "pin")}
    {problem}
    bind:value={pin}
    type="password"
    inputmode="numeric"
    autocomplete="off"
  />
  <button disabled={busy || pin === ""}>
    {t(locale, busy ? "opening" : "openPrivate")}
  </button>
</form>

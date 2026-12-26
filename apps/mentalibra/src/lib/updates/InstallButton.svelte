<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { installProblem, installUpdate } from "./updates.ts";

  /** Called when there may be something else to show. */
  let { onfinished }: { onfinished: () => void } = $props();

  const locale = pickLocale(navigator.language);
  let busy = $state(false);
  let problem = $state<MessageKey | null>(null);

  async function install() {
    if (busy) return;
    busy = true;
    problem = null;
    try {
      problem = installProblem(await installUpdate());
    } catch {
      problem = "updateNotInstalled";
    } finally {
      busy = false;
      onfinished();
    }
  }
</script>

<button onclick={install} disabled={busy}>
  {t(locale, busy ? "installingUpdate" : "installUpdate")}
</button>
{#if problem}
  <p role="alert">{t(locale, problem)}</p>
{/if}

<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { pickLocale, t } from "#lib/i18n.ts";
  import { hostOf, splitNotes } from "./links.ts";

  type Props = { notes: string };

  let { notes }: Props = $props();

  const locale = pickLocale(navigator.language);
  /** The address somebody tapped on and has not opened yet. */
  let asked = $state<string | null>(null);
  let failed = $state(false);

  function ask(address: string) {
    asked = address;
    failed = false;
  }

  async function open(address: string) {
    try {
      await openUrl(address);
      asked = null;
    } catch {
      failed = true;
    }
  }
</script>

<details>
  <summary>{t(locale, "taskNotes")}</summary>
  <!-- A button would not break lines like the text around it. -->
  <!-- prettier-ignore -->
  <p class="notes">{#each splitNotes(notes) as { text, address }, index (index)}{#if address}<span class="link" role="link" tabindex="0" onclick={() => ask(address)} onkeydown={(event) => event.key === "Enter" && ask(address)}>{text}</span>{:else}{text}{/if}{/each}</p>
  {#if asked}
    {@const address = asked}
    <div class="question" role="status">
      <p>
        {t(locale, "linkLeadsTo")} <strong>{hostOf(address)}</strong>
      </p>
      <p class="address">{address}</p>
      {#if failed}
        <p role="alert">{t(locale, "linkNotOpened")}</p>
      {/if}
      <button onclick={() => open(address)}>
        {t(locale, "openInBrowser")}
      </button>
      <button class="quiet" onclick={() => (asked = null)}>
        {t(locale, "cancel")}
      </button>
    </div>
  {/if}
</details>

<style>
  details {
    font-size: 0.9em;
  }

  summary {
    display: flex;
    align-items: center;
    min-height: var(--touch-size);
    cursor: pointer;
  }

  summary::before {
    content: "›";
    width: 1em;
  }

  details[open] > summary::before {
    content: "⌄";
  }

  p {
    margin: 0 0 0.5rem;
    overflow-wrap: anywhere;
  }

  .notes {
    white-space: pre-wrap;
  }

  .link {
    padding: 0.4rem 0;
    text-decoration: underline;
    cursor: pointer;
  }

  .question {
    padding: 0.75rem;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--raised);
  }

  .question button {
    margin: 0.25rem 0.5rem 0.25rem 0;
  }
</style>

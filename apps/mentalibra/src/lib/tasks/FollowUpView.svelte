<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import AssignForm from "./AssignForm.svelte";
  import {
    assignTask,
    completeTask,
    dueText,
    postponeTask,
    type AssignTaskOutcome,
    type PostponeTaskOutcome,
    type TaskRow,
  } from "./tasks.ts";

  type Props = { row: TaskRow; onchanged: () => void };

  let { row, onchanged }: Props = $props();

  const locale = pickLocale(navigator.language);
  /** I choose whom to ask. */
  let asking = $state(false);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  async function change(
    changing: Promise<AssignTaskOutcome | PostponeTaskOutcome>,
  ) {
    if (busy) return;
    busy = true;
    problem = null;
    try {
      const outcome = await changing;
      if (outcome === "Missing") problem = "taskMissing";
      if (outcome === "NotAvailable") problem = "privateNotAvailable";
      else onchanged();
    } catch {
      problem = "taskNotSaved";
    } finally {
      busy = false;
    }
  }
</script>

<li>
  <strong>{row.title}</strong>
  <span>
    {t(locale, "openSince").replace(
      "{day}",
      () => dueText(locale, { date: row.date, time: null }, new Date()) ?? "",
    )}
  </span>
  <p>{t(locale, "followUpQuestion")}</p>
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
  {#if asking && row.choices.length > 0}
    <AssignForm
      {row}
      onassign={(...chosen) => change(assignTask(row, ...chosen))}
      onclose={() => (asking = false)}
    />
  {:else}
    <div>
      {#if row.choices.length > 0}
        <button
          disabled={busy}
          onclick={() => {
            asking = true;
            problem = null;
          }}
        >
          {t(locale, "followUpAsk")}
        </button>
      {/if}
      <button
        class="quiet"
        disabled={busy}
        onclick={() => change(postponeTask(row))}
      >
        {t(locale, "followUpLater")}
      </button>
      <button
        class="quiet"
        disabled={busy}
        onclick={() => change(completeTask(row))}
      >
        {t(locale, "followUpDone")}
      </button>
    </div>
  {/if}
</li>

<style>
  li {
    margin: 0.75rem 0;
    padding: 0.25rem 0 0.25rem 0.75rem;
    border-left: 3px solid var(--accent);
    overflow-wrap: anywhere;
  }

  span {
    display: block;
    font-size: 0.9em;
    opacity: 0.85;
  }

  p {
    margin: 0.25rem 0;
  }

  div {
    display: flex;
    flex-wrap: wrap;
    gap: 0 0.5rem;
  }

  button {
    margin: 0.5rem 0 0.25rem;
  }
</style>

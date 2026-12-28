<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { eventScopes, formatDay, type EventScope } from "./calendar.ts";

  type Props = {
    /** What the choice is for. */
    question: MessageKey;
    /** The day that was tapped. */
    day: string;
    value: EventScope;
  };

  let { question, day, value = $bindable() }: Props = $props();

  const locale = pickLocale(navigator.language);
  const name = $props.id();
  const labels: Record<EventScope, [name: MessageKey, hint: MessageKey]> = {
    OnlyThis: ["scopeOnlyThis", "scopeOnlyThisHint"],
    All: ["scopeAll", "scopeAllHint"],
  };
  const dayName = $derived(formatDay(locale, day, { dateStyle: "full" }));
</script>

<fieldset>
  <legend>{t(locale, question)}</legend>
  {#each eventScopes as scope (scope)}
    {@const [label, hint] = labels[scope]}
    <label>
      <input type="radio" {name} value={scope} bind:group={value} />
      <span>
        {t(locale, label)}
        <small>{t(locale, hint).replace("{day}", () => dayName)}</small>
      </span>
    </label>
  {/each}
</fieldset>

<style>
  fieldset {
    margin: 0.5rem 0 0;
    padding: 0;
    border: 0;
  }

  legend {
    margin-bottom: 0.4rem;
    padding: 0;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  label {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: var(--touch-size);
  }

  input {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }

  small {
    display: block;
    font-size: 0.9em;
    opacity: 0.8;
  }
</style>

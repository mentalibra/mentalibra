<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import Field from "./Field.svelte";

  type Props = { lines: string[]; typos: number[] };

  /** The lines of a recovery sheet, for typing them from the paper. */
  let { lines = $bindable(), typos }: Props = $props();

  const locale = pickLocale(navigator.language);
</script>

{#each lines.keys() as index (index)}
  <Field
    label={`${t(locale, "testLine")} ${index + 1}`}
    problem={typos.includes(index + 1) ? t(locale, "lineTypo") : undefined}
    bind:value={lines[index]}
    inputmode="numeric"
    autocomplete="off"
    spellcheck="false"
  />
{/each}

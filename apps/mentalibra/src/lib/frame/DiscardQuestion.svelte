<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { leaving } from "./open-form.svelte.ts";

  // Stands in a form and asks before its input is lost.
  type Props = { hasChanges: () => boolean; onclose: () => void };

  let { hasChanges, onclose }: Props = $props();

  const locale = pickLocale(navigator.language);

  $effect(() => {
    leaving.form = { hasChanges, close: onclose };
    leaving.asked = false;
    return () => {
      leaving.form = null;
      leaving.asked = false;
    };
  });

  /** The question must not hide behind the tabs. */
  const show = (question: HTMLElement) =>
    question.scrollIntoView({ block: "nearest" });
</script>

{#if leaving.asked}
  <div role="alert" {@attach show}>
    <p>{t(locale, "discardInput")}</p>
    <button type="button" class="quiet" onclick={onclose}>
      {t(locale, "discard")}
    </button>
  </div>
{/if}

<style>
  div {
    scroll-margin-bottom: 7rem;
  }

  button {
    margin-top: 0.75rem;
  }
</style>

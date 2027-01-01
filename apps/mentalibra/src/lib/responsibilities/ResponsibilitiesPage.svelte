<script lang="ts">
  import { standInTheWay } from "#lib/frame/open-form.svelte.ts";
  import PageFrame from "#lib/household/PageFrame.svelte";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import "#lib/lists/lists.css";
  import OfferView from "./OfferView.svelte";
  import ResponsibilityForm from "./ResponsibilityForm.svelte";
  import ResponsibilityView from "./ResponsibilityView.svelte";
  import {
    deleteResponsibility,
    groupText,
    newResponsibility,
    ownersText,
    restoreResponsibility,
    showResponsibilities,
    type ChangeResponsibilityOutcome,
    type ResponsibilitiesSummary,
    type ResponsibilityFilter,
    type ResponsibilityRow,
  } from "./responsibilities.ts";

  let { household }: { household: HouseholdSummary } = $props();

  const UNDO_MILLIS = 10_000;

  const locale = pickLocale(navigator.language);
  let filter = $state<ResponsibilityFilter>("Active");
  let shown = $state.raw<ResponsibilitiesSummary | null>(null);
  let failed = $state(false);
  let creating = $state(false);
  let openedId = $state<string | null>(null);
  /** What was just deleted, as long as it can be undone here. */
  let deleted = $state.raw<{ id: string; title: string } | null>(null);
  let problem = $state<MessageKey | null>(null);

  const isList = $derived(!creating && openedId === null);
  const title = $derived<MessageKey>(
    creating
      ? "newResponsibility"
      : filter === "Trash"
        ? "responsibilityTrash"
        : "responsibilitiesTitle",
  );

  async function load(wanted: ResponsibilityFilter) {
    try {
      const summary = await showResponsibilities(wanted);
      if (wanted !== filter) return; // Another one was chosen meanwhile.
      shown = summary;
      failed = false;
    } catch {
      failed = true;
    }
  }

  async function change(changing: Promise<ChangeResponsibilityOutcome>) {
    deleted = null;
    problem = null;
    try {
      const outcome = await changing;
      if (outcome.kind !== "Saved") problem = "responsibilityMissing";
      await load(filter);
      return outcome.kind === "Saved";
    } catch {
      problem = "responsibilityNotSaved";
      return false;
    }
  }

  async function remove({ responsibility_id: id, title }: ResponsibilityRow) {
    openedId = null;
    if (await change(deleteResponsibility(id))) deleted = { id, title };
  }

  function show(name: ResponsibilityFilter) {
    filter = name;
    deleted = null;
    problem = null;
  }

  function open(row: ResponsibilityRow) {
    problem = null;
    deleted = null;
    openedId = row.responsibility_id;
  }

  function details(row: ResponsibilityRow): string {
    const count = row.open_task_count;
    const waiting = row.offer?.kind === "WaitingForOther" ? row.offer : null;
    const asked = waiting?.other_name ?? t(locale, "somebody");
    return [
      ownersText(locale, row),
      waiting?.refusal === null &&
        t(locale, "offerPending").replace("{name}", () => asked),
      row.person_names.join(", "),
      count > 0 &&
        t(locale, count === 1 ? "openTask" : "openTasks").replace(
          "{count}",
          () => String(count),
        ),
    ]
      .filter(Boolean)
      .join(" · ");
  }

  // Undoing is offered for a while. After that the trash still has it.
  $effect(() => {
    if (!deleted) return;
    const timer = setTimeout(() => (deleted = null), UNDO_MILLIS);
    return () => clearTimeout(timer);
  });

  // The back button of Android. Whatever is open stands in the way by itself.
  $effect(() => {
    if (!isList || filter !== "Trash") return;
    return standInTheWay({
      hasChanges: () => false,
      close: () => show("Active"),
    });
  });

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    if (isList) void load(filter);
  });
</script>

<PageFrame title={t(locale, title)}>
  {#if failed && isList}
    <p role="alert">{t(locale, "responsibilitiesNotShown")}</p>
    <button onclick={() => load(filter)}>{t(locale, "tryAgain")}</button>
  {/if}
  {#if shown && creating}
    {#if shown.is_first}
      <p role="status">{t(locale, "responsibilityUpdateFirst")}</p>
    {/if}
    <ResponsibilityForm
      persons={shown.persons}
      askableIds={shown.askable_ids}
      draft={newResponsibility(shown.persons)}
      onsaved={() => (creating = false)}
      onclose={() => (creating = false)}
    />
  {:else if shown && openedId !== null}
    <ResponsibilityView
      {household}
      persons={shown.persons}
      responsibilityId={openedId}
      ondelete={remove}
      onclose={() => (openedId = null)}
    />
  {:else if shown}
    {#if filter === "Trash"}
      <p>{t(locale, "responsibilityTrashIntro")}</p>
      <button class="quiet" onclick={() => show("Active")}>
        {t(locale, "backToResponsibilities")}
      </button>
    {:else}
      <p>{t(locale, "responsibilitiesIntro")}</p>
      <button onclick={() => (creating = true)}>
        {t(locale, "newResponsibility")}
      </button>
    {/if}
    {#if problem}
      <p role="alert">{t(locale, problem)}</p>
    {/if}
    {#if filter === "Active" && shown.offers.length > 0}
      <h2>{t(locale, "forYou")}</h2>
      {#each shown.offers as row (row.offer?.offer_id)}
        {#if row.offer}
          <OfferView
            {row}
            offer={row.offer}
            hasTitle
            onchanged={() => load(filter)}
          />
        {/if}
      {/each}
    {/if}
    {#each shown.groups as { kind, rows } (JSON.stringify(kind))}
      {#if kind.kind !== "Trash"}
        <h2>{groupText(locale, kind)}</h2>
      {/if}
      <ul>
        {#each rows as row (row.responsibility_id)}
          <li class="responsibility">
            {#if filter === "Trash"}
              <strong>{row.title}</strong>
              <button
                class="quiet"
                aria-label={t(locale, "restoreTask").replace(
                  "{title}",
                  () => row.title,
                )}
                onclick={() =>
                  change(restoreResponsibility(row.responsibility_id))}
              >
                {t(locale, "bringBack")}
              </button>
            {:else}
              <button class="open" onclick={() => open(row)}>
                <strong>{row.title}</strong>
                <span>{details(row)}</span>
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p class="empty">
        {t(locale, filter === "Trash" ? "noTasks" : "noResponsibilities")}
      </p>
    {/each}
    {#if filter === "Active"}
      <button class="quiet" onclick={() => show("Trash")}>
        {t(locale, "responsibilityTrash")}
      </button>
    {/if}
  {/if}
  {#if deleted && isList}
    {@const responsibility = deleted}
    <div class="undo" role="status">
      <span>
        {t(locale, "taskDeleted").replace(
          "{title}",
          () => responsibility.title,
        )}
      </span>
      <button
        class="quiet"
        onclick={() => change(restoreResponsibility(responsibility.id))}
      >
        {t(locale, "undo")}
      </button>
    </div>
  {/if}
</PageFrame>

<style>
  .responsibility {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 0.75rem;
    border-bottom: 1px solid var(--line);
    overflow-wrap: anywhere;
  }

  .responsibility > strong {
    flex: 1 1 8rem;
    min-width: 0;
  }

  .responsibility strong {
    font-weight: 600;
  }

  .responsibility button {
    margin: 0.35rem 0;
  }

  .responsibility .open {
    flex: 1 1 100%;
    min-width: 0;
    padding: 0.5rem 0;
    color: inherit;
    text-align: start;
    background: transparent;
  }

  .responsibility span {
    display: block;
    font-weight: 400;
    font-size: 0.9em;
    opacity: 0.85;
  }
</style>

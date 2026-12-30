<script lang="ts">
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import FeedForm from "./FeedForm.svelte";
  import FeedList from "./FeedList.svelte";
  import {
    removeFeed,
    showFeeds,
    type FeedsSummary,
    type FeedSummary,
  } from "./feeds.ts";

  type Props = {
    household: HouseholdSummary;
    /** Opens the page that says how loading them went. */
    onbackground: () => void;
  };

  let { household, onbackground }: Props = $props();

  const locale = pickLocale(navigator.language);
  let shown = $state.raw<FeedsSummary | null>(null);
  /** The feed on the form, or a new one. */
  let open = $state.raw<{ feed?: FeedSummary } | null>(null);
  let failed = $state(false);
  /** Private ones go at once, not only when the page is read again. */
  const visible = $derived(
    (shown?.feeds ?? []).filter(
      (feed) => privateArea.open || feed.visibility === "Shared",
    ),
  );
  let problem = $state<MessageKey | null>(null);

  async function load() {
    try {
      shown = await showFeeds();
      failed = false;
    } catch {
      failed = true;
    }
  }

  function finish() {
    open = null;
    void load();
  }

  async function remove(feed: FeedSummary) {
    problem = null;
    try {
      await removeFeed(feed.feed_id);
      await load();
    } catch {
      problem = "feedNotSaved";
    }
  }

  function edit(feed?: FeedSummary) {
    problem = null;
    open = { feed };
  }

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    void privateArea.open;
    void load();
  });

  $effect(() => {
    // The form would go on showing what is private.
    if (!privateArea.open && open?.feed?.visibility === "Private") open = null;
  });

  const title = $derived<MessageKey>(
    !open ? "feedsTitle" : open.feed ? "editFeed" : "newFeed",
  );
</script>

<PageFrame title={t(locale, title)}>
  {#if failed}
    <p role="alert">{t(locale, "feedsNotShown")}</p>
    <button onclick={load}>{t(locale, "tryAgain")}</button>
  {/if}
  {#if open && shown}
    <FeedForm
      feed={open.feed}
      persons={shown.persons}
      onsaved={finish}
      onclose={finish}
    />
  {:else if shown}
    <p>{t(locale, "feedsIntro")}</p>
    {#if problem}
      <p role="alert">{t(locale, problem)}</p>
    {/if}
    <FeedList feeds={visible} onedit={edit} onremove={remove} />
    {#if !privateArea.open}
      <p class="hint">{t(locale, "feedsLocked")}</p>
    {/if}
    <button onclick={() => edit()}>{t(locale, "newFeed")}</button>
    <button class="quiet" onclick={onbackground}>
      {t(locale, "backgroundTitle")}
    </button>
  {/if}
</PageFrame>

<style>
  .hint {
    font-size: 0.9em;
    opacity: 0.85;
  }
</style>

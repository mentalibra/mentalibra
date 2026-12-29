<script lang="ts">
  import { onBackButtonPress } from "@tauri-apps/api/app";
  import FeedsPage from "#lib/accounts/FeedsPage.svelte";
  import BackupPage from "#lib/backup/BackupPage.svelte";
  import CalendarPage from "#lib/calendar/CalendarPage.svelte";
  import AppFrame from "#lib/frame/AppFrame.svelte";
  import { hasNothingToLose, mayGoBack, mayLeave } from "#lib/frame/leaving.ts";
  import MorePage from "#lib/frame/MorePage.svelte";
  import { pageBefore, type FramedPageName } from "#lib/frame/navigation.ts";
  import { leaving } from "#lib/frame/open-form.svelte.ts";
  import { current } from "#lib/household/current-page.svelte.ts";
  import { pageAfterStart, startApp } from "#lib/household/setup.ts";
  import HouseholdPage from "#lib/household/HouseholdPage.svelte";
  import { joinRequest } from "#lib/household/join-request.svelte.ts";
  import JoinPage from "#lib/household/JoinPage.svelte";
  import { onJoinRequest } from "#lib/household/pairing.ts";
  import PairingPage from "#lib/household/PairingPage.svelte";
  import PrivatePage from "#lib/household/PrivatePage.svelte";
  import {
    lockPrivate,
    privateArea,
  } from "#lib/household/private-area.svelte.ts";
  import { createAutoLock } from "#lib/household/private.ts";
  import RecoverySheetPage from "#lib/household/RecoverySheetPage.svelte";
  import RestorePage from "#lib/household/RestorePage.svelte";
  import SetupPage from "#lib/household/SetupPage.svelte";
  import StorageProblemPage from "#lib/household/StorageProblemPage.svelte";
  import { onSynced, pageAfterSync } from "#lib/household/sync.ts";
  import UnlockPage from "#lib/household/UnlockPage.svelte";
  import VaultPage from "#lib/household/VaultPage.svelte";
  import { lockVault } from "#lib/household/vault-area.svelte.ts";
  import { VAULT_IDLE_MILLIS } from "#lib/household/vault.ts";
  import ListsPage from "#lib/lists/ListsPage.svelte";
  import type { ListKey } from "#lib/lists/lists.ts";
  import BirthdaysPage from "#lib/birthdays/BirthdaysPage.svelte";
  import SizesPage from "#lib/sizes/SizesPage.svelte";
  import ResponsibilitiesPage from "#lib/responsibilities/ResponsibilitiesPage.svelte";
  import RoutinesPage from "#lib/routines/RoutinesPage.svelte";
  import WeekPlanPage from "#lib/weekplan/WeekPlanPage.svelte";
  import BackgroundPage from "#lib/settings/BackgroundPage.svelte";
  import { onWindowHidden, tellAboutTray } from "#lib/settings/autostart.ts";
  import { onReminderOpened } from "#lib/settings/settings.ts";
  import SettingsPage from "#lib/settings/SettingsPage.svelte";
  import { pageAfterSetup } from "#lib/settings/wake.ts";
  import WakePage from "#lib/settings/WakePage.svelte";
  import type { TaskFilter } from "#lib/tasks/tasks.ts";
  import TasksPage from "#lib/tasks/TasksPage.svelte";
  import TodayPage from "#lib/today/TodayPage.svelte";

  const page = $derived(current.page);
  const canGoBack = $derived(pageBefore(page.name) !== null);

  /** What the page begins with, if a link led there. */
  let linked = $state.raw<{
    list?: ListKey;
    task?: { taskId: string; filter: TaskFilter };
  }>({});

  /** Leaves the household as it is. Does nothing without one. */
  function openFramed(name: FramedPageName) {
    if (name === current.page.name || !mayLeave(leaving)) return;
    linked = {};
    if ("household" in current.page) {
      current.page = { name, household: current.page.household };
    }
  }

  function leaveSetup() {
    if ("household" in current.page) {
      current.page = { name: "today", household: current.page.household };
    }
  }

  /** Opens another page at something certain. */
  function follow(name: FramedPageName, target: typeof linked) {
    if (!mayLeave(leaving)) return;
    openFramed(name);
    linked = target;
  }

  // The back button of Android. Without a listener it leaves the app.
  $effect(() => {
    if (!canGoBack) return;
    const listening = onBackButtonPress(() => {
      const before = pageBefore(current.page.name);
      if (before && mayGoBack(leaving)) openFramed(before);
    }).catch(() => null); // Only Android has one.
    return () => void listening.then((listener) => listener?.unregister());
  });

  // Both areas lock when the app is left, or after their own idle interval.
  $effect(() => {
    const timers = {
      setTimeout: (run: () => void, millis: number) =>
        window.setTimeout(run, millis),
      clearTimeout: (id: number) => window.clearTimeout(id),
    };
    const privateAutoLock = createAutoLock(lockPrivate, timers);
    const vaultAutoLock = createAutoLock(lockVault, timers, VAULT_IDLE_MILLIS);
    const onVisibility = () => {
      if (document.visibilityState === "hidden") {
        vaultAutoLock.hidden();
        privateAutoLock.hidden();
      }
    };
    const activity = () => {
      privateAutoLock.activity();
      vaultAutoLock.activity();
    };
    const events = ["pointerdown", "keydown"] as const;
    for (const name of events) window.addEventListener(name, activity);
    document.addEventListener("visibilitychange", onVisibility);
    // Windows may not count a hidden window as hidden.
    const listening = onWindowHidden(() => {
      vaultAutoLock.hidden();
      privateAutoLock.hidden();
      tellAboutTray().catch(() => {});
    });
    activity();
    return () => {
      void listening.then((stop) => stop());
      for (const name of events) {
        window.removeEventListener(name, activity);
      }
      document.removeEventListener("visibilitychange", onVisibility);
    };
  });

  // Whoever invited may have moved on to another page: lead them back.
  $effect(() => {
    const listening = onJoinRequest((request) => {
      // One for an earlier invitation may still have been on its way.
      if (request.invitation_id < joinRequest.invitationId) return;
      joinRequest.waiting = request;
      if ("household" in current.page) {
        current.page = { name: "pairing", household: current.page.household };
      }
    });
    return () => void listening.then((stop) => stop());
  });

  // While the app is locked, it opens there anyway.
  $effect(() => {
    const listening = onReminderOpened(() => {
      if (hasNothingToLose(leaving)) openFramed("today");
    });
    return () => void listening.then((stop) => stop());
  });

  // Another device brought changes, or this one fetched them.
  $effect(() => {
    const listening = onSynced((household) => {
      current.page = pageAfterSync(current.page, household);
    });
    return () => void listening.then((stop) => stop());
  });

  $effect(() => {
    if (page.name === "starting") {
      startApp().then((outcome) => (current.page = pageAfterStart(outcome)));
    } else {
      // Marker for the Android smoke test in CI (scripts/android-smoke-test.sh).
      console.info("mentalibra:start-screen-rendered");
    }
  });
</script>

{#if page.name === "setup"}
  <SetupPage />
{:else if page.name === "join"}
  <JoinPage />
{:else if page.name === "restore"}
  <RestorePage />
{:else if page.name === "unlock"}
  <UnlockPage />
{:else if page.name === "storageProblem"}
  <StorageProblemPage problem={page.problem} />
{:else if page.name === "recoverySheet"}
  <RecoverySheetPage
    onverified={async () =>
      (current.page = await pageAfterSetup(page.household))}
  />
{:else if page.name === "wakeStep"}
  <WakePage ondone={leaveSetup} />
{:else if page.name !== "starting"}
  <AppFrame
    page={page.name}
    privateOpen={privateArea.open}
    onopen={openFramed}
    onlock={lockPrivate}
  >
    {#if page.name === "today"}
      <TodayPage
        household={page.household}
        onbackup={() => openFramed("backup")}
      />
    {:else if page.name === "tasks"}
      <TasksPage
        household={page.household}
        begin={linked.task}
        onopenlist={(list) => follow("lists", { list })}
      />
    {:else if page.name === "calendar"}
      <CalendarPage household={page.household} />
    {:else if page.name === "lists"}
      <ListsPage
        household={page.household}
        begin={linked.list}
        onopentask={(taskId, filter) =>
          follow("tasks", { task: { taskId, filter } })}
      />
    {:else if page.name === "more"}
      <MorePage onopen={openFramed} />
    {:else if page.name === "responsibilities"}
      <ResponsibilitiesPage household={page.household} />
    {:else if page.name === "routines"}
      <RoutinesPage household={page.household} />
    {:else if page.name === "weekPlan"}
      <WeekPlanPage household={page.household} />
    {:else if page.name === "birthdays"}
      <BirthdaysPage
        household={page.household}
        oncalendar={() => openFramed("calendar")}
      />
    {:else if page.name === "sizes"}
      <SizesPage household={page.household} />
    {:else if page.name === "settings"}
      <SettingsPage />
    {:else if page.name === "feeds"}
      <FeedsPage
        household={page.household}
        onbackground={() => openFramed("background")}
      />
    {:else if page.name === "background"}
      <BackgroundPage household={page.household} />
    {:else if page.name === "wake"}
      <WakePage />
    {:else if page.name === "household"}
      <HouseholdPage
        household={page.household}
        ondevices={() => openFramed("pairing")}
      />
    {:else if page.name === "private"}
      <PrivatePage />
    {:else if page.name === "vault"}
      <VaultPage household={page.household} />
    {:else if page.name === "pairing"}
      <PairingPage />
    {:else if page.name === "newSheet"}
      <RecoverySheetPage onverified={() => openFramed("today")} />
    {:else if page.name === "backup"}
      <BackupPage
        household={page.household}
        onnewsheet={() => openFramed("newSheet")}
      />
    {/if}
  </AppFrame>
{/if}

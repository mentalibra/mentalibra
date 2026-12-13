<script lang="ts">
  import { resolve } from "$app/paths";
  import {
    cancel,
    isPermissionGranted,
    pending,
    requestPermission,
    Schedule,
    sendNotification,
  } from "@tauri-apps/plugin-notification";
  import { pickLocale, t } from "#lib/i18n.ts";
  import {
    planTestReminders,
    reminderStatus,
    type TestReminder,
  } from "#lib/spike/reminders.ts";

  const STORAGE_KEY = "reminder-test-plan";
  const locale = pickLocale(navigator.language);
  const statusKey = {
    waiting: "statusWaiting",
    due: "statusDue",
    missing: "statusMissing",
  } as const;

  let granted = $state<boolean | null>(null);
  let plan = $state<TestReminder[]>(
    JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "[]"),
  );
  let pendingIds = $state<number[]>([]);
  let now = $state(Date.now());
  let error = $state("");

  const time = (ms: number) =>
    new Date(ms).toLocaleString(locale, {
      weekday: "short",
      hour: "2-digit",
      minute: "2-digit",
    });

  async function refresh() {
    now = Date.now();
    try {
      granted = await isPermissionGranted();
      pendingIds = (await pending()).map((p) => p.id);
    } catch (e) {
      error = String(e);
    }
  }

  $effect(() => {
    refresh();
    const timer = setInterval(refresh, 30_000);
    return () => clearInterval(timer);
  });

  async function allow() {
    granted = (await requestPermission()) === "granted";
  }

  async function start() {
    error = "";
    try {
      await cancel(plan.map((r) => r.id));
      plan = planTestReminders(Date.now());
      localStorage.setItem(STORAGE_KEY, JSON.stringify(plan));
      for (const reminder of plan) {
        sendNotification({
          id: reminder.id,
          title: t(locale, "reminderTitle"),
          body: `${reminder.label} · ${t(locale, "plannedFor")} ${time(reminder.at)}`,
          // allowWhileIdle: fire in Doze (setExactAndAllowWhileIdle).
          schedule: Schedule.at(new Date(reminder.at), false, true),
        });
      }
      await refresh();
    } catch (e) {
      error = String(e);
    }
  }

  async function stop() {
    await cancel(plan.map((r) => r.id));
    plan = [];
    localStorage.removeItem(STORAGE_KEY);
    await refresh();
  }
</script>

<main>
  <p><a href={resolve("/")}>← {t(locale, "back")}</a></p>
  <h1>{t(locale, "reminderTest")}</h1>
  <p class="lead">{t(locale, "reminderTestIntro")}</p>

  {#if granted === false}
    <p>{t(locale, "notificationsBlocked")}</p>
    <button onclick={allow}>{t(locale, "allowNotifications")}</button>
  {/if}

  <section>
    <button onclick={start} disabled={!granted}>
      {t(locale, "startTest")}
    </button>
    {#if plan.length}
      <button onclick={stop}>{t(locale, "cancelTest")}</button>
    {/if}
  </section>

  {#if plan.length}
    <ul>
      {#each plan as reminder (reminder.id)}
        <li>
          <strong>{reminder.label}</strong> · {t(locale, "plannedFor")}
          {time(reminder.at)} · {t(
            locale,
            statusKey[reminderStatus(reminder, pendingIds, now)],
          )}
        </li>
      {/each}
    </ul>
  {/if}

  {#if error}
    <p class="error">{error}</p>
  {/if}
</main>

<style>
  :root {
    font-family: system-ui, sans-serif;
    color: #1f2a2e;
    background: #f6f5f1;
  }

  main {
    max-width: 36rem;
    margin: 0 auto;
    padding: 2rem 1.25rem;
  }

  a {
    color: inherit;
  }

  h1 {
    font-weight: 600;
    font-size: 1.5rem;
    margin: 0 0 0.5rem;
  }

  section {
    margin-top: 1.5rem;
    display: flex;
    gap: 0.5rem;
  }

  ul {
    margin-top: 1.5rem;
    line-height: 1.6;
  }

  button {
    font: inherit;
    padding: 0.5rem 1rem;
    border-radius: 0.4rem;
    border: 1px solid currentColor;
    background: transparent;
    color: inherit;
  }

  .error {
    color: #a33b2f;
  }

  @media (prefers-color-scheme: dark) {
    :root {
      color: #e8eaea;
      background: #161a1c;
    }
  }
</style>

<script lang="ts">
  import { privateArea } from "#lib/household/private-area.svelte.ts";
  import PrivatePinForm from "#lib/household/PrivatePinForm.svelte";
  import type { CodeLine } from "#lib/household/recovery.ts";
  import SheetSteps from "#lib/household/SheetSteps.svelte";
  import { pickLocale, t } from "#lib/i18n.ts";
  import {
    createPersonalSheet,
    problemAfterPersonalLine,
    verifyPersonalSheet,
  } from "./backup.ts";

  type Props = { onverified: () => void; oncancel: () => void };

  /** The sheet that opens the private area in the backups, and nothing else. */
  let { onverified, oncancel }: Props = $props();

  const locale = pickLocale(navigator.language);

  async function create() {
    const outcome = await createPersonalSheet();
    if (outcome.kind === "Drawn") return outcome.value;
    privateArea.open = false;
    return null;
  }

  async function verify(line: CodeLine) {
    const outcome = await verifyPersonalSheet(line);
    if (outcome.kind === "PrivateAreaLocked") privateArea.open = false;
    return problemAfterPersonalLine(outcome);
  }
</script>

<SheetSteps
  texts={{
    title: "personalSheetTitle",
    purpose: "personalSheetPurpose",
    create: "createPersonalSheet",
    keepSafe: "personalSheetKeepSafe",
    testTitle: "personalSheetTest",
  }}
  {create}
  {verify}
  {onverified}
  {oncancel}
  isBlocked={!privateArea.open}
>
  {#if !privateArea.open}
    <p>{t(locale, "personalSheetLocked")}</p>
    <PrivatePinForm />
  {/if}
</SheetSteps>

<script lang="ts">
  import {
    createRecoverySheet,
    problemAfterLine,
    verifyTestLine,
    type CodeLine,
  } from "./recovery.ts";
  import SheetSteps from "./SheetSteps.svelte";

  /** `onverified`: the sheet is copied and works. */
  let { onverified }: { onverified: () => void } = $props();

  const verify = async (line: CodeLine) =>
    problemAfterLine(await verifyTestLine(line));
</script>

<SheetSteps
  texts={{
    title: "sheetTitle",
    purpose: "sheetPurpose",
    create: "createSheet",
    keepSafe: "sheetKeepSafe",
    testTitle: "testLineTitle",
  }}
  create={createRecoverySheet}
  {verify}
  {onverified}
/>

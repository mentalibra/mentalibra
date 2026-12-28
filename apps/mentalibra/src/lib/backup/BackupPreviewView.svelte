<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { momentText, privatePartText, type BackupPreview } from "./backup.ts";

  let { preview }: { preview: BackupPreview } = $props();

  const locale = pickLocale(navigator.language);
</script>

<dl>
  <dt>{t(locale, "sheetHousehold")}</dt>
  <dd>{preview.household_name}</dd>
  <dt>{t(locale, "backupSavedAt")}</dt>
  <dd>{momentText(locale, preview.saved_at)}</dd>
  <dt>{t(locale, "backupSavedBy")}</dt>
  <dd>{preview.saved_by_device} ({preview.saved_by_member})</dd>
  <dt>{t(locale, "backupPeople")}</dt>
  <dd>{preview.members.map((member) => member.name).join(", ")}</dd>
</dl>
{#if preview.is_disputed}
  <p role="alert">{t(locale, "backupDisputed")}</p>
{/if}
<p>{t(locale, "backupMayBeOutdated")}</p>
<p>{privatePartText(locale, preview)}</p>
<p>{t(locale, "backupNotIncluded")}</p>

<style>
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.2rem 1rem;
    margin: 1.25rem 0 0;
  }

  dt {
    font-weight: 600;
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>

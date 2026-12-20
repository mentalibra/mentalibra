<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { qrPath, type Invitation } from "./pairing.ts";

  let { invitation }: { invitation: Invitation } = $props();

  const locale = pickLocale(navigator.language);
  const QUIET_ZONE = 4;
  const side = $derived(invitation.qr_image.size + 2 * QUIET_ZONE);
  const validUntil = $derived(
    new Date(invitation.expires_at.unix_millis).toLocaleTimeString(locale, {
      hour: "2-digit",
      minute: "2-digit",
    }),
  );
</script>

<h2>{t(locale, "invitationTitle")}</h2>
<p>{t(locale, "invitationIntro")}</p>
<svg
  viewBox={`${-QUIET_ZONE} ${-QUIET_ZONE} ${side} ${side}`}
  shape-rendering="crispEdges"
  role="img"
  aria-label={t(locale, "qrCode")}
>
  <path d={qrPath(invitation.qr_image)} />
</svg>
<p class="code">{invitation.invitation_code}</p>
<p>{t(locale, "invitationValid").replace("{time}", validUntil)}</p>

<style>
  h2 {
    font-size: 1.25rem;
    margin: 2rem 0 0;
  }

  /* Cameras need dark modules on a light ground, in the dark theme too. */
  svg {
    display: block;
    width: min(100%, 16rem);
    margin-top: 1rem;
    background: #ffffff;
    fill: #000000;
  }

  .code {
    font-family: ui-monospace, monospace;
    font-size: 1.15rem;
    overflow-wrap: anywhere;
    user-select: all;
  }
</style>

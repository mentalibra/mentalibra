<script lang="ts">
  import { resolve } from "$app/paths";
  import { invoke } from "@tauri-apps/api/core";
  import { pickLocale, t } from "#lib/i18n.ts";

  type Benchmark = {
    load_ms: number;
    frames: number;
    min_ms: number;
    median_ms: number;
    max_ms: number;
    threads: number;
  };
  type Found = {
    duration_ms: number;
    coverage: number;
    bounds: [number, number, number, number] | null;
  };

  /** Longest side of the photo sent to the detector; the model works at 256 px. */
  const MAX_SIDE = 640;

  const locale = pickLocale(navigator.language);
  let benchmark = $state<Benchmark | null>(null);
  let found = $state<Found | null>(null);
  let photoUrl = $state("");
  let busy = $state(false);
  let error = $state("");

  async function runBenchmark() {
    error = "";
    busy = true;
    try {
      benchmark = await invoke<Benchmark>("scan_spike_benchmark", {
        frames: 20,
      });
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function pickPhoto(event: Event) {
    const file = (event.target as HTMLInputElement).files?.[0];
    if (!file) return;
    error = "";
    found = null;
    busy = true;
    try {
      const bitmap = await createImageBitmap(file);
      const scale = Math.min(
        1,
        MAX_SIDE / Math.max(bitmap.width, bitmap.height),
      );
      const width = Math.max(1, Math.round(bitmap.width * scale));
      const height = Math.max(1, Math.round(bitmap.height * scale));
      const canvas = document.createElement("canvas");
      canvas.width = width;
      canvas.height = height;
      const context = canvas.getContext("2d");
      if (!context) throw new Error("no canvas");
      context.drawImage(bitmap, 0, 0, width, height);
      const rgba = context.getImageData(0, 0, width, height).data;
      const rgb = new Array<number>(width * height * 3);
      for (let i = 0, j = 0; i < rgba.length; i += 4, j += 3) {
        rgb[j] = rgba[i];
        rgb[j + 1] = rgba[i + 1];
        rgb[j + 2] = rgba[i + 2];
      }
      if (photoUrl) URL.revokeObjectURL(photoUrl);
      photoUrl = URL.createObjectURL(file);
      found = await invoke<Found>("scan_spike_detect", { rgb, width, height });
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  const ms = (value: number) => `${value.toFixed(0)} ms`;
</script>

<main>
  <p><a href={resolve("/")}>← {t(locale, "back")}</a></p>
  <h1>{t(locale, "scanTest")}</h1>
  <p class="lead">{t(locale, "scanTestIntro")}</p>

  <section>
    <button onclick={runBenchmark} disabled={busy}>
      {busy ? t(locale, "measuring") : t(locale, "runBenchmark")}
    </button>
    {#if benchmark}
      <dl>
        <dt>{t(locale, "loadTime")}</dt>
        <dd>{benchmark.load_ms} ms</dd>
        <dt>{t(locale, "perFrame")}</dt>
        <dd>
          {ms(benchmark.min_ms)} / {ms(benchmark.median_ms)} / {ms(
            benchmark.max_ms,
          )}
        </dd>
        <dt>{t(locale, "cpuThreads")}</dt>
        <dd>{benchmark.threads}</dd>
      </dl>
    {/if}
  </section>

  <section>
    <label for="photo">{t(locale, "pickPhoto")}</label>
    <input
      id="photo"
      type="file"
      accept="image/*"
      onchange={pickPhoto}
      disabled={busy}
    />
    {#if found}
      <p>
        {#if found.bounds}
          {t(locale, "documentArea")}: {(found.coverage * 100).toFixed(0)} % · {ms(
            found.duration_ms,
          )}
        {:else}
          {t(locale, "noDocument")} · {ms(found.duration_ms)}
        {/if}
      </p>
      <div class="photo">
        <img src={photoUrl} alt="" />
        {#if found.bounds}
          <div
            class="box"
            style:left="{found.bounds[0] * 100}%"
            style:top="{found.bounds[1] * 100}%"
            style:width="{(found.bounds[2] - found.bounds[0]) * 100}%"
            style:height="{(found.bounds[3] - found.bounds[1]) * 100}%"
          ></div>
        {/if}
      </div>
    {/if}
  </section>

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
    margin-top: 1.75rem;
  }

  label {
    display: block;
    font-weight: 600;
    margin-bottom: 0.4rem;
  }

  button {
    font: inherit;
    padding: 0.5rem 1rem;
    border-radius: 0.4rem;
    border: 1px solid currentColor;
    background: transparent;
    color: inherit;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.3rem 1rem;
  }

  dd {
    margin: 0;
  }

  .photo {
    position: relative;
    display: inline-block;
    max-width: 100%;
  }

  .photo img {
    display: block;
    max-width: 100%;
  }

  .box {
    position: absolute;
    border: 3px solid #2f8f5b;
    box-sizing: border-box;
  }

  .error {
    color: #a33b2f;
    word-break: break-word;
  }

  @media (prefers-color-scheme: dark) {
    :root {
      color: #e8eaea;
      background: #161a1c;
    }
  }
</style>

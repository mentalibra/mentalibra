<script lang="ts">
  import { resolve } from "$app/paths";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { pickLocale, t } from "#lib/i18n.ts";
  import {
    batteryLevel,
    modelPresets,
    toWhisperSamples,
  } from "#lib/spike/audio.ts";

  type Info = {
    llm: boolean;
    stt: boolean;
    threads: number;
    rss_mb: number | null;
    models: string[];
  };
  type LlmReport = {
    load_ms: number;
    prompt_tokens: number;
    prompt_per_second: number;
    generated_tokens: number;
    generated_per_second: number;
    rss_mb: number | null;
    text: string;
  };
  type SttReport = {
    load_ms: number;
    audio_ms: number;
    processing_ms: number;
    real_time_factor: number;
    rss_mb: number | null;
    text: string;
    word_error_rate: number | null;
    threads: number;
    audio_ctx: number;
  };
  type Progress = {
    file: string;
    done: number;
    total: number | null;
    attempt: number;
    waiting_s: number | null;
    last_error: string | null;
  };

  // Same ten sentences as mentalibra_ai::sentences (made-up names).
  const sentences = [
    "Am Dienstag um halb vier hat Mia einen Termin beim Kinderarzt.",
    "Bitte denk daran, Milch, Haferflocken und Windeln einzukaufen.",
    "Die Elternsprechstunde in der Grundschule ist am zwölften März.",
    "Kannst du morgen früh den Müll rausbringen?",
    "Der Zahnarzttermin wurde auf Donnerstag um neun Uhr verschoben.",
    "Für den Kindergeburtstag brauchen wir noch zwanzig Luftballons.",
    "Die Steuererklärung muss bis Ende Juli beim Finanzamt sein.",
    "Ich hole Jonas heute um fünf Uhr von der Kita ab.",
    "Wir sollten die Winterreifen vor dem ersten Schnee wechseln lassen.",
    "Oma kommt am Wochenende zu Besuch und bleibt bis Sonntagabend.",
  ];

  const locale = pickLocale(navigator.language);
  let info = $state<Info | null>(null);
  let error = $state("");
  let busy = $state(false);
  let progress = $state<Progress | null>(null);
  let customUrl = $state("");
  let customFile = $state("");

  let llmModel = $state("");
  let prompt = $state(
    "Schreibe eine kurze, freundliche Erinnerung an Jonas, dass er morgen früh den Müll rausbringt.",
  );
  let maxTokens = $state(128);
  let repeat = $state(false);
  let llmReport = $state<LlmReport | null>(null);
  let llmRuns = $state(0);
  let batteryDrop = $state<string | null>(null);

  let sttModel = $state("");
  // Fit Whisper's 30 s window to the sentence (much faster for short audio).
  let fitWindow = $state(true);
  let recorder: MediaRecorder | null = null;
  let recordingIndex = $state<number | null>(null);
  let sttReports = $state<(SttReport | null)[]>(sentences.map(() => null));

  const llmModels = $derived(
    info?.models.filter((m) => m.endsWith(".gguf")) ?? [],
  );
  const sttModels = $derived(
    info?.models.filter((m) => m.endsWith(".bin")) ?? [],
  );
  const averageWer = $derived.by(() => {
    const done = sttReports.filter(
      (r): r is SttReport => r?.word_error_rate != null,
    );
    if (done.length === 0) return null;
    return (
      done.reduce((sum, r) => sum + (r.word_error_rate ?? 0), 0) / done.length
    );
  });

  async function refresh() {
    try {
      info = await invoke<Info>("ai_spike_info");
      if (!llmModel) llmModel = llmModels[0] ?? "";
      if (!sttModel) sttModel = sttModels[0] ?? "";
    } catch (e) {
      error = String(e);
    }
  }

  $effect(() => {
    refresh();
    const unlisten = listen<Progress>(
      "ai-spike-download",
      (event) => (progress = event.payload),
    );
    return () => {
      unlisten.then((stop) => stop());
    };
  });

  async function download(url: string, file: string) {
    error = "";
    busy = true;
    // Show at once that something happens: the first bytes can take a while.
    progress = {
      file,
      done: 0,
      total: null,
      attempt: 1,
      waiting_s: null,
      last_error: null,
    };
    try {
      await invoke("ai_spike_download", { url, file });
      await refresh();
      // Select what was just downloaded, not the model picked before.
      if (file.endsWith(".gguf")) llmModel = file;
      if (file.endsWith(".bin")) sttModel = file;
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
      progress = null;
    }
  }

  async function runLlm() {
    error = "";
    busy = true;
    llmRuns = 0;
    batteryDrop = null;
    const startLevel = await batteryLevel();
    const started = Date.now();
    try {
      do {
        llmReport = await invoke<LlmReport>("ai_spike_llm", {
          file: llmModel,
          prompt,
          maxTokens,
          threads: null,
        });
        llmRuns++;
      } while (repeat && Date.now() - started < 5 * 60 * 1000);
      const endLevel = await batteryLevel();
      if (startLevel != null && endLevel != null) {
        const minutes = (Date.now() - started) / 60000;
        batteryDrop = `${((startLevel - endLevel) * 100).toFixed(0)} % / ${minutes.toFixed(1)} min`;
      }
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function startRecording(index: number) {
    error = "";
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const chunks: Blob[] = [];
      recorder = new MediaRecorder(stream);
      recorder.ondataavailable = (event) => chunks.push(event.data);
      recorder.onstop = async () => {
        stream.getTracks().forEach((track) => track.stop());
        await transcribe(index, new Blob(chunks, { type: recorder?.mimeType }));
      };
      recorder.start();
      recordingIndex = index;
    } catch (e) {
      error = String(e);
    }
  }

  function stopRecording() {
    recorder?.stop();
    recordingIndex = null;
  }

  async function transcribe(index: number, blob: Blob) {
    busy = true;
    try {
      const samples = Array.from(await toWhisperSamples(blob));
      sttReports[index] = await invoke<SttReport>("ai_spike_stt", {
        file: sttModel,
        samples,
        reference: sentences[index],
        threads: null,
        fitWindow,
      });
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  const percent = (value: number) => `${(value * 100).toFixed(0)} %`;
  const mb = (bytes: number) => `${(bytes / 1048576).toFixed(0)} MB`;
</script>

<main>
  <p><a href={resolve("/")}>← {t(locale, "back")}</a></p>
  <h1>{t(locale, "aiTest")}</h1>
  <p class="lead">{t(locale, "aiTestIntro")}</p>

  {#if info}
    <section>
      <h2>{t(locale, "thisBuild")}</h2>
      <dl>
        <dt>{t(locale, "languageModel")}</dt>
        <dd>{info.llm ? t(locale, "available") : t(locale, "notInBuild")}</dd>
        <dt>{t(locale, "speechRecognition")}</dt>
        <dd>{info.stt ? t(locale, "available") : t(locale, "notInBuild")}</dd>
        <dt>{t(locale, "cpuThreads")}</dt>
        <dd>{info.threads}</dd>
        <dt>{t(locale, "models")}</dt>
        <dd>
          {info.models.length ? info.models.join(", ") : t(locale, "none")}
        </dd>
      </dl>
    </section>

    <section>
      <h2>{t(locale, "download")}</h2>
      {#each modelPresets.filter( (p) => (p.kind === "llm" ? info?.llm : info?.stt) ) as preset (preset.file)}
        <p>
          <button
            onclick={() => download(preset.url, preset.file)}
            disabled={busy}
          >
            {preset.label}
          </button>
        </p>
      {/each}
      <label for="custom-url">{t(locale, "customModel")}</label>
      <input id="custom-url" bind:value={customUrl} placeholder="https://…" />
      <input
        bind:value={customFile}
        placeholder="model.gguf"
        aria-label="file name"
      />
      <button
        onclick={() => download(customUrl, customFile)}
        disabled={busy || !customUrl || !customFile}
      >
        {t(locale, "download")}
      </button>
      {#if progress}
        <p>
          {t(locale, "downloading")}
          {progress.file}: {mb(progress.done)}{progress.total
            ? ` / ${mb(progress.total)}`
            : ""}
          {#if progress.attempt > 1}
            · {t(locale, "attempt")} {progress.attempt}
          {/if}
        </p>
        {#if progress.waiting_s != null}
          <p class="meta">
            {progress.last_error} · {t(locale, "retryIn")}
            {progress.waiting_s} s
          </p>
        {/if}
      {/if}
    </section>

    {#if info.llm}
      <section>
        <h2>{t(locale, "languageModel")}</h2>
        <label for="llm-model">{t(locale, "model")}</label>
        <select id="llm-model" bind:value={llmModel}>
          {#each llmModels as model (model)}
            <option value={model}>{model}</option>
          {/each}
        </select>
        <label for="prompt">{t(locale, "prompt")}</label>
        <textarea id="prompt" rows="3" bind:value={prompt}></textarea>
        <label for="max-tokens">{t(locale, "maxTokens")}</label>
        <input
          id="max-tokens"
          type="number"
          min="1"
          max="512"
          bind:value={maxTokens}
        />
        <label class="inline">
          <input type="checkbox" bind:checked={repeat} />
          {t(locale, "repeatFiveMinutes")}
        </label>
        <button onclick={runLlm} disabled={busy || !llmModel}>
          {busy ? t(locale, "running") : t(locale, "run")}
        </button>
        {#if llmReport}
          <dl>
            <dt>{t(locale, "loadTime")}</dt>
            <dd>{llmReport.load_ms} ms</dd>
            <dt>{t(locale, "promptSpeed")}</dt>
            <dd>
              {llmReport.prompt_per_second.toFixed(1)} ({llmReport.prompt_tokens})
            </dd>
            <dt>{t(locale, "generationSpeed")}</dt>
            <dd>
              {llmReport.generated_per_second.toFixed(1)} ({llmReport.generated_tokens})
            </dd>
            <dt>{t(locale, "memoryUse")}</dt>
            <dd>{llmReport.rss_mb ?? "–"} MB</dd>
            <dt>{t(locale, "runs")}</dt>
            <dd>{llmRuns}</dd>
            {#if batteryDrop}
              <dt>{t(locale, "battery")}</dt>
              <dd>−{batteryDrop}</dd>
            {/if}
          </dl>
          <p class="output">{llmReport.text}</p>
        {/if}
      </section>
    {/if}

    {#if info.stt}
      <section>
        <h2>{t(locale, "speechRecognition")}</h2>
        <label for="stt-model">{t(locale, "model")}</label>
        <select id="stt-model" bind:value={sttModel}>
          {#each sttModels as model (model)}
            <option value={model}>{model}</option>
          {/each}
        </select>
        <label class="inline">
          <input type="checkbox" bind:checked={fitWindow} />
          {t(locale, "fitWindow")}
        </label>
        <ol>
          {#each sentences as sentence, index (sentence)}
            {@const report = sttReports[index]}
            <li>
              <p>{sentence}</p>
              {#if recordingIndex === index}
                <button onclick={stopRecording}>{t(locale, "stop")}</button>
              {:else}
                <button
                  onclick={() => startRecording(index)}
                  disabled={busy || recordingIndex !== null || !sttModel}
                >
                  {t(locale, "record")}
                </button>
              {/if}
              {#if report}
                <p class="output">{t(locale, "heard")}: {report.text}</p>
                <p class="meta">
                  {t(locale, "errorRate")}: {percent(
                    report.word_error_rate ?? 0,
                  )} ·
                  {t(locale, "realTime")}: {report.real_time_factor.toFixed(2)} ·
                  {t(locale, "loadTime")}: {report.load_ms} ms · {report.rss_mb ??
                    "–"} MB · {report.threads}
                  {t(locale, "threadsShort")} · {t(locale, "window")}
                  {report.audio_ctx}
                </p>
              {/if}
            </li>
          {/each}
        </ol>
        {#if averageWer != null}
          <p>
            <strong>
              {t(locale, "average")}
              {t(locale, "errorRate")}: {percent(averageWer)}
            </strong>
          </p>
        {/if}
      </section>
    {/if}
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

  h2 {
    font-size: 1.1rem;
    margin: 0 0 0.5rem;
  }

  section {
    margin-top: 1.75rem;
  }

  label {
    display: block;
    font-weight: 600;
    margin: 0.75rem 0 0.3rem;
  }

  label.inline {
    font-weight: normal;
  }

  textarea,
  input:not([type="checkbox"]),
  select {
    display: block;
    width: 100%;
    box-sizing: border-box;
    font: inherit;
    padding: 0.5rem;
    margin-bottom: 0.4rem;
    border: 1px solid #b9c0c2;
    border-radius: 0.4rem;
    background: transparent;
    color: inherit;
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

  .output {
    white-space: pre-wrap;
  }

  .meta {
    font-size: 0.85rem;
    color: #6b7579;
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

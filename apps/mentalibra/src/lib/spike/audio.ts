/** Sample rate Whisper expects. */
export const WHISPER_RATE = 16000;

/** Mixes channels down to mono by averaging. */
export function toMono(channels: Float32Array[]): Float32Array {
  if (channels.length === 0) return new Float32Array();
  const length = Math.min(...channels.map((c) => c.length));
  const mono = new Float32Array(length);
  for (const channel of channels) {
    for (let i = 0; i < length; i++) mono[i] += channel[i] / channels.length;
  }
  return mono;
}

/** Decodes a recording and resamples it to 16 kHz mono for Whisper. */
export async function toWhisperSamples(blob: Blob): Promise<Float32Array> {
  const decoded = await new AudioContext().decodeAudioData(
    await blob.arrayBuffer(),
  );
  const length = Math.ceil(decoded.duration * WHISPER_RATE);
  const offline = new OfflineAudioContext(
    decoded.numberOfChannels,
    length,
    WHISPER_RATE,
  );
  const source = offline.createBufferSource();
  source.buffer = decoded;
  source.connect(offline.destination);
  source.start();
  const rendered = await offline.startRendering();
  const channels = Array.from({ length: rendered.numberOfChannels }, (_, i) =>
    rendered.getChannelData(i),
  );
  return toMono(channels);
}

/** Battery level 0..1 if the WebView offers the Battery Status API. */
export async function batteryLevel(): Promise<number | null> {
  const nav = navigator as Navigator & {
    getBattery?: () => Promise<{ level: number }>;
  };
  if (!nav.getBattery) return null;
  try {
    return (await nav.getBattery()).level;
  } catch {
    return null;
  }
}

/** Model downloads offered on the AI test page. */
export const modelPresets = [
  {
    kind: "llm",
    label: "Qwen3.5 2B (Q4_K_M, ~1.3 GB)",
    url: "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/main/Qwen3.5-2B-Q4_K_M.gguf",
    file: "Qwen3.5-2B-Q4_K_M.gguf",
  },
  {
    kind: "llm",
    label: "Qwen3.5 4B (Q4_K_M, ~2.7 GB)",
    url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf",
    file: "Qwen3.5-4B-Q4_K_M.gguf",
  },
  {
    kind: "stt",
    label: "Whisper base (~150 MB)",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin",
    file: "ggml-base.bin",
  },
  {
    kind: "stt",
    label: "Whisper small (~490 MB)",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin",
    file: "ggml-small.bin",
  },
  {
    kind: "stt",
    label: "Whisper large-v3-turbo q5_0 (~580 MB)",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
    file: "ggml-large-v3-turbo-q5_0.bin",
  },
] as const;

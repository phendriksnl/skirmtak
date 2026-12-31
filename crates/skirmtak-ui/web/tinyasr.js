// One worker per listening session; reuse the model across transmissions.
// TinyASR file ABI: https://github.com/dkaraush/tinyasr (Apache-2.0).
const base = "https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/";

async function asset(path, digest) {
  const response = await fetch(base + path, {
    integrity: "sha256-" + digest, credentials: "omit", referrerPolicy: "no-referrer",
    cache: "force-cache"
  });
  if (!response.ok) throw Error(path);
  if (!path.endsWith(".gz")) return response.arrayBuffer();
  return new Response(response.body.pipeThrough(new DecompressionStream("gzip"))).arrayBuffer();
}

async function load() {
  const [wasm, model, vad] = await Promise.all([
    asset("web/tinyasr.wasm", "/q9nT4W2b/gCQzl/PBDxA9Xu+S/64ndJBgHqRa8usOc="),
    asset("models/nl-sv-no-da-is-af.tzf.gz", "85U+E7mGBxwR/DM65tnKlz/Apn6TZPtSA+SscILo0jQ="),
    asset("models/silero_vad.onnx.gz", "T0/QlPfQWoUtA3xcGQyR/SwLhwR/T3iNpjrXMi5/vBM=")
  ]);
  const {instance} = await WebAssembly.instantiate(wasm, {env: {now: () => performance.now() / 1000}});
  const x = instance.exports;
  function copy(bytes) {
    const p = x.tinyasr_alloc(bytes.byteLength);
    new Uint8Array(x.memory.buffer, p, bytes.byteLength).set(new Uint8Array(bytes));
    return p;
  }
  const err = x.tinyasr_alloc(512);
  const m = copy(model), v = copy(vad);
  const models = x.tinyasr_load(m, model.byteLength, v, vad.byteLength, err, 512);
  x.tinyasr_dealloc(m, model.byteLength);
  x.tinyasr_dealloc(v, vad.byteLength);
  if (!models) throw Error("model");
  const language = copy(new TextEncoder().encode("nl\0"));
  const chunk = 80000; // five seconds at 16 kHz
  const ptr = x.tinyasr_alloc(chunk * 4);
  return {x, models, language, err, chunk, ptr};
}

let engine;
async function transcribe(pcm) {
  const {x, models, language, err, chunk, ptr} = await (engine ??= load());
  const file = x.tinyasr_file_new(models, language, 4, err, 512);
  if (!file) throw Error("decoder");
  const decoder = new TextDecoder();
  let text = "";
  function drain() {
    for (let p; (p = x.tinyasr_file_next(file));) {
      const bytes = new Uint8Array(x.memory.buffer);
      const words = JSON.parse(decoder.decode(bytes.subarray(p, bytes.indexOf(0, p))));
      for (const word of words) {
        if (text && !word.join && !word.text.startsWith("\n") && !text.endsWith("\n")) text += " ";
        text += word.text;
      }
    }
  }
  for (let i = 0; i < pcm.length; i += chunk) {
    postMessage({status: `Spraak herkennen… ${Math.floor(100 * i / pcm.length)}%`});
    const samples = pcm.subarray(i, i + chunk);
    new Float32Array(x.memory.buffer, ptr, samples.length).set(samples);
    x.tinyasr_file_push(file, ptr, samples.length);
    drain();
  }
  x.tinyasr_file_finish(file);
  drain();
  x.tinyasr_file_free(file);
  postMessage({text: text.trim()});
}

onmessage = ({data}) => transcribe(data).catch(() => {
  postMessage({error: "TinyASR kon het model of de audio niet verwerken. Controleer de verbinding met GitHub en probeer opnieuw."});
});

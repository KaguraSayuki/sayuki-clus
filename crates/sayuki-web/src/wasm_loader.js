// The loader of SayukiClus pages that compute (crates/sayuki-web/src/page_wasm.rs).
// It decodes the module the page carries as base64, instantiates it with no
// imports, and makes calls into crates/sayuki-wasm by its protocol: copy the
// call's name and JSON request into buffers from sayuki_alloc, call sayuki_call,
// read the length-prefixed JSON answer, and give the buffer back with
// sayuki_free. Every answer is {ok: ...} or {error: "..."}.
//
// Instantiation is asynchronous because browsers refuse to compile a module of
// this size on the main thread synchronously. A call that traps (a panic in
// Rust) answers with an error and the next call starts from a fresh instance, so
// one bad request cannot leave the page with a broken module. The page decides
// nothing from what it sends: it shows the answers.
function sayukiWasm(base64, version) {
  if (!base64) {
    return { available: false, call: async () => ({ error: 'this build of SayukiClus has no wasm module' }) };
  }
  const bytes = Uint8Array.from(atob(base64), (char) => char.charCodeAt(0));
  const compiled = WebAssembly.compile(bytes);
  let instance = null;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  async function exports() {
    if (!instance) instance = await WebAssembly.instantiate(await compiled, {});
    return instance.exports;
  }
  function put(api, text) {
    const data = encoder.encode(text);
    const pointer = api.sayuki_alloc(data.length);
    new Uint8Array(api.memory.buffer, pointer, data.length).set(data);
    return [pointer, data.length];
  }
  async function call(name, request) {
    let api;
    try {
      api = await exports();
    } catch (error) {
      return { error: 'the wasm module could not load: ' + error.message };
    }
    try {
      const [namePointer, nameLength] = put(api, name);
      const [requestPointer, requestLength] = put(api, JSON.stringify(request));
      const answer = api.sayuki_call(namePointer, nameLength, requestPointer, requestLength);
      const length = new DataView(api.memory.buffer).getUint32(answer, true);
      const text = decoder.decode(new Uint8Array(api.memory.buffer, answer + 4, length));
      api.sayuki_free(answer, length + 4);
      return JSON.parse(text);
    } catch (error) {
      instance = null;
      return { error: 'the computation stopped: ' + error.message };
    }
  }
  // A module from another version would compute with other rules than the page
  // describes, so the page checks before its first call.
  const checked = call('version', {}).then((answer) =>
    answer.ok === version ? null : 'the wasm module is version ' + (answer.ok || '?') + ', the page ' + version);
  return {
    available: true,
    call: async (name, request) => {
      const problem = await checked;
      return problem ? { error: problem } : call(name, request);
    },
  };
}

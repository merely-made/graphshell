// Wasmtime's custom-fiber ABI. Each instance has its own single-threaded
// scheduler. JSPI preserves Wasm execution frames, not Rust's shadow stack:
// switch __stack_pointer as well. The word immediately below top is reserved
// for Wasmtime's RunResult pointer. Only enter trusted P7-built hosts here.
export async function instantiate(bytes) {
  if (!WebAssembly.Suspending || !WebAssembly.promising) {
    throw new Error('P7 requires JSPI (Node 24: --experimental-wasm-jspi)');
  }

  const fibers = new Map();
  let active = null;
  let switches = 0;

  function init(top, entry, arg) {
    if (fibers.has(top) || !top || (top & 15)) throw new Error('invalid fiber stack');
    fibers.set(top, { entry, arg, sp: top - 16 });
  }

  function swap(top) {
    const fiber = fibers.get(top);
    if (!fiber) throw new Error('unknown fiber');
    switches++;
    if (fiber === active) {
      // Suspend until a subsequent switch *to* this fiber.
      fiber.sp = sp.value;
      return new Promise(resolve => {
        fiber.resume = resolve;
        fiber.yield();
      });
    }

    if (fiber.started && !fiber.resume) throw new Error('fiber already running');
    const parent = active;
    const saved = sp.value;
    return new Promise((resolve, reject) => {
      function restore() {
        active = parent;
        sp.value = saved;
      }
      fiber.yield = () => { restore(); resolve(); };
      fiber.fail = error => { restore(); reject(error); };
      // Leave the JS import frame before starting or resuming Wasm.
      queueMicrotask(() => {
        active = fiber;
        sp.value = fiber.sp;
        if (fiber.resume) {
          const resume = fiber.resume;
          fiber.resume = null;
          resume();
        } else {
          fiber.started = true;
          enter(fiber.entry, fiber.arg, top).then(returned => {
            if (returned !== top || active !== fiber) throw new Error('invalid fiber return');
            fibers.delete(top);
            fiber.yield();
          }).catch(error => fiber.fail(error));
        }
      });
    });
  }

  const { instance, module } = await WebAssembly.instantiate(bytes, {
    env: {
      wasmtime_fiber_init: init,
      wasmtime_fiber_switch: new WebAssembly.Suspending(swap),
    },
  });
  const x = instance.exports;
  const sp = x.__stack_pointer;
  const enter = WebAssembly.promising(x.enter_fiber);
  const initial = sp.value;
  return {
    x,
    imports: WebAssembly.Module.imports(module),
    finish() {
      if (active || fibers.size || sp.value !== initial || !switches) {
        throw new Error('P7 did not exercise and unwind its fiber stacks');
      }
      return switches;
    },
  };
}

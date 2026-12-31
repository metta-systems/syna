// The portable messenger can hold a numeric wake token without owning JS objects.
const mounts = new Map();
const canvases = new WeakSet();
let nextId = 1;

// web-sys exposes integer getters which truncate subpixel pen contacts.
export const contactWidth = event => event.width;
export const contactHeight = event => event.height;

// A nonempty coalesced list already includes the latest sample.
export function coalesced(event) {
    return event.getCoalescedEvents?.() ?? [];
}

export function allocate() {
    return nextId++;
}

export function wake(id) {
    mounts.get(id)?.schedule();
}

export function detach(id) {
    mounts.get(id)?.dispose();
}

export function present(id, width, height, pixels) {
    const { canvas, context } = mounts.get(id);
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
    context.putImageData(new ImageData(pixels, width, height), 0, 0);
}

export function attach(id, canvas, callback) {
    if (canvases.has(canvas)) throw new Error("Canvas already mounted");
    const context = canvas.getContext("2d");
    if (!context) throw new Error("Canvas 2D unavailable");
    const listeners = new AbortController();
    const options = { signal: listeners.signal };
    let frame = null;
    let timer;
    let resolution;
    const captured = new Set();

    function schedule() {
        clearTimeout(timer);
        if (frame === null) {
            frame = requestAnimationFrame(() => {
                frame = null;
                deliver(null);
            });
        }
    }

    function deliver(event) {
        const { width, height } = canvas.getBoundingClientRect();
        // Negative closes the mount, zero requests a frame, infinity sleeps.
        // Pass the payload directly so Rust need not query a JS event for each edit.
        const access = event?.type === "syna-access";
        const deadline = callback(access ? null : event, width, height, devicePixelRatio,
            performance.now(), access ? event.detail : undefined);
        if (deadline < 0) {
            dispose();
            canvas.dispatchEvent(new Event("syna-close"));
        } else if (deadline === 0) schedule();
        else if (frame === null) {
            clearTimeout(timer);
            if (Number.isFinite(deadline)) {
                timer = setTimeout(schedule, Math.min(2147483647, deadline - performance.now()));
            }
        }
    }

    function input(event) {
        if (event instanceof PointerEvent) {
            if (event.type === "pointerleave" && captured.has(event.pointerId)) return;
            if (event.type === "pointerdown") {
                canvas.focus({ preventScroll: true });
                if (event.isTrusted) {
                    canvas.setPointerCapture(event.pointerId);
                    captured.add(event.pointerId);
                }
            } else if (event.type !== "pointermove") {
                captured.delete(event.pointerId);
            }
        } else if (event instanceof KeyboardEvent) {
            if (event.isComposing || event.key === "Tab") return;
            if (event.key === " " && !event.metaKey && !event.ctrlKey) event.preventDefault();
        }
        deliver(event);
    }

    function watchScale() {
        resolution = matchMedia(`(resolution: ${devicePixelRatio}dppx)`);
        resolution.addEventListener("change", watchScale, { once: true });
        schedule();
    }

    const observer = new ResizeObserver(schedule);
    function dispose() {
        if (!mounts.delete(id)) return;
        canvases.delete(canvas);
        listeners.abort();
        observer.disconnect();
        resolution.removeEventListener("change", watchScale);
        if (frame !== null) cancelAnimationFrame(frame);
        clearTimeout(timer);
        for (const id of captured) {
            if (canvas.hasPointerCapture(id)) canvas.releasePointerCapture(id);
        }
        callback(new Event("close"), 0, 0, 1, performance.now());
    }

    mounts.set(id, { canvas, context, schedule, dispose });
    canvases.add(canvas);
    for (const type of ["wheel", "syna-access", "focus", "blur", "keydown", "keyup", "pointerdown",
                        "pointermove", "pointerup", "pointercancel", "pointerleave"]) {
        canvas.addEventListener(type, input, options);
    }
    observer.observe(canvas);
    watchScale();
}

export function post(id, payload) {
    queueMicrotask(() => {
        mounts.get(id)?.canvas.dispatchEvent(new CustomEvent("syna-message", {
            detail: JSON.parse(payload)
        }));
    });
}

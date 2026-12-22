const request = window.requestAnimationFrame;
const tick = () => new Promise(resolve => request.call(window, resolve));

function check(condition, message) {
    if (!condition) throw Error(message);
}

async function until(predicate, message) {
    const deadline = performance.now() + 5000;
    while (!predicate()) {
        check(performance.now() < deadline, message);
        await tick();
    }
}

function insert(field, data) {
    const options = {inputType: "insertText", data, bubbles: true};
    if (field.dispatchEvent(new InputEvent("beforeinput", {...options, cancelable: true}))) {
        // Synthetic events have no browser default. Only emulate it if unhandled.
        field.setRangeText(data, field.selectionStart, field.selectionEnd, "end");
        field.dispatchEvent(new InputEvent("input", options));
    }
}

async function replace(field, start, end, text, expected) {
    field.setSelectionRange(start, end);
    field.dispatchEvent(new Event("select"));
    await tick();
    insert(field, text);
    await until(() => field.value === expected && field.selectionStart === start + text.length
        && field.selectionEnd === field.selectionStart,
        "replacement " + expected);
}

async function profile(field, canvas) {
    let dispatch = 0;
    let frames = 0;
    let callbacks = 0;
    // Keep the harness's refresh waits out of the callback sample.
    if (canvas) window.requestAnimationFrame = callback => request.call(window, timestamp => {
        const begin = performance.now();
        callback(timestamp);
        queueMicrotask(() => {
            void field.offsetWidth;
            frames += performance.now() - begin;
            callbacks++;
        });
    });
    try {
        for (let turn = -6; turn < 30; turn++) {
            if (turn === 0) dispatch = frames = callbacks = 0;
            const begin = performance.now();
            insert(field, "x");
            void field.offsetWidth;
            dispatch += performance.now() - begin;
            await tick();
            check(field.value === "Aé" + "x".repeat(turn + 7) + "B",
                "edit " + turn + " got " + field.value);
        }
    } finally {
        window.requestAnimationFrame = request;
    }
    check(!canvas || callbacks > 0, "missing canvas frame samples");
    return {dispatchMs: dispatch / 30, frameMsPerEdit: frames / 30, callbacks};
}

async function replay(root, canvas) {
    const field = root.querySelector("input");
    const submit = root.querySelector("button");
    const buttons = () => Array.from(root.querySelectorAll("button")).slice(1);
    field.focus();
    await tick();
    await replace(field, 0, field.value.length, "A😀B", "A😀B");
    await replace(field, 1, 3, "é", "AéB");
    const timing = await profile(field, canvas);
    check(document.activeElement === field, "edit focus");
    for (const [term, names] of [["text", ["Field Notes"]], ["audio", ["Beat Lab", "Mix Desk", "Wave Studio"]]]) {
        field.focus();
        await tick();
        await replace(field, 0, field.value.length, term, term);
        submit.focus();
        submit.click();
        await until(() => root.textContent.includes("Searching…"), "partial batch");
        const first = buttons()[0];
        check(buttons().length === 1, "partial count");
        await until(() => root.textContent.includes("Matches found · " + names.length), "sorted batch");
        check(buttons().at(-1) === first && field.isConnected, "lost identity");
        check(document.activeElement === submit, "submit focus");
        check(buttons().map(button => button.getAttribute("aria-label") || button.textContent).join() === names.join(), "order");
    }
    buttons().at(-1).click();
    await until(() => root.textContent.includes("Record and edit audio tracks."), "detail");
    return timing;
}

function bounds(root, viewport) {
    const origin = viewport.getBoundingClientRect();
    return Array.from(root.querySelectorAll("input,button"), control => {
        const rect = control.getBoundingClientRect();
        return [rect.x - origin.x, rect.y - origin.y, rect.width, rect.height];
    });
}

export async function compare(form, canvas) {
    const sections = document.querySelectorAll("section");
    const resize = width => sections.forEach(section => section.style.width = width + "px");
    resize(620);
    await until(() => canvas.previousElementSibling.querySelector("input"), "canvas proxy");
    const proxy = canvas.previousElementSibling;
    const native = await replay(form, false);
    const syna = await replay(proxy, true);
    const layout = {};
    for (const width of [620, 360]) {
        resize(width);
        await until(() => canvas.width === Math.round(width * devicePixelRatio), "resize " + width);
        await tick();
        const html = bounds(form, form);
        const ecs = bounds(proxy, canvas);
        check(html.length === 5 && ecs.length === 5, "control count");
        layout[width] = html[0].map((_, axis) => Math.max(...html.map((rect, index) =>
            Math.abs(rect[axis] - ecs[index][axis]))));
    }
    check(Math.max(...layout[620]) < 1, "desktop geometry " + layout[620]);
    sections.forEach(section => section.style.removeProperty("width"));
    return {devicePixelRatio, native, syna, maxDeltaXYWH: layout};
}

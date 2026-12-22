import { apps, load } from "./apps.js";

const canvas = document.querySelector("canvas");
const context = canvas.getContext("2d", {willReadFrequently: location.search === "?reference"});
const reference = location.search === "?reference";
const profile = location.search === "?profile";
const tick = () => new Promise(resolve => requestAnimationFrame(resolve));
const results = [];
const snapshots = [];
const originalScale = Object.getOwnPropertyDescriptor(window, "devicePixelRatio");

function check(ok, reason) {
    if (!ok) throw Error(reason);
}

async function until(test, reason) {
    const end = performance.now() + 5000;
    while (!test()) {
        check(performance.now() < end, reason);
        await tick();
    }
}

function viewport(width, height, scale = 1) {
    Object.defineProperty(window, "devicePixelRatio", {configurable:true, value:scale});
    canvas.style.width = width + "px";
    canvas.style.height = height + "px";
}

async function settle() {
    for (let i=0; i<3; i++) await tick();
}

function named(name) {
    return document.querySelector(`[aria-label="${name}"]`);
}

function focused(label) {
    check(document.activeElement === named(label),
        "Expected focus on " + label + ", got " + document.activeElement.getAttribute("aria-label"));
}

async function key(key, ctrlKey = false) {
    const target = document.activeElement;
    for (const type of ["keydown","keyup"]) {
        target.dispatchEvent(new KeyboardEvent(type, {key, ctrlKey, bubbles:true, cancelable:true}));
    }
    await settle();
}

async function insert(data) {
    document.activeElement.dispatchEvent(new InputEvent("beforeinput",
        {inputType:"insertText", data, cancelable:true}));
    await settle();
}

// Same inputs as examples/common/a2ui_search.rs. Retain the first streamed
// result by identity while the producer sorts the final batch.
async function search() {
    const query = named("Search by name or category");
    const submit = named("Search");
    const frames = [canvas.toDataURL()];
    for (const term of ["text","audio"]) {
        query.focus();
        await settle();
        await key("a",true);
        await insert(term);
        check(query.value === term, "query edit: " + query.value);
        submit.focus();
        submit.click();
        await until(() => document.body.textContent.includes("Searching…"), "missing partial batch");
        const first = named(term === "text" ? "Field Notes" : "Wave Studio");
        check(first && !named("Beat Lab"), "first result");
        await until(() => document.body.textContent.includes("Matches found · " +
            (term === "text" ? 1 : 3)), "missing final batch");
        check(query.isConnected && first.isConnected, "replaced stable controls");
        focused("Search");
    }
    const names = Array.from(document.querySelectorAll("button"), button => button.getAttribute("aria-label"));
    check(names.slice(-3).join() === "Beat Lab,Mix Desk,Wave Studio", "result order " + names);
    named("Wave Studio").click();
    await settle();
    check(document.body.textContent.includes("Record and edit audio tracks."), "detail action");
    frames.push(canvas.toDataURL());
    check(frames[0] !== frames[1], "unchanged search pixels");
    return frames;
}

async function capture(name) {
    if (!reference) return;
    const image = new Image();
    image.src = "./reference/" + name + ".png";
    await image.decode();
    const {width,height} = canvas;
    check(width === image.width && height === image.height, "reference dimensions " + name);
    const scratch = document.createElement("canvas");
    scratch.width = width;
    scratch.height = height;
    const expected = scratch.getContext("2d");
    expected.drawImage(image, 0, 0);
    const a = expected.getImageData(0,0,width,height).data;
    const b = context.getImageData(0,0,width,height).data;
    let difference = 0;
    for (let i=0;i<a.length;i++) difference += Math.abs(a[i]-b[i]);
    const meanError = difference / a.length;
    check(meanError < 0.01, name + " mean channel error " + meanError);
    snapshots.push([name, meanError]);
}

// Mirror the desktop comparison.kdl sequence through the actual proxy controls.
async function reader() {
    const documentNode = named("Markdown document");
    documentNode.focus();
    await settle();
    focused("Markdown document");
    check(named("observing log")?.tabIndex === 0, "missing inline link");
    check(!documentNode.querySelector('[tabindex="0"]:not([role="link"])'),
        "static reading targets entered the tab order");
    await capture("reader");
    const initial = canvas.toDataURL();
    await key("F8");
    check(canvas.toDataURL() !== initial, "divider did not move");
    await capture("split");
    await key("F8");
    check(canvas.toDataURL() === initial, "divider failed to restore");
    await capture("restored");
    await key("f",true);
    focused("Find in document");
    await insert("Exposure notes");
    await key("Enter");
    await capture("find");
    await key("Escape");
    focused("Markdown document");
    canvas.dispatchEvent(new WheelEvent("wheel",{deltaY:100}));
    await settle();
    await capture("table");
    await key("F2");
    focused("Markdown source");
    const field = document.activeElement;
    await key("a",true);
    await insert("Draft 🌿");
    await key("a",true);
    const clipboard = new DataTransfer();
    function transfer(type) {
        const event = new Event(type,{cancelable:true});
        Object.defineProperty(event,"clipboardData",{value:clipboard});
        field.dispatchEvent(event);
    }
    transfer("copy");
    await key("ArrowRight");
    await key("Enter");
    transfer("paste");
    await settle();
    check(field.value === "Draft 🌿\nDraft 🌿", "paste: "+field.value.slice(0,50));
    await capture("paste");
    await key("z",true);
    check(field.value === "Draft 🌿\n", "undo: "+field.value);
    await capture("undo");
    await key("Escape");
    focused("Markdown document");
    viewport(560,400,1.5);
    await settle();
    for (let i=0;i<3;i++) await key("F5");
    focused("مستند ماركداون");
    await capture("boundary-rtl");
    viewport(520,400,1.5);
    await settle();
    focused("مستند ماركداون");
    await capture("compact-rtl");
}

async function followLink(app) {
    viewport(800, 440);
    const handle = app.mount(canvas);
    try {
        await settle();
        const link = named("observing log");
        link.focus();
        await settle();
        focused("observing log");
        await key("Enter");
        check(document.activeElement.textContent === "Exposure notes", "link destination");
        await key("Tab");
        focused("Use dark theme");
    } finally {
        handle.free();
    }
}

let searchFrames;
for (const name of Object.keys(apps)) {
    const [width,height] = name === "counter" ? [440,240] :
        name === "markdown_window_ecs" ? [800,440] : [620,520];
    viewport(width,height);
    const app = await load(name);
    let firstPaint;
    const draw = context.putImageData.bind(context);
    const start = performance.now();
    context.putImageData = (...args) => {
        draw(...args);
        firstPaint ??= performance.now() - start;
    };
    const handle = app.mount(canvas);
    try {
        await until(() => firstPaint != null, "no first paint for "+name);
        await settle();
        const result = {name, loadMs:app.loadMs, firstPaintMs:firstPaint};
        if (profile) {
            const times = [];
            const request = window.requestAnimationFrame;
            try {
                window.requestAnimationFrame = callback => request(time => {
                    const begin = performance.now();
                    callback(time);
                    queueMicrotask(() => times.push(performance.now()-begin));
                });
                for (let i=0;i<36;i++) {
                    viewport(width + (i%2 ? 0 : 1), height);
                    await new Promise(resolve => request(resolve));
                    await new Promise(resolve => request(resolve));
                }
            } finally {
                window.requestAnimationFrame = request;
            }
            const frames = times.slice(6).sort((a,b)=>a-b);
            check(frames.length === 30, "resize frames: "+frames.length);
            result.meanMs = frames.reduce((sum,n)=>sum+n,0)/frames.length;
            result.p95Ms = frames[28];
        } else if (name === "counter") {
            canvas.focus();
            await key(" ");
            check(document.body.textContent.includes("Count: 1"), "counter");
        } else if (name === "markdown_window_ecs") {
            await reader();
        } else {
            const frames = await search();
            if (searchFrames) check(frames.every((frame,i) => frame === searchFrames[i]), "search pixels differ");
            searchFrames = frames;
        }
        results.push(result);
    } finally {
        handle.free();
    }
    if (!profile && name === "markdown_window_ecs") await followLink(app);
}
if (originalScale) Object.defineProperty(window,"devicePixelRatio",originalScale);
else delete window.devicePixelRatio;
if (!output.textContent.includes("FAIL")) output.textContent = "PASS " + JSON.stringify({results,snapshots});

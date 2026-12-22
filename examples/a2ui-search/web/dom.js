// A hand-authored browser baseline for one fixture. No A2UI interpreter.
function setupForm(form, {surface, apps}) {
    const component = id => surface.components.find(item => item.id === id);
    const input = form.querySelector("input");
    const status = form.querySelector("output");
    const results = form.querySelector("#results");
    const detail = form.querySelector("#detail");
    form.querySelector("h1").textContent = component("title").text;
    form.querySelector("label span").textContent = component("query").label;
    form.querySelector("button").textContent = component("searchLabel").text;
    input.value = surface.dataModel.query;
    status.textContent = surface.dataModel.status;

    function result([id, name, description]) {
        const button = document.createElement("button");
        button.type = "button";
        button.dataset.id = id;
        button.textContent = name;
        button.onclick = () => detail.textContent = name + " — " + description;
        return button;
    }

    let pending;
    form.onsubmit = event => {
        event.preventDefault();
        clearTimeout(pending);
        const query = input.value.trim().toLowerCase();
        const matches = apps.filter(([, name, description]) =>
            (name + " " + description).toLowerCase().includes(query));
        detail.textContent = "";
        status.textContent = "Searching…";
        results.replaceChildren(...matches.slice(0, 1).map(result));
        pending = setTimeout(() => {
            const first = results.firstElementChild;
            matches.sort((left, right) => left[1].localeCompare(right[1]));
            // Insert siblings around the live button so its focus survives sorting.
            let before = first;
            for (const app of matches) {
                if (app[0] === first.dataset.id) before = null;
                else results.insertBefore(result(app), before);
            }
            status.textContent = "Matches found · " + matches.length;
        }, 350);
    };
}

async function start() {
    const form = document.querySelector("form");
    const canvas = document.querySelector("canvas");
    setupForm(form, await (await fetch("./search-fixture.json")).json());
    const module = await import("./web_a2ui_search.js");
    await module.default();
    const host = module.mount(canvas);
    window.addEventListener("pagehide", event => {
        if (!event.persisted) host.free();
    });
    if (location.search === "?check") {
        await document.fonts.ready;
        const {compare} = await import("./dom.check.js");
        document.querySelector("#report").textContent = "PASS " + JSON.stringify(
            await compare(form, canvas), null, 2);
    }
}

start().catch(error => document.querySelector("#report").textContent = "FAIL " + error);

// Each application has its own WASM module. Load only the requested one.
export const apps = {
    counter: "Counter",
    a2ui_search: "A2UI search · JSON",
    a2ui_search_syna: "A2UI search · .syna",
    markdown_window_ecs: "Markdown · ECS",
};

export async function load(name) {
    if (!Object.hasOwn(apps, name)) throw Error("Unknown application");
    const start = performance.now();
    const [module, source] = await Promise.all([
        import(`./web_${name}.js`),
        name === "markdown_window_ecs" && fetch("./sample.md").then(response => {
            if (!response.ok) throw Error("Cannot load sample.md");
            return response.text();
        })
    ]);
    await module.default();
    return {
        loadMs: performance.now() - start,
        mount: (canvas, reduced = true) => name === "markdown_window_ecs"
            ? module.mount(canvas, source, reduced) : module.mount(canvas),
    };
}

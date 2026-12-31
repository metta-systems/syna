const trees = new WeakMap();
// Reading targets support assistive focus without adding a Tab stop per paragraph.
const readingTargets = new Set(["Label", "Heading", "Code", "Cell", "ColumnHeader", "Table", "Row", "ListItem"]);
const roles = {
    CheckBox: "checkbox", RadioButton: "radio", Tab: "tab",
    Window: "group", Group: "group", Button: "button", ListBox: "listbox",
    ListBoxOption: "option", Menu: "menu", MenuItem: "menuitem", Document: "document",
    Heading: "heading", ListItem: "listitem", Link: "link", Table: "table",
    Row: "row", ColumnHeader: "columnheader", Cell: "cell", Code: "code",
};

function attribute(element, name, value) {
    if (value == null) element.removeAttribute(name);
    else if (element.getAttribute(name) !== String(value)) element.setAttribute(name, value);
}

function selection(field) {
    const range = [field.selectionStart, field.selectionEnd];
    return field.selectionDirection === "backward" ? range.reverse() : range;
}

function editor(field, send, forwardKey) {
    let composing = false;
    let last = "";
    function select() {
        if (composing || document.activeElement !== field) return;
        const range = selection(field);
        if (last !== range.toString()) {
            last = range.toString();
            send("select", { selection: range });
        }
    }
    field.onselect = select;
    field.onselectionchange = select;
    field.onkeydown = event => {
        if (composing || event.isComposing || event.key === "Tab") return;
        const shortcut = event.metaKey || event.ctrlKey;
        if (shortcut && ["x", "c", "v"].includes(event.key.toLowerCase())) return;
        if (!shortcut && Array.from(event.key).length === 1) return;
        if (shortcut && event.key.toLowerCase() === "f") {
            forwardKey(event);
            return;
        }
        if (shortcut && !["a", "z", "y"].includes(event.key.toLowerCase())
            && !event.key.startsWith("Arrow")) return;
        event.preventDefault();
        forwardKey(event);
    };
    field.addEventListener("compositionstart", () => { composing = true; });
    field.addEventListener("compositionupdate", event => send("preedit", { value: event.data }));
    field.addEventListener("compositionend", event => {
        if (!composing) return;
        composing = false;
        send(event.data ? "commit" : "cancel", { value: event.data });
    });
    field.onblur = () => {
        if (composing) send("cancel");
        composing = false;
    };
    field.onbeforeinput = event => {
        if (composing || event.isComposing || !event.cancelable) return;
        if (event.inputType === "insertText" && event.data != null) {
            event.preventDefault();
            send("replace", { value: event.data });
        } else if (event.inputType === "insertFromComposition") {
            event.preventDefault();
        }
    };
    // Non-cancelable replacements (e.g. autocorrect) arrive as a complete value.
    field.oninput = event => {
        if (!composing && !event.isComposing && !event.inputType?.includes("Composition")) {
            send("value", { value: field.value });
        }
    };
    field.oncopy = field.oncut = event => {
        if (!event.clipboardData || composing || field.selectionStart === field.selectionEnd) return;
        event.preventDefault();
        event.clipboardData.setData("text/plain", field.value.slice(field.selectionStart, field.selectionEnd));
        if (event.type === "cut" && !field.readOnly) send("replace", {value: ""});
    };
    field.onpaste = event => {
        if (!event.clipboardData || composing || field.readOnly) return;
        event.preventDefault();
        send("replace", {value: event.clipboardData.getData("text/plain")});
    };
    return node => {
        field.readOnly = node.readOnly;
        if (composing) return;
        if (field.value !== node.value) field.value = node.value ?? "";
        if (!node.selection) return;
        const [anchor, focus] = node.selection;
        last = node.selection.toString();
        if (selection(field).toString() !== last) {
            field.setSelectionRange(Math.min(anchor, focus), Math.max(anchor, focus),
                anchor > focus ? "backward" : "forward");
        }
    };
}

function create(canvas) {
    const root = document.createElement("div");
    root.style.cssText = "position:absolute;pointer-events:none;opacity:0;overflow:hidden";
    canvas.before(root);
    const entries = new Map();
    let activatedLink;
    // A fragment jump moves reading focus, but sequential navigation resumes
    // from the link. At the mount boundary leave Tab to the browser.
    root.onkeydown = event => {
        if (event.key !== "Tab" || !activatedLink || event.target.tabIndex !== -1) return;
        const stops = Array.from(root.querySelectorAll('[tabindex="0"]'));
        const index = stops.indexOf(activatedLink);
        const next = index < 0 ? null : stops[index + (event.shiftKey ? -1 : 1)];
        if (next) {
            event.preventDefault();
            next.focus({preventScroll:true});
        }
    };
    const original = [canvas.getAttribute("tabindex"), canvas.getAttribute("aria-hidden")];
    function forwardKey(event) {
        if (!canvas.dispatchEvent(new KeyboardEvent(event.type, event))) event.preventDefault();
    }
    function make(node) {
        const tag = node.role === "TextInput" ? "input" :
            node.role === "MultilineTextInput" ? "textarea" :
            node.role === "Button" ? "button" : "div";
        const element = document.createElement(tag);
        element.style.cssText = "position:absolute;box-sizing:border-box;margin:0;padding:0;border:0";
        if (tag === "button") element.type = "button";
        if (tag === "div") attribute(element, "role", roles[node.role]);
        function send(action, data = {}) {
            if (entries.get(node.id)?.element !== element) return;
            canvas.dispatchEvent(new CustomEvent("syna-access", {
                detail: JSON.stringify({id: node.id, action, ...data})
            }));
        }
        element.onfocus = () => send("focus");
        element.onclick = event => {
            event.stopPropagation();
            if (node.role === "Link") activatedLink = element;
            if (node.click) send("click");
        };
        let update;
        if (tag === "input" || tag === "textarea") {
            update = editor(element, send, forwardKey);
        } else {
            element.onkeydown = event => {
                if (event.target !== element || event.key === "Tab") return;
                if (node.click && [" ", "Enter"].includes(event.key)) {
                    if (tag === "button") return; // Native buttons synthesize one click.
                    event.preventDefault();
                    if (!event.repeat) element.click();
                } else forwardKey(event);
            };
        }
        return { element, update };
    }
    function apply({nodes, removed, focus}) {
        // Switching roles (document ↔ editor) replaces the focused element.
        // Capture ownership before detaching it, without stealing page focus.
        const ownsFocus = document.activeElement === canvas || root.contains(document.activeElement);
        for (const id of removed) {
            entries.get(id)?.element.remove();
            entries.delete(id);
        }
        for (const node of nodes) {
            let entry = entries.get(node.id);
            if (!entry || entry.node.role !== node.role || entry.node.click !== node.click) {
                entry?.element.remove();
                entry = make(node);
                entries.set(node.id, entry);
            }
            entry.node = node;
            const element = entry.element;
            const interactive = node.focusable || node.click;
            if (interactive) {
                const sequential = node.click || !readingTargets.has(node.role);
                attribute(element, "tabindex", !node.disabled && sequential ? 0 : -1);
            }
            else element.removeAttribute("tabindex");
            element.disabled = node.disabled;
            attribute(element, "aria-label", node.label);
            attribute(element, "aria-description", node.tooltip);
            attribute(element, "aria-disabled", node.disabled || null);
            attribute(element, "aria-checked", node.checked);
            attribute(element, "aria-selected", node.selected);
            attribute(element, "aria-level", node.level);
            attribute(element, "aria-posinset", node.position == null ? null : node.position + 1);
            attribute(element, "aria-setsize", node.total);
            attribute(element, "aria-rowcount", node.rowCount);
            attribute(element, "aria-colcount", node.columnCount);
            attribute(element, "aria-rowindex", node.row == null ? null : node.row + 1);
            attribute(element, "aria-colindex", node.column == null ? null : node.column + 1);
            attribute(element, "aria-colspan", node.span);
            if (entry.update) entry.update(node);
            else if (!node.children.length && element.textContent !== (node.value ?? "")) {
                element.textContent = node.value ?? "";
            }
        }
        const {clientWidth, clientHeight} = canvas;
        // Positions are in logical window coordinates. Keep focused nodes attached.
        function place(parent, ids, left, top) {
            let next = parent.firstChild;
            for (const id of ids) {
                const entry = entries.get(id);
                if (!entry) continue;
                const {element, node} = entry;
                if (element !== next) parent.insertBefore(element, next);
                next = element.nextSibling;
                const [x,y,width,height] = node.bounds ?? [left, top, clientWidth, clientHeight];
                Object.assign(element.style, {left: (x-left)+"px", top: (y-top)+"px",
                    width: width+"px", height: height+"px"});
                if (node.children.length) place(element, node.children, x, y);
            }
        }
        root.style.width = clientWidth + "px";
        root.style.height = clientHeight + "px";
        place(root, ["0"], 0, 0);
        const interactive = root.querySelector('[tabindex="0"]');
        attribute(canvas, "tabindex", interactive ? -1 : original[0]);
        attribute(canvas, "aria-hidden", interactive ? true : original[1]);
        const target = entries.get(focus)?.element;
        if (ownsFocus
            && target?.hasAttribute("tabindex") && !target.disabled && target !== document.activeElement) {
            target.focus({preventScroll:true});
        }
    }
    // Reactivate Syna before the control sends its focus action.
    root.addEventListener("focus", event => {
        if (event.target.tabIndex === 0) activatedLink = null;
        if (!root.contains(event.relatedTarget)) canvas.dispatchEvent(new Event("focus"));
    }, true);
    root.addEventListener("blur", event => {
        if (!root.contains(event.relatedTarget)) canvas.dispatchEvent(new Event("blur"));
    }, true);
    return {apply, dispose() {
        entries.clear();
        root.remove();
        attribute(canvas, "tabindex", original[0]);
        attribute(canvas, "aria-hidden", original[1]);
    }};
}

export function project(canvas, batch) {
    if (!trees.has(canvas)) trees.set(canvas, create(canvas));
    const tree = trees.get(canvas);
    // Focusing a proxy can synchronously send actions. Wait for Rust to return.
    queueMicrotask(() => {
        if (trees.get(canvas) === tree) tree.apply(JSON.parse(batch));
    });
}

export function clear(canvas) {
    trees.get(canvas)?.dispose();
    trees.delete(canvas);
}

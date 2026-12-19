Developer qol:
- live reloading/hotreload
- take a look at some of [rune's](https://github.com/anomalyco/rune) claims (headless runner ✅, ios/android/web support)

Declarative UI:
- parsing slint/glade/qt declarative formats and mapping them to our widgets layouts
- parsing dioxus rsx!/view! macros
- make custom declarative layout language?
- mimic flutter layout engine and riverpod
- nicer animation design (like Slint's? should be declarative)

Styling:
- parsing (s)CSS down to attributes hierarchy??

Extensibility:
- easy component extensibility - should be easy with ECS approach really, but define how users would create their own custom components, like Markdown viewer/editor and/or PDF viewer(/editor?)
- how would a2ui be supported in this config?

Portability:
- wasm rendering/webpage mode
- map rendering and input to vesper/metta components - see how baldr (the compositor) fits here

GUI requirements list from ogres:
1. first class keyboard navigation
2. first class accessibility, a11y tree easily accessible by readers and test frameworks ✅
3. high performance, 120fps
4. low memory usage, no GC hiccups
5. gpu rendering supported ✅
6. small app size
7. animation support ✅
8. localization support ✅

---

## Proposed implementation order

| Phase | Scope | Current status |
|---|---|---|
| 29 | Shared headless runner | Individual demo replays exist |
| 30 | First-class keyboard navigation and accessibility | Partially implemented |
| 31 | Custom component authoring and extensibility | [Authoring guide](doc/component-authoring.md), app-defined avatar and shared editing primitives |
| 32 | Declarative UI composition and stable identity | [Runtime and generated markup](doc/declarative-ui.md) |
| 32.1 | [Markdown comparison apps](doc/agentic/plan/32.1-markdown-comparison.md) | ECS reference exists, Syna markup next, one app per later adapter |
| 33 | Declarative styling, CSS and animation ergonomics | Typed foundations exist |
| 34 | Live reload with state preservation | Missing |
| 35 | Performance, memory and application size optimization | Existing benchmarks and known bottlenecks |

The ordering is deliberate. A shared headless runner gives us reusable verification for everything that follows. Declarative composition establishes the identity and update mechanisms needed for reliable hot reload.

## Further work requiring design decisions

I've also included these in the plan as follow-up options.

| Area | Outstanding work |
|---|---|
| UI format importers | Slint, Glade, Qt Designer and QML |
| Rust declarative syntax | Dioxus-style rsx!, view! |
| Flutter compatibility | Widget adapters, layout semantics and Riverpod-style providers |
| A2UI | Component catalogs, incremental updates and action routing |
| Web | WASM rendering, webpage embedding and browser accessibility |
| Mobile | iOS and Android feasibility |
| PDF | Potential second substantial reusable document component |
| Vesper | Metta and Baldr integration, still deferred |

I also checked Rune (https://github.com/anomalyco/rune). Its advertised application-independent headless execution ✅, scripted input, PNG rendering and tree inspection are particularly relevant to phase 29.

---

Outstanding work

| Phase | Remaining gaps |
|---|---|
| 17–19, 21, 23 | Native VoiceOver, clipboard and IME verification |
| 27 | Spoken table navigation and column numbering |

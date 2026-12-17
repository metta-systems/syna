- accessibility ✅
- parsing slint/glade/qt declarative formats and mapping them to our widgets layouts
- make custom declarative layout language?
- parsing dioxus rsx!/view! macros
- parsing (s)CSS down to attributes hierarchy??
- mimicking flutter layout engine and riverpod
- nicer animation design (like Slint's? should be declarative)
- easy component extensibility - should be easy with ECS approach really, but define how users would create their own custom components, like Markdown viewer/editor and/or PDF viewer(/editor?)
- how would a2ui be supported in this config?
- wasm rendering/webpage mode
- map rendering and input to vesper/metta components - see how baldr fits here

GUI requirements from ogres:
1. first class keyboard navigation
2. first class accessibility, a11y tree easily accessible by readers and test frameworks
3. high performance, 120fps ✅
4. low memory usage, no GC hiccups
5. gpu rendering supported ✅
6. small app size
7. animation support ✅
8. localization support

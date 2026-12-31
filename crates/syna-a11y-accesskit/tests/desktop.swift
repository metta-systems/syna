// Run from the workspace root with Accessibility permission. No global keystrokes.
import AppKit
import ApplicationServices

struct Failure: Error, CustomStringConvertible {
  let description: String
  init(_ message: String) { description = message }
}

func require(_ condition: Bool, _ message: String) throws {
  if !condition { throw Failure(message) }
}

func waitFor(_ message: String, timeout: Duration = .seconds(4), _ test: () throws -> Bool) throws {
  let deadline = ContinuousClock.now + timeout
  while ContinuousClock.now < deadline {
    if try test() { return }
    Thread.sleep(forTimeInterval: 0.05)
  }
  throw Failure("Timed out waiting for \(message)")
}

extension AXUIElement {
  func attribute(_ name: String) -> AnyObject? {
    var result: CFTypeRef?
    guard AXUIElementCopyAttributeValue(self, name as CFString, &result) == .success else {
      return nil
    }
    return result
  }

  var role: String { attribute("AXRole") as? String ?? "" }
  var title: String { attribute("AXTitle") as? String ?? "" }
  var text: String { attribute("AXValue") as? String ?? "" }
  var focused: Bool { attribute("AXFocused") as? Bool == true }
  var children: [AXUIElement] { attribute("AXChildren") as? [AXUIElement] ?? [] }

  func descendants(_ role: String) -> [AXUIElement] {
    children.flatMap { child in
      (child.role == role ? [child] : []) + child.descendants(role)
    }
  }

  func named(_ role: String, _ title: String) throws -> AXUIElement {
    guard let item = descendants(role).first(where: { $0.title == title }) else {
      throw Failure("Missing \(role) \(title)")
    }
    return item
  }

  func press() throws {
    try require(
      AXUIElementPerformAction(self, "AXPress" as CFString) == .success, "Cannot press \(title)")
  }

  func focus() throws {
    let result = AXUIElementSetAttributeValue(self, "AXFocused" as CFString, kCFBooleanTrue)
    try require(result == .success, "Cannot focus \(title) \(text) (\(result.rawValue))")
    try waitFor("focus on \(title) \(text)") { focused }
  }

  func range(_ key: String) throws -> CFRange {
    guard let object = attribute(key), CFGetTypeID(object) == AXValueGetTypeID() else {
      throw Failure("Missing \(key) for \(text)")
    }
    var range = CFRange()
    try require(AXValueGetValue(object as! AXValue, .cfRange, &range), "Invalid \(key)")
    return range
  }

  func key(_ code: CGKeyCode, modifiers: CGEventFlags = []) throws {
    var pid: pid_t = 0
    try require(AXUIElementGetPid(self, &pid) == .success && pid > 0, "Missing app PID")
    // winit tracks modifiers separately from the flags on individual keys.
    let modifierKeys: [(CGKeyCode, CGEventFlags)] = [
      (55, .maskCommand), (56, .maskShift), (58, .maskAlternate),
    ]
    let active = modifierKeys.filter { modifiers.contains($0.1) }
    var flags: CGEventFlags = []
    func post(_ key: CGKeyCode, down: Bool, modifier: CGEventFlags = []) throws {
      guard let event = CGEvent(keyboardEventSource: nil, virtualKey: key, keyDown: down) else {
        throw Failure("Cannot create keyboard event")
      }
      if !modifier.isEmpty {
        if down { flags.insert(modifier) } else { flags.remove(modifier) }
        event.type = .flagsChanged
      }
      event.flags = flags
      event.postToPid(pid)
    }
    for (key, flag) in active { try post(key, down: true, modifier: flag) }
    try post(code, down: true)
    try post(code, down: false)
    for (key, flag) in active.reversed() { try post(key, down: false, modifier: flag) }
  }
}

func select(_ field: AXUIElement, _ range: NSRange, _ expected: String) throws {
  var selection = CFRange(location: range.location, length: range.length)
  guard let value = AXValueCreate(.cfRange, &selection) else { throw Failure("Invalid range") }
  let result = AXUIElementSetAttributeValue(field, "AXSelectedTextRange" as CFString, value)
  try require(result == .success, "Selection refused")
  try waitFor("selected text at \(range)") {
    let actual = try field.range("AXSelectedTextRange")
    return actual.location == range.location && actual.length == range.length
      && field.attribute("AXSelectedText") as? String == expected
  }
}

func checkEditing(_ window: AXUIElement, _ field: AXUIElement, replacing range: NSRange) throws {
  let original = field.text as NSString
  let sample = "אב 🦀 e\u{301}"
  func verifyReplacement(_ replacement: String) throws {
    let expected = original.replacingCharacters(in: range, with: replacement)
    try waitFor("text and UTF-16 caret after replacing selection") {
      let caret = try field.range("AXSelectedTextRange")
      return field.text.utf16.elementsEqual(expected.utf16) && caret.length == 0
        && caret.location == range.location + replacement.utf16.count
    }
  }
  func replace(_ replacement: String) throws {
    let result = AXUIElementSetAttributeValue(
      field, "AXSelectedText" as CFString, replacement as CFString)
    try require(result == .success, "Cannot replace selection (\(result.rawValue))")
    try verifyReplacement(replacement)
  }
  func selectReplacement(_ text: String) throws {
    try select(field, NSRange(location: range.location, length: text.utf16.count), text)
  }
  try replace(sample)
  try selectReplacement(sample)
  // Dead keys depend on the active layout. Never switch system input sources.
  if CommandLine.arguments.contains("--acute-shift-option-slash") {
    func beginAccent() throws {
      try field.key(44, modifiers: [.maskShift, .maskAlternate])
      try verifyReplacement("´")
    }
    try beginAccent()
    try window.named("AXButton", "View document").focus()
    try waitFor("selection after composition lost focus") {
      !field.focused && field.attribute("AXSelectedText") as? String == sample
    }
    try field.focus()
    try field.key(14)  // The pending accent must not follow focus.
    try verifyReplacement("e")
    try field.key(44, modifiers: [.maskShift, .maskAlternate])
    try verifyReplacement("e´")
    try field.key(51)  // Delete only the pending accent.
    try verifyReplacement("e")
    try selectReplacement("e")
    try beginAccent()
    try field.key(51)  // The accent replaced the selection before deletion.
    try verifyReplacement("")
    try beginAccent()
    try field.key(14)
    try verifyReplacement("é")
    try selectReplacement("é")
    try replace(sample)
    try selectReplacement(sample)
  }
  // Only an explicit test run may overwrite the user's general pasteboard.
  if CommandLine.arguments.contains("--replace-clipboard") {
    let clipboard = NSPasteboard.general
    let previousChange = clipboard.changeCount
    try field.key(8, modifiers: .maskCommand)  // Command-C
    try waitFor("copy to the system pasteboard") {
      clipboard.changeCount != previousChange
        && clipboard.string(forType: .string)?.utf16.elementsEqual(sample.utf16) == true
    }
    let pasted = "e\u{301} 🦀 אב"
    clipboard.clearContents()
    try require(clipboard.setString(pasted, forType: .string), "Cannot populate pasteboard")
    try field.key(9, modifiers: .maskCommand)  // Command-V
    try verifyReplacement(pasted)
    try selectReplacement(pasted)
  }
  try replace(original.substring(with: range))
}

func markdown(_ window: AXUIElement) throws {
  let document = try window.named("AXGroup", "Markdown document")
  let labels = document.descendants("AXStaticText")
  try require(
    !labels.isEmpty
      && labels.allSatisfy { !$0.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty },
    "Empty reading stop")
  let outline = try window.named("AXButton", "Reading the sky")
  try outline.focus()
  try outline.press()
  try waitFor("heading after outline activation") {
    labels.contains { $0.focused && $0.text == "Reading the sky" }
  }
  guard let table = document.descendants("AXTable").first else { throw Failure("Missing table") }
  let rows = table.attribute("AXRows") as? [AXUIElement] ?? []
  let expected = [
    "Target", "Direction", "Instrument", "Vega", "Overhead", "Naked eye",
    "Lagoon Nebula", "South", "Binoculars", "Andromeda", "Northeast", "Wide lens",
  ]
  try require(rows.count == 4, "Expected four rows")
  for (index, row) in rows.enumerated() {
    try require(row.attribute("AXSubrole") as? String == "AXTableRow", "Expected a table row")
    try require(row.attribute("AXIndex") as? Int == index, "Wrong AXIndex for row \(index)")
  }
  let cells = rows.flatMap { $0.children }
  try require(cells.count == expected.count, "Wrong cell count")
  try require(cells.allSatisfy { $0.text.isEmpty }, "Duplicate value on cell and label")
  for (index, cell) in cells.enumerated() {
    let row = try cell.range("AXRowIndexRange")
    let column = try cell.range("AXColumnIndexRange")
    try require(
      row.location == index / 3 && row.length == 1 && column.location == index % 3
        && column.length == 1, "Wrong coordinates for \(expected[index])")
    var result: CFTypeRef?
    let coordinate = [column.location, row.location] as CFArray
    let status = AXUIElementCopyParameterizedAttributeValue(
      table, "AXCellForColumnAndRow" as CFString, coordinate, &result)
    guard status == .success, let result, CFEqual(result, cell) else {
      throw Failure("Incorrect coordinate lookup for \(expected[index])")
    }
    try require(cell.children.map { $0.text } == [expected[index]], "Missing cell label")
    guard let title = cell.attribute("AXTitleUIElement"), CFEqual(title, cell.children[0]) else {
      throw Failure("Incorrect title element for \(expected[index])")
    }
  }
  func selectedRow(_ index: Int) -> Bool {
    guard let selected = table.attribute("AXSelectedRows") as? [AXUIElement],
      selected.count == 1, let selectedCells = table.attribute("AXSelectedCells") as? [AXUIElement],
      selectedCells.count == 3 else { return false }
    for (column, cell) in selectedCells.enumerated() {
      guard CFEqual(cell, cells[index * 3 + column]),
        cell.attribute("AXSelected") as? Bool == true else { return false }
    }
    return CFEqual(selected[0], rows[index]) && rows[index].attribute("AXSelected") as? Bool == true
  }
  try table.focus()
  try waitFor("initial row selection") { selectedRow(0) }
  if NSWorkspace.shared.isVoiceOverEnabled {
    // A changed AXSelectedRows value alone cannot wake a screen reader.
    var pid: pid_t = 0
    var observer: AXObserver?
    final class Notifications {
      var count = 0
      var announcements: [String] = []
    }
    let notifications = Notifications()
    guard AXUIElementGetPid(table, &pid) == .success,
      AXObserverCreateWithInfoCallback(pid, { _, _, name, info, context in
        guard let context else { return }
        let events = Unmanaged<Notifications>.fromOpaque(context).takeUnretainedValue()
        if name as String == kAXSelectedRowsChangedNotification {
          events.count += 1
        } else if let phrase = (info as NSDictionary)[kAXAnnouncementKey] as? String {
          events.announcements.append(phrase)
        }
      }, &observer) == .success, let observer else { throw Failure("Cannot observe table") }
    let notification = kAXSelectedRowsChangedNotification as CFString
    let context = Unmanaged.passUnretained(notifications).toOpaque()
    try require(AXObserverAddNotification(observer, table, notification, context) == .success,
      "Cannot observe selected rows")
    let announcement = kAXAnnouncementRequestedNotification as CFString
    try require(AXObserverAddNotification(observer, window, announcement, context) == .success,
      "Cannot observe row announcements")
    let source = AXObserverGetRunLoopSource(observer)
    CFRunLoopAddSource(CFRunLoopGetCurrent(), source, .defaultMode)
    defer {
      CFRunLoopRemoveSource(CFRunLoopGetCurrent(), source, .defaultMode)
      AXObserverRemoveNotification(observer, table, notification)
      AXObserverRemoveNotification(observer, window, announcement)
      withExtendedLifetime(notifications) {}
    }
    for (key, index): (CGKeyCode, Int) in [(125, 1), (125, 2), (126, 1), (126, 0)] {
      let previous = notifications.count
      let start = index * 3
      let phrase = expected[start..<(start + 3)].joined(separator: ", ")
      notifications.announcements.removeAll()
      try window.key(key)
      try waitFor("selected row \(index) and notification") {
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02))
        return notifications.count > previous && table.focused && selectedRow(index)
          && notifications.announcements == [phrase]
      }
    }
  }
  for cell in cells + cells.reversed() { try cell.children[0].focus() }
  if NSWorkspace.shared.isVoiceOverEnabled {
    // Start at Target after the reverse traversal. Use ordinary arrow keys
    // to exercise the reader preference independently of AX focus requests.
    for (key, index): (CGKeyCode, Int) in [(124, 1), (125, 4), (124, 5), (123, 4), (126, 1)] {
      try window.key(key)
      try waitFor("arrow navigation to \(expected[index])") {
        cells[index].children.first?.focused == true
      }
    }
  }
  try require(selectedRow(0), "Cell navigation changed the selected row")
  try window.named("AXLink", "observing log").focus()
  try window.named("AXButton", "Edit document").press()
  try waitFor("focused editor") {
    window.descendants("AXTextArea").contains { $0.focused && $0.text.contains("Vega") }
  }
  guard let field = window.descendants("AXTextArea").first(where: { $0.focused }) else {
    throw Failure("Missing editor")
  }
  let source = field.text as NSString
  let range = source.range(of: "Vega")
  try require(range.location != NSNotFound, "Missing source text")
  try select(field, range, "Vega")
  try window.key(48)  // Tab
  try waitFor("focus leaving editor") { !field.focused }
  try window.key(48, modifiers: .maskShift)
  try waitFor("restored editor selection") {
    field.focused && field.attribute("AXSelectedText") as? String == "Vega"
  }
  try checkEditing(window, field, replacing: range)
  try window.key(3, modifiers: .maskCommand)  // Command-F
  try waitFor("Find field") { window.descendants("AXTextField").contains { $0.focused } }
  guard let find = window.descendants("AXTextField").first(where: { $0.focused }) else {
    throw Failure("Missing Find field")
  }
  try checkEditing(window, find, replacing: NSRange(location: 0, length: 0))
  try window.key(53)  // Escape
  try waitFor("editor focus after Find") { field.focused }
  try window.named("AXButton", "View document").press()
  try waitFor("reader") { !window.descendants("AXTable").isEmpty }
}

func chat(_ window: AXUIElement) throws {
  func message(_ number: String) -> Bool {
    window.descendants("AXButton").contains { item in
      let title = item.title.filter {
        !$0.isWhitespace && !$0.isPunctuation && $0 != "\u{2068}" && $0 != "\u{2069}"
      }
      return item.focused && title.hasPrefix("Message\(number)of100000")
    }
  }
  try waitFor("first rendered message") {
    window.descendants("AXButton").contains { $0.title.contains("Message") }
  }
  try window.key(115)  // Home
  try waitFor("first of 100000") { message("1") }
  try window.key(119)  // End
  try waitFor("last of 100000") { message("100000") }
  try window.key(115)  // Home
  try waitFor("first after recycling") { message("1") }
  try window.key(109, modifiers: .maskShift)  // Shift-F10
  try waitFor("message menu") { !window.descendants("AXMenuItem").isEmpty }
  let save = try window.named("AXMenuItem", "Save")
  let remove = try window.named("AXMenuItem", "Remove from saved")
  try require(save.focused && remove.attribute("AXEnabled") as? Bool == false, "Wrong menu state")
  try save.press()
  try waitFor("menu dismissal") { window.descendants("AXMenuItem").isEmpty && message("1") }
  try window.key(109, modifiers: .maskShift)
  try waitFor("updated menu") {
    (try? window.named("AXMenuItem", "Remove from saved").focused) == true
  }
  try window.key(53)  // Escape
  try waitFor("focus recovery") { window.descendants("AXMenuItem").isEmpty && message("1") }
}

func editor(_ window: AXUIElement) throws {
  let blink = try window.named("AXCheckBox", "Blink caret")
  guard let initial = blink.attribute("AXValue") as? Bool else {
    throw Failure("Missing checked state")
  }
  for expected in [!initial, initial] {
    try blink.press()
    try waitFor("Blink caret = \(expected)") { blink.attribute("AXValue") as? Bool == expected }
  }
}

func run(_ name: String, _ check: (AXUIElement) throws -> Void) throws {
  let process = Process()
  process.executableURL = URL(fileURLWithPath: "target/debug/" + name)
  try process.run()
  defer {
    if process.isRunning {
      process.terminate()
      process.waitUntilExit()
    }
  }
  let app = AXUIElementCreateApplication(process.processIdentifier)
  AXUIElementSetMessagingTimeout(app, 2)
  var target: AXUIElement?
  try waitFor("window", timeout: .seconds(20)) {
    if !process.isRunning { throw Failure("App exited with status \(process.terminationStatus)") }
    guard let window = (app.attribute("AXWindows") as? [AXUIElement])?.first,
      let root = window.children.first, !root.children.isEmpty
    else { return false }
    target = window
    return true
  }
  guard let window = target else { throw Failure("Missing window") }
  // An AX tree can be available before winit receives native window focus.
  if app.attribute("AXFrontmost") as? Bool != true {
    _ = AXUIElementSetAttributeValue(app, "AXFrontmost" as CFString, kCFBooleanTrue)
  }
  try waitFor("active window") {
    app.attribute("AXFrontmost") as? Bool == true && window.attribute("AXMain") as? Bool == true
  }
  do {
    try check(window)
  } catch {
    let focus = window.descendants("AXButton").filter { $0.focused }.map { $0.title.prefix(55) }
    print("Focused buttons:", focus, "frontmost:", app.attribute("AXFrontmost") as Any)
    print(
      "Focused text:",
      window.descendants("AXStaticText").filter { $0.focused }.map { $0.text.prefix(40) })
    throw error
  }
}

guard AXIsProcessTrusted() else {
  print("Accessibility permission is required for the terminal running this check.")
  exit(1)
}
print("VoiceOver enabled:", NSWorkspace.shared.isVoiceOverEnabled)
var failed = false
for (name, check) in [
  ("markdown-window-ecs", markdown), ("list-window", chat), ("ui-editor", editor),
] {
  do {
    try run(name, check)
    print("PASS", name)
  } catch {
    print("FAIL", name, error)
    failed = true
  }
}
exit(failed ? 1 : 0)

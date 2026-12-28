import AppKit
import ApplicationServices

// The text-marker helpers are in ApplicationServices but not in its headers. Chromium, Electron and WebKit give the cursor's
// place, and the text of rich editors (contenteditable: Gmail, Notion, Slack in the browser), only through them.
// Create/Copy return an owned reference.
@_silgen_name("AXTextMarkerRangeCreate")
private func AXTextMarkerRangeCreate(_ allocator: CFAllocator?, _ start: CFTypeRef, _ end: CFTypeRef) -> CFTypeRef?
@_silgen_name("AXTextMarkerRangeCopyStartMarker")
private func AXTextMarkerRangeCopyStartMarker(_ range: CFTypeRef) -> CFTypeRef?
@_silgen_name("AXTextMarkerRangeCopyEndMarker")
private func AXTextMarkerRangeCopyEndMarker(_ range: CFTypeRef) -> CFTypeRef?

/// The focused text field at one moment.
struct AutocompleteFieldSnapshot {
    var before: String
    var after: String
    var hasSelection: Bool
    /// The cursor in AppKit screen coordinates (origin bottom left): x is where the next letter goes, the height is the line's.
    var caret: CGRect?
    var selectedText = ""
    var selectionRect: CGRect?
    var fieldFrame: CGRect?
    var windowTitle: String?
    /// The field's placeholder ("Write a reply…").
    var placeholder: String?
    /// The website's host, in browsers.
    var site: String?
    /// The font of the text at the cursor, so the suggestion looks like the text it continues.
    var fontName: String?
    var fontSize: CGFloat?
    /// The colour of the text at the cursor, when the app says: the suggestion is a lighter shade of it.
    var textColor: CompletionTextColor?
    /// A code editor or terminal inside an editor app (see `CompletionFieldKind`); only checked where it matters.
    var isCode = false
    /// The app has not taken in the last keys yet: only the text was read, nothing else is filled in.
    var behind = false

    /// Where a card or the emoji picker goes (see `CompletionPlacement.cardAnchor`).
    var cardAnchor: CGRect? { CompletionPlacement.cardAnchor(caret: caret, field: fieldFrame, fontSize: fontSize) }
}

/// Reads the focused field of the front app through the Accessibility API. Password fields are never read. Slow apps can take
/// tens of milliseconds to answer, so this runs off the main thread. Also reads rich web editors, the app's font and a strict
/// cursor position.
enum AutocompleteField {
    /// Browsers built on Chromium: they build their accessibility tree for web pages only when a client says it needs it.
    private static var chromium: Set<String> { AppCatalog.chromiumBundles }

    /// Asks the app to build its accessibility tree: Electron apps listen to AXManualAccessibility, Chromium browsers to
    /// AXEnhancedUserInterface. Once per process: the app keeps the setting until it quits, and asking again on every key
    /// makes Chromium and Electron rebuild their tree, which slows them down for everyone. AXEnhancedUserInterface is never
    /// set on other apps: there it only slows down window animations and window managers.
    static func wake(_ app: NSRunningApplication) {
        wake(pid: app.processIdentifier, bundleID: app.bundleIdentifier)
    }

    static func wake(pid: pid_t, bundleID: String?) {
        wokenLock.lock()
        let first = woken.insert(pid).inserted
        wokenLock.unlock()
        guard first else { return }
        let element = AXUIElementCreateApplication(pid)
        AXUIElementSetAttributeValue(element, "AXManualAccessibility" as CFString, kCFBooleanTrue)
        if chromium.contains(bundleID ?? "") {
            AXUIElementSetAttributeValue(element, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue)
        }
    }

    /// The processes already asked to build their tree (see `wake`).
    private static let wokenLock = NSLock()
    private nonisolated(unsafe) static var woken: Set<pid_t> = []

    /// - Parameters:
    ///   - screenHeight: the main screen's height (`NSScreen.screens[0].frame.height`), taken on the main thread.
    ///   - screens: every screen's frame, taken on the main thread: a cursor on none of them is not believed.
    ///   - bundleID: the frontmost app's bundle identifier (used to skip 40-level `AXWebArea` climbs in native apps).
    ///   - checkCode: tell a code editor or terminal from a chat input (code editors like VS Code, see `isCode`).
    ///   - earlier: the texts before the keys just typed. While the field still shows one of them, the read stops there (see
    ///     `AutocompleteFieldSnapshot.behind`): the cursor, the font and the site are more questions to an app that is busy.
    static func read(screenHeight: CGFloat, screens: [CGRect] = [], bundleID: String? = nil, checkCode: Bool = false,
                     earlier: [String] = []) -> AutocompleteFieldSnapshot? {
        guard AXIsProcessTrusted(), let element = focusedElement() else { return nil }
        // Tabwise's own fields are read through AppKit (`readOwn`): asking itself through accessibility would wait on its own
        // main thread.
        var pid: pid_t = 0
        guard AXUIElementGetPid(element, &pid) == .success, pid != getpid() else { return nil }
        // Batch the focused element's core attributes into one Mach IPC call instead of a dozen sequential round-trips.
        let attrs = copyAttributes(element, names: Self.focusedAttributeNames)
        let value = attrs[kAXValueAttribute] as? String
        let role = attrs[kAXRoleAttribute] as? String
        let subrole = attrs[kAXSubroleAttribute] as? String
        guard role != "AXSecureTextField", subrole != (kAXSecureTextFieldSubrole as String) else { return nil }
        let roleDescription = attrs[kAXRoleDescriptionAttribute] as? String
        let editableAncestor = elementValue(attrs["AXEditableAncestor"])
        let editableFlag = (attrs["AXEditable"] as? Bool) == true
        guard isEditable(element, role: role, subrole: subrole, roleDescription: roleDescription,
                         identifier: attrs[kAXIdentifierAttribute] as? String,
                         label: attrs[kAXDescriptionAttribute] as? String,
                         editable: editableAncestor != nil || editableFlag,
                         hasValue: value != nil) else { return nil }
        // An open or save dialog: a file name or a folder path is not prose (see `CompletionFieldKind.isFileDialog`).
        let window = elementValue(attrs[kAXWindowAttribute])
        let windowAttrs = window.map { copyAttributes($0, names: Self.windowAttributeNames) } ?? [:]
        guard !inFileDialog(window: window, windowAttrs: windowAttrs, topLevel: elementValue(attrs["AXTopLevelUIElement"]), pid: pid)
        else { return nil }
        let flip = { (rect: CGRect) in CGRect(x: rect.minX, y: screenHeight - rect.maxY, width: rect.width, height: rect.height) }

        var snapshot: AutocompleteFieldSnapshot
        var fontLocation: Int?
        if let value, let range = cfRangeValue(attrs[kAXSelectedTextRangeAttribute]),
           range.location >= 0, range.location + range.length <= (value as NSString).length {
            let text = value as NSString
            let cursor = range.location + range.length
            let before = clean(text.substring(to: range.location)), after = clean(text.substring(from: cursor))
            if range.length == 0, earlier.contains(before) {
                return AutocompleteFieldSnapshot(before: before, after: after, hasSelection: false, behind: true)
            }
            snapshot = AutocompleteFieldSnapshot(
                before: before,
                after: after,
                hasSelection: range.length > 0,
                caret: caretRect(in: element, at: cursor, text: text).map(flip)
            )
            if range.length > 0 {
                snapshot.selectedText = text.substring(with: NSRange(location: range.location, length: range.length))
                snapshot.selectionRect = bounds(in: element, location: range.location, length: range.length).map(flip)
            }
            if snapshot.caret == nil { snapshot.caret = markerCaret(in: element).map(flip) }
            fontLocation = cursor > 0 ? cursor - 1 : (text.length > 0 ? 0 : nil)
        } else if let marked = markerText(in: element) {
            // A rich editor without a plain value: the text comes from the text markers.
            snapshot = marked
            if !marked.hasSelection, earlier.contains(marked.before) {
                snapshot.behind = true
                return snapshot
            }
            snapshot.caret = markerCaret(in: element).map(flip)
        } else {
            return nil
        }

        if let location = fontLocation, let font = font(in: element, at: location) {
            snapshot.fontName = font.name
            snapshot.fontSize = font.size
            snapshot.textColor = font.color
        }
        var windowFrame: CGRect?
        if window != nil {
            snapshot.windowTitle = windowAttrs[kAXTitleAttribute] as? String
            if let origin = cgPointValue(windowAttrs[kAXPositionAttribute]), let size = cgSizeValue(windowAttrs[kAXSizeAttribute]) {
                windowFrame = flip(CGRect(origin: origin, size: size))
            }
        }
        let elementFrame: CGRect?
        if let origin = cgPointValue(attrs[kAXPositionAttribute]), let size = cgSizeValue(attrs[kAXSizeAttribute]) {
            elementFrame = flip(CGRect(origin: origin, size: size))
        } else {
            elementFrame = nil
        }
        // A cursor outside its window, its field or any screen (scrolled away, a stale or made-up answer) would put the
        // suggestion somewhere else on screen: better none at all.
        snapshot.fieldFrame = CompletionPlacement.checkedField(elementFrame, window: windowFrame)
        snapshot.caret = CompletionPlacement.checkedCaret(snapshot.caret, field: snapshot.fieldFrame, window: windowFrame, screens: screens,
                                                          fontSize: snapshot.fontSize)
        snapshot.placeholder = attrs[kAXPlaceholderValueAttribute] as? String
        // Only browsers (or elements with a web editable ancestor) live inside an AXWebArea with a URL.
        if bundleID == nil || AppCatalog.browserBundles.contains(bundleID!) {
            snapshot.site = site(containing: element)
        }
        if checkCode { snapshot.isCode = isCode(element, roleDescription: roleDescription) }
        return snapshot
    }

    private static let focusedAttributeNames: [String] = [
        kAXValueAttribute, kAXRoleAttribute, kAXSubroleAttribute, kAXRoleDescriptionAttribute,
        kAXIdentifierAttribute, kAXDescriptionAttribute, "AXEditableAncestor", "AXEditable",
        kAXSelectedTextRangeAttribute, kAXWindowAttribute, kAXPositionAttribute, kAXSizeAttribute,
        kAXPlaceholderValueAttribute, "AXTopLevelUIElement",
    ]
    private static let windowAttributeNames: [String] = [
        kAXTitleAttribute, kAXPositionAttribute, kAXSizeAttribute, kAXIdentifierAttribute, kAXRoleAttribute, kAXParentAttribute,
    ]
    private static let dialogAttributeNames: [String] = [kAXIdentifierAttribute, kAXRoleAttribute, kAXParentAttribute]

    /// Whether the field is in an open or save dialog: its window, or the sheet it is in (a save sheet, or Go to Folder on top of
    /// a dialog) and the window that sheet hangs from. Mostly costs nothing: the window's attributes are read anyway, and the
    /// top-level element is the window itself outside a sheet. Sandboxed apps show their dialogs from a service of their own.
    private static func inFileDialog(window: AXUIElement?, windowAttrs: [String: CFTypeRef], topLevel: AXUIElement?, pid: pid_t) -> Bool {
        if NSRunningApplication(processIdentifier: pid)?.bundleIdentifier?.hasPrefix(CompletionFieldKind.fileDialogService) == true {
            return true
        }
        var identifiers = [windowAttrs[kAXIdentifierAttribute] as? String]
        func addParent(of attrs: [String: CFTypeRef]) {
            guard attrs[kAXRoleAttribute] as? String == kAXSheetRole, let parent = elementValue(attrs[kAXParentAttribute]) else { return }
            let identifier: String? = attribute(parent, kAXIdentifierAttribute)
            identifiers.append(identifier)
        }
        addParent(of: windowAttrs)
        if let topLevel, window.map({ !CFEqual($0, topLevel) }) ?? true {
            let topAttrs = copyAttributes(topLevel, names: dialogAttributeNames)
            identifiers.append(topAttrs[kAXIdentifierAttribute] as? String)
            addParent(of: topAttrs)
        }
        return CompletionFieldKind.isFileDialog(identifiers)
    }
    private static let siteAttributeNames: [String] = [kAXRoleAttribute, kAXParentAttribute, kAXURLAttribute]
    private static let codeAttributeNames: [String] = ["AXDOMClassList", kAXParentAttribute]

    // MARK: Tabwise's own fields

    /// Text views in Tabwise that never get suggestions: the Autocomplete Playground shows its own, and code or keys typed into
    /// Tabwise are not prose. A view opts out by an identifier that starts with this.
    static let ownOptOut = "tabwise.off"

    /// The text view in Tabwise that has the focus, when it is one to suggest in. Tabwise does not read itself through the
    /// accessibility API (it would have to answer its own questions on the main thread); it asks AppKit directly.
    @MainActor
    static func ownTextView() -> NSTextView? {
        guard let window = NSApp.keyWindow, let textView = window.firstResponder as? NSTextView, textView.isEditable,
              textView.isSelectable, !textView.isHidden else { return nil }
        // A SwiftUI or AppKit text field edits through the window's field editor: the field itself is its delegate.
        let field = textView.isFieldEditor ? textView.delegate as? NSTextField : nil
        if field is NSSecureTextField || field is NSSearchField || field is NSTokenField || field is NSComboBox { return nil }
        if [textView.identifier, field?.identifier, textView.enclosingScrollView?.identifier]
            .contains(where: { $0?.rawValue.hasPrefix(ownOptOut) ?? false }) { return nil }
        return textView
    }

    /// The focused field in Tabwise itself, like `read` reads another app's.
    @MainActor
    static func readOwn() -> AutocompleteFieldSnapshot? {
        guard let textView = ownTextView(), let window = textView.window else { return nil }
        let text = textView.string as NSString
        let range = textView.selectedRange()
        guard range.location != NSNotFound, NSMaxRange(range) <= text.length else { return nil }
        var snapshot = AutocompleteFieldSnapshot(
            before: clean(text.substring(to: range.location)), after: clean(text.substring(from: NSMaxRange(range))),
            hasSelection: range.length > 0, caret: nil
        )
        // Screen coordinates with the origin bottom left, as the overlay wants them.
        var actual = NSRange()
        let caret = textView.firstRect(forCharacterRange: NSRange(location: NSMaxRange(range), length: 0), actualRange: &actual)
        if caret.height > 1 { snapshot.caret = CGRect(x: caret.minX, y: caret.minY, width: 0, height: caret.height) }
        if range.length > 0 {
            snapshot.selectedText = text.substring(with: range)
            snapshot.selectionRect = textView.firstRect(forCharacterRange: range, actualRange: &actual)
        }
        let field = textView.isFieldEditor ? textView.delegate as? NSTextField : nil
        let frameView: NSView = field ?? textView.enclosingScrollView ?? textView
        snapshot.fieldFrame = window.convertToScreen(frameView.convert(frameView.bounds, to: nil))
        snapshot.windowTitle = window.title
        snapshot.placeholder = field?.placeholderString
        if let font = (textView.typingAttributes[.font] as? NSFont) ?? textView.font {
            snapshot.fontName = font.fontName
            snapshot.fontSize = font.pointSize
        }
        let color = (textView.typingAttributes[.foregroundColor] as? NSColor) ?? textView.textColor
        snapshot.textColor = color.flatMap { CompletionTextColor(cgColor: $0.cgColor) }
        return snapshot
    }

    /// Whether the field is a code editor or terminal, from the web classes of the field and the elements around it (Electron
    /// editors are web pages: Monaco, xterm.js) and its role description.
    private static func isCode(_ element: AXUIElement, roleDescription: String?) -> Bool {
        var classes: [[String]] = []
        var current = element
        for _ in 0..<CompletionFieldKind.depth {
            let attrs = copyAttributes(current, names: Self.codeAttributeNames)
            classes.append((attrs["AXDOMClassList"] as? [String]) ?? [])
            guard let parent = elementValue(attrs[kAXParentAttribute]) else { break }
            current = parent
        }
        return CompletionFieldKind.isCode(classes: classes, roleDescription: roleDescription)
    }

    // MARK: Which element

    private static func focusedElement() -> AXUIElement? {
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, 0.25)
        if let element: AXUIElement = attribute(system, kAXFocusedUIElementAttribute) {
            AXUIElementSetMessagingTimeout(element, 0.25)
            return element
        }
        guard let app = NSWorkspace.shared.frontmostApplication else { return nil }
        let owner = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(owner, 0.25)
        return attribute(owner, kAXFocusedUIElementAttribute)
    }

    /// A field you write in (see `CompletionFieldKind.isWritable`): a text field or area, or (in browsers) an editable web
    /// element. Not a slider or stepper whose value can be set, a search box, an address bar or a page you only read.
    private static func isEditable(_ element: AXUIElement, role: String?, subrole: String?, roleDescription: String?,
                                   identifier: String?, label: String?, editable: Bool, hasValue: Bool) -> Bool {
        var field = CompletionFieldKind.Element(
            role: role, subrole: subrole, roleDescription: roleDescription, identifier: identifier,
            label: label, settable: false, editable: editable, textValue: hasValue
        )
        // Nearly always decided by what is known already. Whether the value can be set only matters for an element of another
        // kind that has a text value, and asking is another round trip to the app, on every read.
        if CompletionFieldKind.isWritable(field) { return true }
        guard hasValue else { return false }
        var settable: DarwinBoolean = false
        guard AXUIElementIsAttributeSettable(element, kAXValueAttribute as CFString, &settable) == .success, settable.boolValue else { return false }
        field.settable = true
        return CompletionFieldKind.isWritable(field)
    }

    // MARK: Text

    /// Web content gives spaces as non-breaking spaces, and some editors end with an object replacement character.
    ///
    /// The result is a native Swift string. What Accessibility gives is a wrapped UTF-16 `NSString` as soon as the text holds
    /// one "é" or "’", and every count, prefix or comparison of it is then some forty times slower (5 ms per count of an
    /// 80 000-character document), several times per key on the main thread. Copied here once, on the reading queue.
    private static func clean(_ text: String) -> String {
        var text = text
        text.makeContiguousUTF8()
        guard text.contains("\u{00A0}") || text.contains("\u{FFFC}") else { return text }
        text = text.replacingOccurrences(of: "\u{00A0}", with: " ").replacingOccurrences(of: "\u{FFFC}", with: "")
        text.makeContiguousUTF8()
        return text
    }

    /// Before and after the cursor from text markers: from the start of the field to the selection, and from the selection to
    /// the end.
    private static func markerText(in element: AXUIElement) -> AutocompleteFieldSnapshot? {
        var selection: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, "AXSelectedTextMarkerRange" as CFString, &selection) == .success, let selection,
              let whole = parameterized(element, "AXTextMarkerRangeForUIElement", element),
              let fieldStart = AXTextMarkerRangeCopyStartMarker(whole), let fieldEnd = AXTextMarkerRangeCopyEndMarker(whole),
              let selectionStart = AXTextMarkerRangeCopyStartMarker(selection), let selectionEnd = AXTextMarkerRangeCopyEndMarker(selection),
              let beforeRange = AXTextMarkerRangeCreate(nil, fieldStart, selectionStart),
              let afterRange = AXTextMarkerRangeCreate(nil, selectionEnd, fieldEnd) else { return nil }
        let before = string(element, beforeRange) ?? ""
        let after = string(element, afterRange) ?? ""
        let selected = string(element, selection) ?? ""
        var snapshot = AutocompleteFieldSnapshot(before: clean(before), after: clean(after), hasSelection: !selected.isEmpty, caret: nil)
        snapshot.selectedText = selected
        return snapshot
    }

    private static func string(_ element: AXUIElement, _ range: CFTypeRef) -> String? {
        parameterized(element, "AXStringForTextMarkerRange", range) as? String
    }

    private static func parameterized(_ element: AXUIElement, _ name: String, _ parameter: CFTypeRef) -> CFTypeRef? {
        var value: CFTypeRef?
        guard AXUIElementCopyParameterizedAttributeValue(element, name as CFString, parameter, &value) == .success else { return nil }
        return value
    }

    /// The font and colour of one character, from the attributed string the app gives for it.
    private static func font(in element: AXUIElement, at location: Int) -> (name: String?, size: CGFloat, color: CompletionTextColor?)? {
        var range = CFRange(location: location, length: 1)
        guard let parameter = AXValueCreate(.cfRange, &range),
              let value = parameterized(element, kAXAttributedStringForRangeParameterizedAttribute, parameter),
              let attributed = value as? NSAttributedString, attributed.length > 0,
              let font = attributed.attribute(NSAttributedString.Key("AXFont"), at: 0, effectiveRange: nil) as? [String: Any],
              let size = (font["AXFontSize"] as? NSNumber).map({ CGFloat($0.doubleValue) }), size >= 6, size <= 96 else { return nil }
        let color = attributed.attribute(NSAttributedString.Key("AXForegroundColor"), at: 0, effectiveRange: nil)
        return (font["AXFontName"] as? String, size, color.flatMap(CompletionTextColor.init(axValue:)))
    }

    // MARK: Values

    private static func copyAttributes(_ element: AXUIElement, names: [String]) -> [String: CFTypeRef] {
        var values: CFArray?
        let status = AXUIElementCopyMultipleAttributeValues(element, names as CFArray, [], &values)
        guard status == .success, let list = values as? [Any] else { return [:] }
        var result: [String: CFTypeRef] = [:]
        result.reserveCapacity(names.count)
        let errorType = AXValueGetTypeID()
        for (name, raw) in zip(names, list) {
            let ref = raw as AnyObject
            if CFGetTypeID(ref) == errorType, AXValueGetType(ref as! AXValue) == .axError { continue }
            result[name] = ref
        }
        return result
    }

    private static func elementValue(_ ref: CFTypeRef?) -> AXUIElement? {
        guard let ref, CFGetTypeID(ref) == AXUIElementGetTypeID() else { return nil }
        return (ref as! AXUIElement)
    }

    private static func cgPointValue(_ ref: CFTypeRef?) -> CGPoint? {
        guard let ref, CFGetTypeID(ref) == AXValueGetTypeID() else { return nil }
        var point = CGPoint.zero
        return AXValueGetValue(ref as! AXValue, .cgPoint, &point) ? point : nil
    }

    private static func cgSizeValue(_ ref: CFTypeRef?) -> CGSize? {
        guard let ref, CFGetTypeID(ref) == AXValueGetTypeID() else { return nil }
        var size = CGSize.zero
        return AXValueGetValue(ref as! AXValue, .cgSize, &size) ? size : nil
    }

    private static func cfRangeValue(_ ref: CFTypeRef?) -> CFRange? {
        guard let ref, CFGetTypeID(ref) == AXValueGetTypeID() else { return nil }
        var range = CFRange()
        return AXValueGetValue(ref as! AXValue, .cfRange, &range) ? range : nil
    }

    private static func attribute<T>(_ element: AXUIElement, _ name: String) -> T? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success, let value else { return nil }
        if T.self == AXUIElement.self {
            return CFGetTypeID(value) == AXUIElementGetTypeID() ? (value as! T) : nil
        }
        return value as? T
    }

    private static func bounds(in element: AXUIElement, location: Int, length: Int) -> CGRect? {
        var range = CFRange(location: location, length: length)
        guard let parameter = AXValueCreate(.cfRange, &range),
              let value = parameterized(element, kAXBoundsForRangeParameterizedAttribute, parameter),
              CFGetTypeID(value) == AXValueGetTypeID() else { return nil }
        var rect = CGRect.zero
        // A rect at the screen's corner is an app's way of saying it does not know (Notes, for the end of the text).
        guard AXValueGetValue(value as! AXValue, .cgRect, &rect), rect.height > 1, rect.height < 400, rect.origin != .zero else { return nil }
        return rect
    }

    private static func lineRange(in element: AXUIElement, containing location: Int) -> CFRange? {
        guard let line = parameterized(element, kAXLineForIndexParameterizedAttribute, NSNumber(value: location)) as? NSNumber,
              let value = parameterized(element, kAXRangeForLineParameterizedAttribute, line as CFNumber),
              CFGetTypeID(value) == AXValueGetTypeID() else { return nil }
        var range = CFRange()
        return AXValueGetValue(value as! AXValue, .cfRange, &range) ? range : nil
    }

    // MARK: The cursor

    /// Where the next letter goes. Many apps answer badly for an empty range (x 0, the whole line, the next character), so the
    /// right edge of the character before the cursor comes first: the suggestion then starts exactly where the text ends and
    /// never covers it. Only when the cursor is on a new line (wrapped or after a return) does the empty range decide.
    private static func caretRect(in element: AXUIElement, at location: Int, text: NSString) -> CGRect? {
        let empty = bounds(in: element, location: location, length: 0)
        // The location comes from another app: never read past either end of the text it describes.
        let location = min(max(0, location), text.length)
        let previousIsNewline = location > 0 && [0x0A, 0x0D, 0x2028, 0x2029].contains(text.character(at: location - 1))
        if location > 0, !previousIsNewline, let previous = bounds(in: element, location: location - 1, length: 1),
           previous.width > 0, previous.width < 200 {
            return CompletionPlacement.caret(afterCharacter: previous, empty: empty)
        }
        // Notes and other rich text views often have no box for the last character, but do for the line it ends: the cursor
        // at the end of that line is at the line's right edge.
        if location > 0, !previousIsNewline, let line = lineRange(in: element, containing: location - 1),
           line.location >= 0, line.location < location {
            // The other app's line range is checked on both ends, so every index below lies inside the text.
            var length = min(max(0, line.length), text.length - line.location)
            while length > 0, line.location + length > location || [0x0A, 0x0D, 0x2028, 0x2029].contains(text.character(at: line.location + length - 1)) {
                length -= 1
            }
            if line.location + length == location, length > 0, let box = bounds(in: element, location: line.location, length: length),
               box.height < 100 {
                return CGRect(x: box.maxX, y: box.minY, width: 0, height: box.height)
            }
        }
        // Some apps give the whole line for an empty range: its left edge is the cursor only at the start of a line.
        if let empty, empty.height > 1, empty.width < 4 || location == 0 || previousIsNewline {
            return CGRect(x: empty.minX, y: empty.minY, width: 0, height: min(empty.height, 200))
        }
        // On a new line: the next character, when there is one, starts where the cursor is.
        if location < text.length, ![0x0A, 0x0D, 0x2028, 0x2029].contains(text.character(at: location)),
           let next = bounds(in: element, location: location, length: 1), next.width < 200 {
            return CGRect(x: next.minX, y: next.minY, width: 0, height: next.height)
        }
        return nil
    }

    private static func markerBounds(in element: AXUIElement, range: CFTypeRef) -> CGRect? {
        guard let value = parameterized(element, "AXBoundsForTextMarkerRange", range), CFGetTypeID(value) == AXValueGetTypeID() else { return nil }
        var rect = CGRect.zero
        guard AXValueGetValue(value as! AXValue, .cgRect, &rect), rect.height > 1 else { return nil }
        return rect
    }

    /// The cursor from the selected text-marker range (web content): the right edge of the character before it first, like
    /// `caretRect`.
    private static func markerCaret(in element: AXUIElement) -> CGRect? {
        var selection: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, "AXSelectedTextMarkerRange" as CFString, &selection) == .success, let selection,
              let end = AXTextMarkerRangeCopyEndMarker(selection) else { return nil }
        if let previous = parameterized(element, "AXPreviousTextMarkerForTextMarker", end),
           let range = AXTextMarkerRangeCreate(nil, previous, end), let box = markerBounds(in: element, range: range), box.width > 0,
           (string(element, range).map { !$0.contains("\n") } ?? true) {
            return CGRect(x: box.maxX, y: box.minY, width: 0, height: box.height)
        }
        if let caret = markerBounds(in: element, range: selection) {
            return CGRect(x: caret.minX, y: caret.minY, width: 0, height: caret.height)
        }
        if let next = parameterized(element, "AXNextTextMarkerForTextMarker", end),
           let range = AXTextMarkerRangeCreate(nil, end, next), let box = markerBounds(in: element, range: range) {
            return CGRect(x: box.minX, y: box.minY, width: 0, height: box.height)
        }
        return nil
    }

    /// Up from the field to the web area around it, and its host.
    private static func site(containing element: AXUIElement) -> String? {
        var current = element
        for _ in 0..<40 {
            let attrs = copyAttributes(current, names: Self.siteAttributeNames)
            if (attrs[kAXRoleAttribute] as? String) == "AXWebArea" {
                let url = attrs[kAXURLAttribute] as? URL
                return url?.host.map { $0.hasPrefix("www.") ? String($0.dropFirst(4)) : $0 }
            }
            guard let parent = elementValue(attrs[kAXParentAttribute]) else { return nil }
            current = parent
        }
        return nil
    }
}

/// Types into the focused field with key events that carry the characters themselves, so the clipboard is untouched; or, for
/// an app set to it, pastes (see `CompletionInsertMode`). The events carry a mark, so Tabwise's key watcher knows they are not
/// the user's.
enum AutocompleteTyper {
    static let marker: Int64 = 0x4E4F4F4B
    /// Some apps cut off longer strings.
    private static let chunk = 20

    /// Deletes `count` characters before the cursor, then types `text` (emoji, typo fixes, other words).
    @MainActor static func replace(last count: Int, with text: String, mode: CompletionInsertMode = .keys) {
        let source = CGEventSource(stateID: .combinedSessionState)
        for _ in 0..<count {
            for isDown in [true, false] {
                guard let event = CGEvent(keyboardEventSource: source, virtualKey: 51, keyDown: isDown) else { continue }
                event.flags = []
                event.setIntegerValueField(.eventSourceUserData, value: marker)
                event.post(tap: .cgSessionEventTap)
            }
        }
        type(text, mode: mode)
    }

    /// Presses one key (an accept key held while a suggestion was on its way, passed on after all).
    static func press(keyCode: Int, flags: CGEventFlags) {
        let source = CGEventSource(stateID: .combinedSessionState)
        for isDown in [true, false] {
            guard let event = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(keyCode), keyDown: isDown) else { continue }
            event.flags = flags
            event.setIntegerValueField(.eventSourceUserData, value: marker)
            event.post(tap: .cgSessionEventTap)
        }
    }

    /// - Parameter mode: `.oneByOne` for apps that take only the first character of each key event.
    @MainActor static func type(_ text: String, mode: CompletionInsertMode = .keys) {
        if mode == .paste { return paste(text) }
        if mode == .spaceKey {
            // Each space a press of the space bar, the text between as usual.
            for (index, part) in text.split(separator: " ", omittingEmptySubsequences: false).enumerated() {
                if index > 0 { press(keyCode: 49, flags: []) }
                if !part.isEmpty { type(String(part)) }
            }
            return
        }
        let source = CGEventSource(stateID: .combinedSessionState)
        let pieces: [[UInt16]] = mode == .oneByOne ? text.map { Array(String($0).utf16) } : chunks(of: Array(text.utf16))
        for piece in pieces {
            for isDown in [true, false] {
                guard let event = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: isDown) else { continue }
                event.flags = []
                event.keyboardSetUnicodeString(stringLength: piece.count, unicodeString: piece)
                event.setIntegerValueField(.eventSourceUserData, value: marker)
                event.post(tap: .cgSessionEventTap)
            }
        }
    }

    /// What was on the clipboard before the last paste, put back once the app has taken the text.
    @MainActor private static var saved: (items: [[NSPasteboard.PasteboardType: Data]], count: Int)?
    @MainActor private static var restoreWork: DispatchWorkItem?

    /// Puts `text` on the clipboard, marked as there for a moment (clipboard managers skip it, see nspasteboard.org), presses
    /// ⌘V, and puts back what was there before. Pastes in quick succession keep the first saved contents.
    @MainActor private static func paste(_ text: String) {
        let board = NSPasteboard.general
        if saved == nil {
            let items = (board.pasteboardItems ?? []).map { item in
                Dictionary(item.types.compactMap { type in item.data(forType: type).map { (type, $0) } }) { first, _ in first }
            }
            saved = (items, board.changeCount)
        }
        board.clearContents()
        board.setString(text, forType: .string)
        board.setData(Data(), forType: NSPasteboard.PasteboardType("org.nspasteboard.TransientType"))
        let ours = board.changeCount
        press(keyCode: 9, flags: .maskCommand)
        restoreWork?.cancel()
        let work = DispatchWorkItem {
            MainActor.assumeIsolated {
                defer { saved = nil }
                // Something else was copied meanwhile: that stays.
                guard let saved, board.changeCount == ours else { return }
                board.clearContents()
                let items = saved.items.map { contents in
                    let item = NSPasteboardItem()
                    for (type, data) in contents { item.setData(data, forType: type) }
                    return item
                }
                if !items.isEmpty { board.writeObjects(items) }
            }
        }
        restoreWork = work
        // Apps read the clipboard when they handle ⌘V, which can take a moment in a busy web app.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.4, execute: work)
    }

    private static func chunks(of units: [UInt16]) -> [[UInt16]] {
        var result: [[UInt16]] = []
        var start = 0
        while start < units.count {
            var end = min(start + chunk, units.count)
            // Never between the halves of a surrogate pair.
            if end < units.count, UTF16.isLeadSurrogate(units[end - 1]) { end -= 1 }
            result.append(Array(units[start..<end]))
            start = end
        }
        return result
    }
}

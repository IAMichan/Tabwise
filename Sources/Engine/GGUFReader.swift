import Foundation

/// What a GGUF model file says about itself (the header and the first metadata entries).
struct GGUFInfo: Equatable {
    var version: UInt32
    /// `general.architecture`, e.g. "llama", "qwen3", "gemma3".
    var architecture: String?
    /// `general.name`, the model's own name.
    var name: String?
    /// `<architecture>.context_length`: how many tokens the model was trained to read at once.
    var contextLength: Int?
}

/// Reads the header of a GGUF file (the format llama.cpp loads) without loading the model, to recognise a file and show
/// what it is. Foundation only; every read is bounds-checked, so a damaged or foreign file gives nil instead of a crash.
enum GGUFReader {
    /// The metadata sits at the start of the file; the weights come after it. Almost all models put architecture,
    /// name and context length before the huge tokenizer array, so try a small 64 KB read first and only read up to
    /// 4 MB if any of the three fields has not been found yet.
    static let initialHeadBytes = 64 * 1024
    static let headBytes = 4 * 1024 * 1024

    static func read(_ url: URL) -> GGUFInfo? {
        guard let handle = try? FileHandle(forReadingFrom: url) else { return nil }
        defer { try? handle.close() }
        guard var head = try? handle.read(upToCount: initialHeadBytes) else { return nil }
        let first = parse(head)
        if let first, first.architecture != nil, first.name != nil, first.contextLength != nil {
            return first
        }
        if first == nil || head.count < initialHeadBytes {
            return first
        }
        guard let rest = try? handle.read(upToCount: headBytes - head.count), !rest.isEmpty else {
            return first
        }
        head.append(rest)
        return parse(head)
    }

    static func parse(_ data: Data) -> GGUFInfo? {
        data.withUnsafeBytes { raw -> GGUFInfo? in
            var cursor = Cursor(bytes: raw)
            guard cursor.hasMagicGGUF(),
                  let version = cursor.u32(), (1...3).contains(version),
                  cursor.u64() != nil,                    // tensor count
                  let entries = cursor.u64() else { return nil }
            var info = GGUFInfo(version: version)
            for _ in 0..<min(entries, 4_096) {
                guard let key = cursor.string(), let type = cursor.u32() else { break }
                if type == 8, let value = cursor.string() {
                    if key == "general.architecture" { info.architecture = value }
                    if key == "general.name" { info.name = value }
                } else if (type == 4 || type == 5 || type == 10 || type == 11), key.hasSuffix(".context_length") {
                    guard let value = cursor.integer(type: type) else { break }
                    if key == (info.architecture ?? "") + ".context_length" { info.contextLength = Int(clamping: value) }
                } else if !cursor.skip(type: type) {
                    break
                }
                if info.architecture != nil, info.name != nil, info.contextLength != nil { break }
            }
            return info
        }
    }

    /// A zero-copy little-endian reader over a raw byte buffer that never reads past the end.
    private struct Cursor {
        let bytes: UnsafeRawBufferPointer
        var position = 0

        init(bytes: UnsafeRawBufferPointer) { self.bytes = bytes }

        mutating func hasMagicGGUF() -> Bool {
            guard bytes.count - position >= 4 else { return false }
            let ok = bytes[position] == 0x47 && bytes[position + 1] == 0x47
                && bytes[position + 2] == 0x55 && bytes[position + 3] == 0x46
            position += 4
            return ok
        }

        mutating func advance(_ count: Int) -> Bool {
            guard count >= 0, count <= bytes.count - position else { return false }
            position += count
            return true
        }

        mutating func u32() -> UInt32? {
            guard bytes.count - position >= 4 else { return nil }
            let value = UInt32(bytes[position])
                | (UInt32(bytes[position + 1]) << 8)
                | (UInt32(bytes[position + 2]) << 16)
                | (UInt32(bytes[position + 3]) << 24)
            position += 4
            return value
        }

        mutating func u64() -> UInt64? {
            guard bytes.count - position >= 8 else { return nil }
            let lo = UInt64(bytes[position])
                | (UInt64(bytes[position + 1]) << 8)
                | (UInt64(bytes[position + 2]) << 16)
                | (UInt64(bytes[position + 3]) << 24)
            let hi = UInt64(bytes[position + 4])
                | (UInt64(bytes[position + 5]) << 8)
                | (UInt64(bytes[position + 6]) << 16)
                | (UInt64(bytes[position + 7]) << 24)
            position += 8
            return lo | (hi << 32)
        }

        mutating func string() -> String? {
            guard let count = u64(), count <= UInt64(bytes.count - position) else { return nil }
            let length = Int(count)
            let slice = UnsafeRawBufferPointer(rebasing: bytes[position..<position + length])
            position += length
            return String(decoding: slice, as: UTF8.self)
        }

        mutating func integer(type: UInt32) -> UInt64? {
            switch type {
            case 4, 5: return u32().map { UInt64($0) }
            default: return u64()
            }
        }

        /// Steps over a value of this type; false when the value runs past what was read.
        mutating func skip(type: UInt32) -> Bool {
            switch type {
            case 0, 1, 7: return advance(1)
            case 2, 3: return advance(2)
            case 4, 5, 6: return advance(4)
            case 10, 11, 12: return advance(8)
            case 8:
                guard let count = u64(), count <= UInt64(bytes.count - position) else { return false }
                position += Int(count)
                return true
            case 9:
                guard let element = u32(), let count = u64() else { return false }
                let size: Int?
                switch element {
                case 0, 1, 7: size = 1
                case 2, 3: size = 2
                case 4, 5, 6: size = 4
                case 10, 11, 12: size = 8
                default: size = nil
                }
                if let size {
                    let (total, overflow) = count.multipliedReportingOverflow(by: UInt64(size))
                    return !overflow && total <= UInt64(bytes.count - position) && advance(Int(total))
                }
                guard count <= UInt64(bytes.count - position) else { return false }
                var done: UInt64 = 0
                while done < count {
                    if !skip(type: element) { return false }
                    done += 1
                }
                return true
            default: return false
            }
        }
    }
}

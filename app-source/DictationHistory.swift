import AppKit
import SwiftUI

enum AVAColor {
    static let background = NSColor(srgbRed: 0.075, green: 0.083, blue: 0.101, alpha: 1)
    static let surface = NSColor(srgbRed: 0.118, green: 0.130, blue: 0.152, alpha: 1)
    static let raised = NSColor(srgbRed: 0.185, green: 0.202, blue: 0.230, alpha: 1)
    static let silver = NSColor(srgbRed: 0.89, green: 0.92, blue: 0.96, alpha: 1)
    static let muted = NSColor(srgbRed: 0.64, green: 0.69, blue: 0.76, alpha: 1)
    static let border = NSColor(srgbRed: 0.24, green: 0.27, blue: 0.31, alpha: 1)
}

struct DictationEntry: Codable, Identifiable {
    let id: UUID
    let date: Date
    let text: String
    let language: String?
}

final class DictationHistory: ObservableObject {
    struct Draft {
        var text = ""
        var language: SpeechLanguage?
        var finishing = false
    }

    @Published private(set) var entries: [DictationEntry] = []
    @Published private(set) var notice: String?
    @Published private(set) var draft: Draft?
    private let file: URL
    private var loaded = false

    init(file: URL = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appendingPathComponent("AVA", isDirectory: true).appendingPathComponent("Dictations.json")) {
        self.file = file
        load()
    }

    private func load() {
        do {
            let saved = try JSONDecoder().decode([DictationEntry].self, from: Data(contentsOf: file))
            entries.append(contentsOf: saved)
            loaded = true
        } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
            loaded = true
        } catch {
            notice = "The saved dictation history couldn’t be opened."
        }
    }

    func add(id: UUID, text: String, language: SpeechLanguage?) {
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        if !loaded { load() }
        entries.insert(DictationEntry(id: id, date: .now, text: text, language: language?.rawValue), at: 0)
        guard loaded else { return }
        do {
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(),
                                                    withIntermediateDirectories: true)
            try JSONEncoder().encode(entries).write(to: file, options: .atomic)
            notice = nil
        } catch {
            notice = "New dictations couldn’t be saved to disk."
        }
    }

    func beginDraft(language: SpeechLanguage?) {
        draft = Draft(language: language)
    }

    func updateDraft(_ text: String, language: SpeechLanguage?) {
        guard var current = draft, current.text != text || current.language != language else { return }
        current.text = text
        current.language = language
        draft = current
    }

    func finishDraft() {
        draft?.finishing = true
    }

    func clearDraft() {
        draft = nil
    }
}

final class HistoryWindow: NSWindowController {
    init(history: DictationHistory) {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 525),
                              styleMask: [.titled, .closable, .miniaturizable, .resizable],
                              backing: .buffered, defer: false)
        window.title = "AVA"
        window.titlebarAppearsTransparent = true
        window.backgroundColor = AVAColor.background
        window.appearance = NSAppearance(named: .darkAqua)
        window.isReleasedWhenClosed = false
        window.contentViewController = NSHostingController(rootView: HistoryView(history: history))
        window.contentMinSize = NSSize(width: 350, height: 320)
        window.setContentSize(NSSize(width: 700, height: 525))
        window.center()
        super.init(window: window)
    }

    required init?(coder: NSCoder) { nil }
}

private struct HistoryView: View {
    @ObservedObject var history: DictationHistory

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 13) {
                Image(nsImage: NSApplication.shared.applicationIconImage)
                    .resizable()
                    .frame(width: 48, height: 48)
                    .accessibilityHidden(true)
                Text("Dictation history")
                    .font(.system(size: 26, weight: .semibold))
                    .accessibilityAddTraits(.isHeader)
                Spacer()
            }
            .padding(.horizontal, 22)
            .padding(.vertical, 16)

            Rectangle().fill(Color(nsColor: AVAColor.border)).frame(height: 1)

            if let notice = history.notice {
                Text(notice)
                    .font(.callout)
                    .foregroundStyle(Color(nsColor: AVAColor.muted))
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(16)
            }

            if history.entries.isEmpty && history.draft == nil {
                VStack(spacing: 9) {
                    Image(systemName: "waveform")
                        .font(.system(size: 28, weight: .medium))
                        .foregroundStyle(Color(nsColor: AVAColor.muted))
                        .accessibilityHidden(true)
                    Text("No dictations yet").font(.headline)
                    Text("Click the control above the Dock or hold Fn to dictate.")
                        .font(.callout)
                        .foregroundStyle(Color(nsColor: AVAColor.muted))
                        .multilineTextAlignment(.center)
                }
                .padding(24)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 10) {
                        if let draft = history.draft {
                            DraftRow(draft: draft)
                        }
                        ForEach(history.entries) { entry in
                            HistoryRow(entry: entry)
                        }
                    }
                    .padding(22)
                }
            }
        }
        .foregroundStyle(Color(nsColor: AVAColor.silver))
        .background(Color(nsColor: AVAColor.background))
        .preferredColorScheme(.dark)
    }
}

private struct DraftRow: View {
    let draft: DictationHistory.Draft

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            Label(draft.finishing ? "Finishing dictation…" : "Listening…", systemImage: "waveform")
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(Color(nsColor: AVAColor.muted))
            if !draft.text.isEmpty {
                TranscriptText(text: draft.text, language: draft.language?.rawValue)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 15)
        .padding(.vertical, 12)
        .background(Color(nsColor: AVAColor.surface), in: RoundedRectangle(cornerRadius: 12))
    }
}

private struct HistoryRow: View {
    let entry: DictationEntry

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            HStack {
                Text(entry.date, format: .dateTime.month(.abbreviated).day().year().hour().minute())
                    .font(.system(size: 12, weight: .medium, design: .monospaced))
                    .foregroundStyle(Color(nsColor: AVAColor.muted))
                Spacer()
                Button {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(entry.text, forType: .string)
                } label: {
                    Image(systemName: "document.on.document")
                        .frame(width: 26, height: 26)
                }
                .buttonStyle(.borderless)
                .help("Copy dictation")
                .accessibilityLabel("Copy dictation")
            }
            TranscriptText(text: entry.text, language: entry.language)
                .textSelection(.enabled)
        }
        .padding(.horizontal, 15)
        .padding(.vertical, 10)
        .background(Color(nsColor: AVAColor.surface), in: RoundedRectangle(cornerRadius: 12))
        .overlay {
            RoundedRectangle(cornerRadius: 12).strokeBorder(Color(nsColor: AVAColor.border).opacity(0.65))
        }
    }
}

private struct TranscriptText: View {
    let text: String
    let language: String?

    var body: some View {
        Text(text)
            .font(.system(size: 15))
            .lineSpacing(4)
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .environment(\.layoutDirection, language == "fa" ? .rightToLeft : .leftToRight)
            .fixedSize(horizontal: false, vertical: true)
    }
}

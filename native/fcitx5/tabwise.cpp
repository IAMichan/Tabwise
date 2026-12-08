// Tabwise for fcitx5: suggestions as you type, in any Wayland (and XWayland) app on Linux.
//
// On Wayland only the input method sees the keys and the text around the cursor, so this addon does the typing side:
// it watches every key (before the active keyboard layout), asks the Tabwise daemon (`tabwise daemon`, a Unix socket)
// for a suggestion, shows it at the cursor, and commits it on Tab. Everything runs on fcitx's own event loop: no
// threads, nothing blocks a key.
//
// - Tab: the next word. Shift+Tab: the whole suggestion. Escape: away.
// - Typing what the suggestion says keeps the rest (no new request).
// - Context: the app's surrounding text when it gives it (GTK, Qt, Chromium with --enable-wayland-ime), otherwise what
//   was typed since the field got focus.
// - Quiet in password fields, with other input methods than a keyboard layout (Pinyin, Mozc, …) and in apps listed in
//   Tabwise's config (`disabled_apps`, checked by the daemon).

#include <fcitx-utils/event.h>
#include <fcitx-utils/key.h>
#include <fcitx-utils/log.h>
#include <fcitx/addonfactory.h>
#include <fcitx/addoninstance.h>
#include <fcitx/addonmanager.h>
#include <fcitx/event.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputpanel.h>
#include <fcitx/instance.h>
#include <fcitx/text.h>

#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>
#include <fcntl.h>
#include <cerrno>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <memory>
#include <string>
#include <vector>

namespace {

FCITX_DEFINE_LOG_CATEGORY(tabwise_log, "tabwise");
#define TW_DEBUG() FCITX_LOGC(tabwise_log, Debug)
#define TW_INFO() FCITX_LOGC(tabwise_log, Info)

// ---- small UTF-8 and JSON helpers -------------------------------------------------------------------------------

size_t utf8Len(unsigned char c) {
    if (c < 0x80) return 1;
    if ((c >> 5) == 0x6) return 2;
    if ((c >> 4) == 0xE) return 3;
    if ((c >> 3) == 0x1E) return 4;
    return 1;
}

// Byte offset of character `chars` in `s` (clamped to the end).
size_t byteOffset(const std::string &s, size_t chars) {
    size_t i = 0;
    while (chars > 0 && i < s.size()) {
        i += utf8Len(static_cast<unsigned char>(s[i]));
        --chars;
    }
    return std::min(i, s.size());
}

void popChar(std::string &s) {
    if (s.empty()) return;
    size_t i = s.size() - 1;
    while (i > 0 && (static_cast<unsigned char>(s[i]) & 0xC0) == 0x80) --i;
    s.erase(i);
}

std::string jsonEscape(const std::string &s) {
    std::string out;
    out.reserve(s.size() + 8);
    for (unsigned char c : s) {
        switch (c) {
        case '"': out += "\\\""; break;
        case '\\': out += "\\\\"; break;
        case '\n': out += "\\n"; break;
        case '\r': out += "\\r"; break;
        case '\t': out += "\\t"; break;
        default:
            if (c < 0x20) {
                char buf[8];
                snprintf(buf, sizeof(buf), "\\u%04x", c);
                out += buf;
            } else {
                out += static_cast<char>(c);
            }
        }
    }
    return out;
}

void appendUtf8(std::string &out, uint32_t cp) {
    if (cp < 0x80) {
        out += static_cast<char>(cp);
    } else if (cp < 0x800) {
        out += static_cast<char>(0xC0 | (cp >> 6));
        out += static_cast<char>(0x80 | (cp & 0x3F));
    } else if (cp < 0x10000) {
        out += static_cast<char>(0xE0 | (cp >> 12));
        out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
        out += static_cast<char>(0x80 | (cp & 0x3F));
    } else {
        out += static_cast<char>(0xF0 | (cp >> 18));
        out += static_cast<char>(0x80 | ((cp >> 12) & 0x3F));
        out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
        out += static_cast<char>(0x80 | (cp & 0x3F));
    }
}

// The string value of "key" in a flat JSON object (as the daemon writes it).
bool jsonString(const std::string &line, const std::string &key, std::string &out) {
    std::string needle = "\"" + key + "\":";
    size_t p = line.find(needle);
    if (p == std::string::npos) return false;
    p += needle.size();
    while (p < line.size() && line[p] == ' ') ++p;
    if (p >= line.size() || line[p] != '"') return false;
    ++p;
    out.clear();
    while (p < line.size() && line[p] != '"') {
        char c = line[p++];
        if (c != '\\') {
            out += c;
            continue;
        }
        if (p >= line.size()) break;
        char e = line[p++];
        switch (e) {
        case 'n': out += '\n'; break;
        case 'r': out += '\r'; break;
        case 't': out += '\t'; break;
        case 'b': out += '\b'; break;
        case 'f': out += '\f'; break;
        case 'u': {
            if (p + 4 > line.size()) return false;
            uint32_t cp = std::strtoul(line.substr(p, 4).c_str(), nullptr, 16);
            p += 4;
            if (cp >= 0xD800 && cp < 0xDC00 && p + 6 <= line.size() && line[p] == '\\' && line[p + 1] == 'u') {
                uint32_t low = std::strtoul(line.substr(p + 2, 4).c_str(), nullptr, 16);
                p += 6;
                cp = 0x10000 + ((cp - 0xD800) << 10) + (low - 0xDC00);
            }
            appendUtf8(out, cp);
            break;
        }
        default: out += e;
        }
    }
    return true;
}

bool jsonNumber(const std::string &line, const std::string &key, uint64_t &out) {
    std::string needle = "\"" + key + "\":";
    size_t p = line.find(needle);
    if (p == std::string::npos) return false;
    out = std::strtoull(line.c_str() + p + needle.size(), nullptr, 10);
    return true;
}

// The next "whitespace* word" piece without the punctuation stuck to it ("there," gives "there", then ","), as the
// Windows app takes it: a wrong period is not typed along with the word. Punctuation on its own is one piece.
size_t nextChunkLength(const std::string &s) {
    size_t i = 0;
    while (i < s.size() && (s[i] == ' ' || s[i] == '\t')) ++i;
    size_t end = i;
    while (end < s.size() && s[end] != ' ' && s[end] != '\t') ++end;
    auto isMark = [](char c) { return c == '.' || c == ',' || c == '!' || c == '?' || c == ';' || c == ':'; };
    size_t wordEnd = end;
    while (wordEnd > i && isMark(s[wordEnd - 1])) --wordEnd;
    return wordEnd > i ? wordEnd : end;
}

bool endsWith(const std::string &s, const std::string &end) {
    return s.size() >= end.size() && s.compare(s.size() - end.size(), end.size(), end) == 0;
}

std::string readDisplayMode() {
    const char *xdg = getenv("XDG_CONFIG_HOME");
    std::string path = xdg && *xdg ? std::string(xdg) : std::string(getenv("HOME") ? getenv("HOME") : "") + "/.config";
    path += "/tabwise/config.toml";
    std::ifstream in(path);
    std::string line;
    while (std::getline(in, line)) {
        if (line.rfind("linux_display", 0) == 0) {
            return line.find("inline") != std::string::npos ? "inline" : "popup";
        }
    }
    return "popup";
}

} // namespace

class Tabwise : public fcitx::AddonInstance {
public:
    explicit Tabwise(fcitx::Instance *instance) : instance_(instance) {
        using namespace fcitx;
        inlineMode_ = readDisplayMode() == "inline";
        handlers_.emplace_back(instance_->watchEvent(EventType::InputContextKeyEvent, EventWatcherPhase::PreInputMethod,
                                                     [this](Event &event) { onKey(static_cast<KeyEvent &>(event)); }));
        handlers_.emplace_back(instance_->watchEvent(EventType::InputContextFocusOut, EventWatcherPhase::Default, [this](Event &event) {
            auto *ic = static_cast<InputContextEvent &>(event).inputContext();
            hide(ic);
            buffer_.clear();
            bufferValid_ = false;
        }));
        handlers_.emplace_back(instance_->watchEvent(EventType::InputContextFocusIn, EventWatcherPhase::Default, [this](Event &) {
            buffer_.clear();
            bufferValid_ = true;
            inlineMode_ = readDisplayMode() == "inline";
        }));
        handlers_.emplace_back(instance_->watchEvent(EventType::InputContextReset, EventWatcherPhase::Default, [this](Event &event) {
            // The app moved the cursor (a click) or replaced the text.
            auto *ic = static_cast<InputContextEvent &>(event).inputContext();
            if (committing_) return;
            hide(ic);
            buffer_.clear();
            bufferValid_ = false;
        }));
        TW_INFO() << "Tabwise addon loaded (" << (inlineMode_ ? "inline" : "popup") << ")";
    }

    ~Tabwise() override { disconnect(); }

private:
    fcitx::Instance *instance_;
    std::vector<std::unique_ptr<fcitx::HandlerTableEntry<fcitx::EventHandler>>> handlers_;

    // The daemon connection.
    int fd_ = -1;
    std::unique_ptr<fcitx::EventSourceIO> io_;
    std::string readBuffer_;
    uint64_t lastConnectAttempt_ = 0;

    // The request in flight and the timer that sends it.
    std::unique_ptr<fcitx::EventSourceTime> timer_;
    uint64_t nextId_ = 0;
    uint64_t pendingId_ = 0;
    uint64_t keySerial_ = 0;
    uint64_t pendingSerial_ = 0;
    std::string pendingBefore_;
    fcitx::TrackableObjectReference<fcitx::InputContext> pendingIc_;
    bool continuing_ = false;
    int retries_ = 0;
    std::string beforeAtKey_;
    // The character the last key typed ("" for other keys): the text before the cursor must end with it.
    std::string typedAtKey_;

    // The suggestion on screen.
    std::string suggestion_;
    std::string shownBefore_;
    fcitx::TrackableObjectReference<fcitx::InputContext> shownIc_;

    // What was typed since the field got focus, for apps without surrounding text.
    std::string buffer_;
    bool bufferValid_ = true;

    bool inlineMode_ = false;
    bool committing_ = false;

    // ---- the daemon ---------------------------------------------------------------------------------------------

    static std::string socketPath() {
        const char *runtime = getenv("XDG_RUNTIME_DIR");
        return std::string(runtime && *runtime ? runtime : "/tmp") + "/tabwise.sock";
    }

    void disconnect() {
        io_.reset();
        if (fd_ >= 0) close(fd_);
        fd_ = -1;
        readBuffer_.clear();
    }

    bool connectDaemon() {
        if (fd_ >= 0) return true;
        uint64_t now = fcitx::now(CLOCK_MONOTONIC);
        if (now - lastConnectAttempt_ < 2000000) return false; // at most every 2 s
        lastConnectAttempt_ = now;
        int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if (fd < 0) return false;
        sockaddr_un addr{};
        addr.sun_family = AF_UNIX;
        std::string path = socketPath();
        strncpy(addr.sun_path, path.c_str(), sizeof(addr.sun_path) - 1);
        if (::connect(fd, reinterpret_cast<sockaddr *>(&addr), sizeof(addr)) != 0) {
            close(fd);
            return false;
        }
        fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK);
        fd_ = fd;
        io_ = instance_->eventLoop().addIOEvent(fd_, fcitx::IOEventFlags{fcitx::IOEventFlag::In, fcitx::IOEventFlag::Err, fcitx::IOEventFlag::Hup},
                                                [this](fcitx::EventSourceIO *, int, fcitx::IOEventFlags flags) {
                                                    onReadable(flags);
                                                    return true;
                                                });
        TW_INFO() << "connected to the Tabwise daemon";
        return true;
    }

    void send(const std::string &line) {
        if (!connectDaemon()) return;
        size_t done = 0;
        while (done < line.size()) {
            ssize_t n = ::write(fd_, line.data() + done, line.size() - done);
            if (n < 0) {
                if (errno == EINTR) continue;
                disconnect();
                return;
            }
            done += static_cast<size_t>(n);
        }
    }

    void onReadable(fcitx::IOEventFlags flags) {
        char buf[4096];
        while (true) {
            ssize_t n = ::read(fd_, buf, sizeof(buf));
            if (n > 0) {
                readBuffer_.append(buf, static_cast<size_t>(n));
                continue;
            }
            if (n == 0 || (n < 0 && errno != EAGAIN && errno != EINTR)) {
                disconnect();
                return;
            }
            break;
        }
        (void)flags;
        size_t nl;
        while ((nl = readBuffer_.find('\n')) != std::string::npos) {
            std::string line = readBuffer_.substr(0, nl);
            readBuffer_.erase(0, nl + 1);
            onAnswer(line);
        }
    }

    // ---- reading the field --------------------------------------------------------------------------------------

    bool usable(fcitx::InputContext *ic) {
        using namespace fcitx;
        if (!ic || !ic->hasFocus()) return false;
        auto caps = ic->capabilityFlags();
        if (caps.test(CapabilityFlag::Password) || caps.test(CapabilityFlag::Sensitive)) return false;
        // Only with a plain keyboard layout: other input methods have their own preedit and candidates.
        return instance_->inputMethod(ic).rfind("keyboard-", 0) == 0;
    }

    bool hasSurrounding(fcitx::InputContext *ic) {
        return ic->capabilityFlags().test(fcitx::CapabilityFlag::SurroundingText) && ic->surroundingText().isValid();
    }

    // The text before the cursor and the rest of the line after it.
    bool context(fcitx::InputContext *ic, std::string &before, std::string &after) {
        if (hasSurrounding(ic)) {
            const auto &st = ic->surroundingText();
            if (st.cursor() != st.anchor()) return false; // a selection
            const std::string &text = st.text();
            size_t cut = byteOffset(text, st.cursor());
            before = text.substr(0, cut);
            std::string rest = text.substr(cut);
            after = rest.substr(0, rest.find('\n'));
            return true;
        }
        if (!bufferValid_) return false;
        before = buffer_;
        after.clear();
        return true;
    }

    // ---- showing ------------------------------------------------------------------------------------------------

    void display(fcitx::InputContext *ic, const std::string &text) {
        using namespace fcitx;
        if (inlineMode_) {
            Text preedit;
            if (!text.empty()) {
                preedit.append(text, TextFormatFlag::DontCommit);
                preedit.setCursor(0);
            }
            ic->inputPanel().setClientPreedit(preedit);
            ic->updatePreedit();
        } else {
            ic->inputPanel().setAuxUp(text.empty() ? Text() : Text(text));
        }
        ic->updateUserInterface(UserInterfaceComponent::InputPanel);
    }

    void hide(fcitx::InputContext *ic) {
        if (!suggestion_.empty()) {
            auto *shown = shownIc_.get();
            if (shown) display(shown, "");
            else if (ic) display(ic, "");
        }
        suggestion_.clear();
        shownIc_.unwatch();
    }

    void show(fcitx::InputContext *ic, const std::string &text, const std::string &before) {
        suggestion_ = text;
        shownBefore_ = before;
        shownIc_ = ic->watch();
        display(ic, text);
    }

    // ---- requests -----------------------------------------------------------------------------------------------

    void schedule(fcitx::InputContext *ic, uint64_t delayUs) {
        pendingIc_ = ic->watch();
        timer_ = instance_->eventLoop().addTimeEvent(CLOCK_MONOTONIC, fcitx::now(CLOCK_MONOTONIC) + delayUs, 1000,
                                                     [this](fcitx::EventSourceTime *, uint64_t) {
                                                         onTimer();
                                                         return false;
                                                     });
    }

    void onTimer() {
        auto *ic = pendingIc_.get();
        if (!ic || !usable(ic)) return;
        std::string before, after;
        if (!context(ic, before, after)) return;
        // The app has not sent the text after the key yet: look again shortly. With fast typing the text can lag more
        // than one key behind ("…you a" while "…you as" is typed), so it must also end with the character just typed.
        const bool stale = hasSurrounding(ic) && (before == beforeAtKey_ || !endsWith(before, typedAtKey_));
        if (stale && retries_ < 3) {
            ++retries_;
            schedule(ic, 20000);
            return;
        }
        // Still old text: a suggestion for it would be wrong ("s soon as possible." after "as"). The next key asks again.
        if (stale && !endsWith(before, typedAtKey_)) return;
        // Typing along with the suggestion keeps it.
        if (!suggestion_.empty() && shownIc_.get() == ic && before.size() >= shownBefore_.size() &&
            before.compare(0, shownBefore_.size(), shownBefore_) == 0) {
            std::string typed = before.substr(shownBefore_.size());
            if (typed.empty()) {
                display(ic, suggestion_);
                return;
            }
            if (suggestion_.compare(0, typed.size(), typed) == 0 && suggestion_.size() > typed.size()) {
                show(ic, suggestion_.substr(typed.size()), before);
                return;
            }
        }
        hide(ic);
        pendingId_ = ++nextId_;
        pendingSerial_ = keySerial_;
        pendingBefore_ = before;
        std::string line = "{\"id\":" + std::to_string(pendingId_) + ",\"before\":\"" + jsonEscape(before) + "\",\"after\":\"" +
                           jsonEscape(after) + "\",\"app\":\"" + jsonEscape(ic->program()) + "\",\"continuing\":" +
                           (continuing_ ? "true" : "false") + "}\n";
        send(line);
    }

    void onAnswer(const std::string &line) {
        uint64_t id = 0;
        std::string text;
        if (!jsonNumber(line, "id", id) || !jsonString(line, "text", text)) return;
        if (id != pendingId_ || text.empty()) return;
        // A key came in after the request: this answer is for older text.
        if (pendingSerial_ != keySerial_) return;
        auto *ic = pendingIc_.get();
        if (!ic || !usable(ic)) return;
        std::string before, after;
        if (!context(ic, before, after) || before != pendingBefore_) return;
        show(ic, text, before);
    }

    // ---- keys ---------------------------------------------------------------------------------------------------

    void commit(fcitx::InputContext *ic, const std::string &text) {
        committing_ = true;
        display(ic, "");
        ic->commitString(text);
        committing_ = false;
        buffer_ += text;
    }

    void onKey(fcitx::KeyEvent &event) {
        using namespace fcitx;
        auto *ic = event.inputContext();
        // Shift, Ctrl, … on their own change nothing: Shift is pressed before Shift+Tab, and hiding the suggestion on it
        // sent that Tab to the app.
        if (event.isRelease() || event.key().isModifier() || event.key().sym() == FcitxKey_Caps_Lock) return;
        ++keySerial_;
        if (!usable(ic)) {
            hide(ic);
            return;
        }
        const Key &key = event.key();
        const bool shown = !suggestion_.empty() && shownIc_.get() == ic;
        auto states = key.states();
        const bool shift = states.test(KeyState::Shift) || key.sym() == FcitxKey_ISO_Left_Tab;
        const bool shortcut = states.test(KeyState::Ctrl) || states.test(KeyState::Alt) || states.test(KeyState::Super);

        if (shown && !shortcut) {
            const bool tab = key.sym() == FcitxKey_Tab || key.sym() == FcitxKey_ISO_Left_Tab;
            if (tab) {
                std::string chunk;
                if (shift) {
                    chunk = suggestion_;
                } else {
                    chunk = suggestion_.substr(0, nextChunkLength(suggestion_));
                }
                std::string rest = suggestion_.substr(chunk.size());
                std::string before = shownBefore_ + chunk;
                commit(ic, chunk);
                event.filterAndAccept();
                if (rest.empty() || rest.find_first_not_of(" \t") == std::string::npos) {
                    suggestion_.clear();
                    shownIc_.unwatch();
                    continuing_ = true;
                    retries_ = 3;
                    typedAtKey_.clear();
                    schedule(ic, 30000);
                } else {
                    show(ic, rest, before);
                }
                return;
            }
            if (key.sym() == FcitxKey_Escape) {
                hide(ic);
                timer_.reset();
                event.filterAndAccept();
                return;
            }
        }

        // A shortcut, or Escape with nothing on screen (it goes to the app): no new suggestion for it.
        if (shortcut || key.sym() == FcitxKey_Escape) {
            hide(ic);
            timer_.reset();
            return;
        }

        // Keep our own copy of the typing for apps without surrounding text.
        const uint32_t unicode = Key::keySymToUnicode(key.sym());
        if (key.sym() == FcitxKey_BackSpace) {
            popChar(buffer_);
        } else if (key.sym() == FcitxKey_Return || key.sym() == FcitxKey_KP_Enter) {
            buffer_ += '\n';
        } else if (unicode >= 0x20 && unicode != 0x7F) {
            appendUtf8(buffer_, unicode);
        } else {
            // Arrows, Home, Delete…: the cursor moved somewhere we cannot follow without surrounding text.
            bufferValid_ = hasSurrounding(ic);
            buffer_.clear();
        }

        // A typed character that matches the suggestion keeps it on screen without flicker.
        if (shown && unicode >= 0x20) {
            std::string ch;
            appendUtf8(ch, unicode);
            if (suggestion_.compare(0, ch.size(), ch) == 0 && suggestion_.size() > ch.size()) {
                std::string before = shownBefore_ + ch;
                show(ic, suggestion_.substr(ch.size()), before);
                if (!hasSurrounding(ic)) return; // nothing to check against: keep it
            } else {
                hide(ic);
            }
        } else if (shown) {
            hide(ic);
        }

        continuing_ = false;
        retries_ = 0;
        std::string before, after;
        beforeAtKey_.clear();
        if (hasSurrounding(ic) && context(ic, before, after)) beforeAtKey_ = before;
        typedAtKey_.clear();
        if (unicode >= 0x20 && unicode != 0x7F) appendUtf8(typedAtKey_, unicode);
        schedule(ic, 25000);
    }
};

class TabwiseFactory : public fcitx::AddonFactory {
public:
    fcitx::AddonInstance *create(fcitx::AddonManager *manager) override { return new Tabwise(manager->instance()); }
};

FCITX_ADDON_FACTORY(TabwiseFactory)

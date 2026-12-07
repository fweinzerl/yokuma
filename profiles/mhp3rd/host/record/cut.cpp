#include "record/cut.hpp"

#include "psprecomp/common.hpp"

#include <cstring>
#include <fstream>
#include <sstream>
#include <variant>

namespace mhp3rd::record {
namespace {

// The few JSON shapes a cut description uses: objects, arrays, strings, integers.
struct Json {
    std::variant<std::string, long long, std::vector<Json>, std::map<std::string, Json>> value;
    const std::string &str() const { return std::get<std::string>(value); }
    const std::vector<Json> &array() const { return std::get<std::vector<Json>>(value); }
    const std::map<std::string, Json> &object() const { return std::get<std::map<std::string, Json>>(value); }
    const Json &at(const std::string &key) const {
        const auto found = object().find(key);
        if (found == object().end()) throw psprecomp::Error("cut: description lacks \"" + key + "\"");
        return found->second;
    }
};

Json parse(const std::string &text, std::size_t &i) {
    const auto skip = [&] {
        while (i < text.size() && std::strchr(" \t\r\n", text[i]) != nullptr) ++i;
    };
    const auto expect = [&](char c) {
        skip();
        if (i >= text.size() || text[i] != c)
            throw psprecomp::Error(std::string("cut: expected '") + c + "' at byte " + std::to_string(i));
        ++i;
    };
    skip();
    if (i >= text.size()) throw psprecomp::Error("cut: description ends early");
    if (text[i] == '"') {
        const std::size_t end = text.find('"', i + 1);
        if (end == std::string::npos) throw psprecomp::Error("cut: unterminated string");
        std::string s = text.substr(i + 1, end - i - 1);
        i = end + 1;
        return {s};
    }
    if (text[i] == '[') {
        ++i;
        std::vector<Json> items;
        skip();
        if (text[i] == ']') return ++i, Json{items};
        for (;;) {
            items.push_back(parse(text, i));
            skip();
            if (text[i] == ']') return ++i, Json{items};
            expect(',');
        }
    }
    if (text[i] == '{') {
        ++i;
        std::map<std::string, Json> items;
        skip();
        if (text[i] == '}') return ++i, Json{items};
        for (;;) {
            const std::string key = parse(text, i).str();
            expect(':');
            items.emplace(key, parse(text, i));
            skip();
            if (text[i] == '}') return ++i, Json{items};
            expect(',');
        }
    }
    std::size_t used = 0u;
    const long long n = std::stoll(text.substr(i), &used);
    i += used;
    return {n};
}

std::uint32_t address(const std::string &s) {
    std::size_t used = 0u;
    const unsigned long value = std::stoul(s, &used, 16);
    if (used != s.size() || s.size() != 8u) throw psprecomp::Error("cut: not an address: " + s);
    return static_cast<std::uint32_t>(value);
}

int argument(const std::string &reg) {
    if (reg.size() != 2u || reg[0] != 'a' || reg[1] < '0' || reg[1] > '3')
        throw psprecomp::Error("cut: pointer argument must be a0-a3, not " + reg);
    return 4 + (reg[1] - '0');
}

std::vector<Range> ranges(const Json &list) {
    std::vector<Range> out;
    for (const Json &range : list.array())
        out.push_back({address(range.array().at(0).str()), address(range.array().at(1).str())});
    return out;
}

} // namespace

Cut load_cut(const std::string &path) {
    std::ifstream in(path);
    if (!in) throw psprecomp::Error("cut: cannot read " + path);
    std::stringstream text;
    text << in.rdbuf();
    std::size_t i = 0u;
    const Json json = parse(text.str(), i);

    Cut cut;
    cut.name = json.at("name").str();
    cut.code = ranges(json.at("code"));
    cut.data = ranges(json.at("data"));
    cut.constants = ranges(json.at("constants"));
    for (const Json &range : json.at("code").array())
        cut.code_text += (cut.code_text.empty() ? "" : ",") + range.array().at(0).str() + "-" + range.array().at(1).str();
    const auto pointers = [](const Json &list, auto &out) {
        for (const auto &[at, registers] : list.object()) {
            auto &found = out[address(at)];
            for (const auto &[reg, size] : registers.object())
                found.push_back({argument(reg), static_cast<std::uint32_t>(std::get<long long>(size.value))});
        }
    };
    pointers(json.at("entries"), cut.entries);
    pointers(json.at("calls"), cut.calls);
    for (const auto &[function, pointers] : json.at("reads").object())
        for (const auto &[reg, size] : pointers.object()) cut.reads[function].push_back({argument(reg), argument(size.str())});
    return cut;
}

} // namespace mhp3rd::record

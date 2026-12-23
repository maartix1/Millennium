/**
 * Native compatibility adapter for the Rust command-line parser.
 * Tokenization and platform-specific quoting/building live in millennium-core.
 */
#include "millennium/cmdline_parser.h"
#include <algorithm>
#include <nlohmann/json.hpp>
#include <stdexcept>
#include <vector>

extern "C" std::ptrdiff_t millennium_core_call_json(const unsigned char*, size_t, unsigned char*, size_t);

static nlohmann::json rust_cmdline_call(const nlohmann::json& request)
{
    const std::string input = request.dump();
    const auto required = millennium_core_call_json(
        reinterpret_cast<const unsigned char*>(input.data()), input.size(), nullptr, 0);
    if (required <= 0) throw std::invalid_argument("Rust command-line operation rejected input");
    std::vector<unsigned char> output(static_cast<size_t>(required));
    const auto written = millennium_core_call_json(
        reinterpret_cast<const unsigned char*>(input.data()), input.size(), output.data(), output.size());
    if (written != required) throw std::runtime_error("Rust command-line bridge failed");
    return nlohmann::json::parse(output.begin(), output.end());
}

command::command(const char* full_cmd)
{
    parse(full_cmd);
}

std::string_view command::executable() const
{
    auto slash = exec.rfind('/');
    auto backslash = exec.rfind('\\\\');
    size_t sep = std::string::npos;
    if (slash != std::string::npos && backslash != std::string::npos)
        sep = std::max(slash, backslash);
    else if (slash != std::string::npos) sep = slash;
    else if (backslash != std::string::npos) sep = backslash;
    return sep != std::string::npos ? std::string_view(exec).substr(sep + 1) : std::string_view(exec);
}

void command::ensure_param(std::string_view key, const char* value)
{
    std::string entry = value ? std::string(key) + "=" + value : std::string(key);
    for (auto& p : params) {
        if (p == key || (p.size() > key.size() && p.compare(0, key.size(), key) == 0 && p[key.size()] == '=')) {
            p = entry;
            return;
        }
    }
    params.insert(params.begin(), std::move(entry));
}

void command::remove_param(std::string_view key)
{
    params.erase(std::remove_if(params.begin(), params.end(), [&](const std::string& p) {
        return p == key || (p.size() > key.size() && p.compare(0, key.size(), key) == 0 && p[key.size()] == '='); }),
        params.end());
}

std::string command::build() const
{
    nlohmann::json args = nlohmann::json::array();
    for (const auto& param : params) args.push_back(param);
    return rust_cmdline_call({{"op", "cmdline_build"}, {"exec", exec}, {"params", args}}).get<std::string>();
}

bool command::is_quote_char(char c)
{
#ifdef _WIN32
    return c == '"';
#else
    return c == '"' || c == '\\'';
#endif
}

std::string command::quote_token(const std::string& s)
{
    nlohmann::json args = nlohmann::json::array();
    args.push_back(s);
    return rust_cmdline_call({{"op", "cmdline_build"}, {"exec", s}, {"params", args}}).get<std::string>();
}

void command::parse(const char* full_cmd)
{
    if (!full_cmd) return;
    const auto result = rust_cmdline_call({{"op", "cmdline_parse"}, {"command", full_cmd}});
    exec = result.at("exec").get<std::string>();
    params = result.at("params").get<std::vector<std::string>>();
}

void command::flush(std::string& token, bool& first)
{
    if (first) { exec = std::move(token); first = false; }
    else { params.push_back(std::move(token)); }
    token.clear();
}

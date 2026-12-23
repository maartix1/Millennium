/**
 * Native compatibility adapter for the Rust semantic-version implementation.
 * Parsing, precedence comparison and range evaluation are implemented in Rust.
 */
#include "millennium/semver.h"
#include <nlohmann/json.hpp>
#include <cstddef>
#include <stdexcept>
#include <string>
#include <vector>

extern "C" std::ptrdiff_t millennium_core_call_json(const unsigned char*, size_t, unsigned char*, size_t);

static nlohmann::json rust_semver_call(const nlohmann::json& request)
{
    const std::string input = request.dump();
    const auto required = millennium_core_call_json(
        reinterpret_cast<const unsigned char*>(input.data()), input.size(), nullptr, 0);
    if (required <= 0) throw std::invalid_argument("Rust semver operation rejected input");
    std::vector<unsigned char> output(static_cast<size_t>(required));
    const auto written = millennium_core_call_json(
        reinterpret_cast<const unsigned char*>(input.data()), input.size(), output.data(), output.size());
    if (written != required) throw std::runtime_error("Rust semver bridge failed");
    return nlohmann::json::parse(output.begin(), output.end());
}

semver::semver_version::semver_version(int maj, int min, int pat, const std::string& pre, const std::string& bld)
    : major(maj), minor(min), patch(pat), prerelease(pre), build(bld) {}

semver::semver_version semver::parse(const std::string& version)
{
    try {
        const auto value = rust_semver_call({{"op", "semver_parse"}, {"version", version}});
        return semver_version(value.at("major").get<int>(), value.at("minor").get<int>(),
                              value.at("patch").get<int>(), value.at("prerelease").get<std::string>(),
                              value.at("build").get<std::string>());
    } catch (const std::exception&) {
        throw std::invalid_argument("Invalid semver format");
    }
}

int semver::cmp_pre_release(const std::string& a, const std::string& b)
{
    try { return rust_semver_call({{"op", "semver_cmp_pre"}, {"a", a}, {"b", b}}).get<int>(); }
    catch (const std::exception&) { throw std::invalid_argument("Invalid semver format"); }
}

int semver::cmp(const std::string& a, const std::string& b)
{
    try { return rust_semver_call({{"op", "semver_cmp"}, {"a", a}, {"b", b}}).get<int>(); }
    catch (const std::exception&) { throw std::invalid_argument("Invalid semver format"); }
}

bool semver::satisfies(const std::string& version, const std::string& range)
{
    try { return rust_semver_call({{"op", "semver_satisfies"}, {"version", version}, {"range", range}}).get<bool>(); }
    catch (const std::exception&) { return true; }
}

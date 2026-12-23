/**
 * Native ABI adapter for the Rust plugin dependency resolver.
 * The dependency graph algorithm lives in rust/millennium-core.
 */
#include "millennium/plugin_deps.h"
#include "nlohmann/json.hpp"

#include <stdexcept>
#include <string>

extern "C" std::ptrdiff_t millennium_plugin_deps_resolve_json(
    const unsigned char* input, std::size_t input_len,
    unsigned char* output, std::size_t output_capacity);

std::map<std::string, size_t> plugin_deps::index_by_name(
    const std::vector<std::pair<std::string, std::vector<std::string>>>& plugins)
{
    std::map<std::string, size_t> indices;
    for (size_t i = 0; i < plugins.size(); ++i) {
        indices.try_emplace(plugins[i].first, i);
    }
    return indices;
}

std::vector<size_t> plugin_deps::resolve_load_order(
    const std::vector<std::pair<std::string, std::vector<std::string>>>& plugins,
    std::vector<std::string>& out_cycle)
{
    nlohmann::json input = nlohmann::json::array();
    for (const auto& [name, dependencies] : plugins) {
        input.push_back({{"name", name}, {"dependencies", dependencies}});
    }
    const std::string encoded = input.dump();
    const auto required = millennium_plugin_deps_resolve_json(
        reinterpret_cast<const unsigned char*>(encoded.data()), encoded.size(), nullptr, 0);
    if (required < 0) throw std::runtime_error("Rust plugin dependency resolver rejected input");

    std::string output(static_cast<size_t>(required), '\0');
    const auto written = millennium_plugin_deps_resolve_json(
        reinterpret_cast<const unsigned char*>(encoded.data()), encoded.size(),
        reinterpret_cast<unsigned char*>(output.data()), output.size());
    if (written != required) throw std::runtime_error("Rust plugin dependency resolver failed");

    const auto result = nlohmann::json::parse(output);
    std::vector<size_t> order = result.at("order").get<std::vector<size_t>>();
    const auto cycle = result.at("cycle").get<std::vector<std::string>>();
    out_cycle.insert(out_cycle.end(), cycle.begin(), cycle.end());
    return order;
}

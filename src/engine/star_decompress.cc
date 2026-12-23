#include <cstddef>
#include <cstdint>
#include <stdexcept>
#include <string>
#include <vector>
#include <nlohmann/json.hpp>

extern "C" std::ptrdiff_t millennium_core_call_json(const unsigned char*, size_t, unsigned char*, size_t);

static nlohmann::json star_rust_call(const nlohmann::json& request)
{
    const std::string input = request.dump();
    const auto needed = millennium_core_call_json(reinterpret_cast<const unsigned char*>(input.data()), input.size(), nullptr, 0);
    if (needed <= 0) throw std::runtime_error("Rust STAR parser rejected input");

    std::vector<unsigned char> output(static_cast<size_t>(needed));
    const auto written = millennium_core_call_json(reinterpret_cast<const unsigned char*>(input.data()), input.size(), output.data(), output.size());
    if (written != needed) throw std::runtime_error("Rust STAR parser bridge failed");

    return nlohmann::json::parse(output.begin(), output.end());
}

std::vector<uint8_t> star_decompress(const uint8_t* src, size_t src_len)
{
    nlohmann::json bytes = nlohmann::json::array();
    for (size_t i = 0; i < src_len; ++i) bytes.push_back(src[i]);

    const nlohmann::json request = {{"op", "star_decompress"}, {"bytes", std::move(bytes)}};
    return star_rust_call(request).get<std::vector<uint8_t>>();
}

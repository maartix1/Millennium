/**
 * ==================================================
 *   _____ _ _ _             _
 *  |     |_| | |___ ___ ___|_|_ _ _____
 *  | | | | | | | -_|   |   | | | |     |
 *  |_|_|_|_|_|_|___|_|_|_|_|_|___|_|_|_|
 *
 * ==================================================
 *
 * Copyright (c) 2026 Project Millennium
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in all
 * copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 * SOFTWARE.
 */

#include "head/css_parser.h"
#include <fstream>
#include <format>
#include <regex>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

#include <fstream>
#include <format>
#include <regex>
#include <sstream>
#include <vector>
#include <cstddef>
extern "C" std::ptrdiff_t millennium_core_call_json(const unsigned char*, size_t, unsigned char*, size_t);
static std::optional<std::string> css_optional_string(const nlohmann::json& value) {
    if (value.is_null()) return std::nullopt;
    return value.get<std::string>();
}

static nlohmann::json css_rust_call(const nlohmann::json& request) {
    const std::string input = request.dump();
    const auto needed = millennium_core_call_json(reinterpret_cast<const unsigned char*>(input.data()), input.size(), nullptr, 0);
    if (needed <= 0) throw std::runtime_error("Rust CSS parser rejected input");
    std::vector<unsigned char> output(static_cast<size_t>(needed));
    const auto written = millennium_core_call_json(reinterpret_cast<const unsigned char*>(input.data()), input.size(), output.data(), output.size());
    if (written != needed) throw std::runtime_error("Rust CSS parser bridge failed");
    return nlohmann::json::parse(output.begin(), output.end());
}

std::string head::css_parser::trim(const std::string& str) { return css_rust_call({{"op","css_trim"},{"value",str}}).get<std::string>(); }

std::optional<std::string> head::css_parser::convert_from_hex(const std::string& color, color_type type) { return css_optional_string(css_rust_call({{"op","css_color_from_hex"},{"color",color},{"type",static_cast<int>(type)}})); }

std::optional<std::string> head::css_parser::convert_to_hex(const std::string& color, color_type type) { return css_optional_string(css_rust_call({{"op","css_color_to_hex"},{"color",color},{"type",static_cast<int>(type)}})); }

std::string head::css_parser::expand_shorthand_hex(const std::string& color) { return css_rust_call({{"op","css_expand_hex"},{"color",color}}).get<std::string>(); }

head::color_type head::css_parser::try_raw_parse(const std::string& color) { return static_cast<color_type>(css_rust_call({{"op","css_try_raw_parse"},{"color",color}}).get<int>()); }

head::color_type head::css_parser::parse_color(const std::string& color) { return static_cast<color_type>(css_rust_call({{"op","css_parse_color"},{"color",color}}).get<int>()); }

json head::css_parser::generate_color_metadata(const std::map<std::string,std::string>& properties, const std::map<std::string,std::pair<std::string,std::string>>& propertyMap) {
    nlohmann::json props=nlohmann::json::object(), metadata=nlohmann::json::object();
    for (const auto& [key,value] : properties) props[key]=value;
    for (const auto& [key,value] : propertyMap) metadata[key]={{"name",value.first},{"description",value.second}};
    return css_rust_call({{"op","css_generate_color_metadata"},{"properties",std::move(props)},{"property_map",std::move(metadata)}});
}

std::string head::css_parser::extract_root_block(const std::string& content) { return css_rust_call({{"op","css_extract_root_block"},{"content",content}}).get<std::string>(); }

void head::css_parser::parse_properties(const std::string& block, std::map<std::string,std::string>& properties, std::map<std::string,std::pair<std::string,std::string>>& propertyMap) {
    const auto parsed=css_rust_call({{"op","css_parse_properties"},{"content",block}});
    properties.clear(); propertyMap.clear();
    for(auto it=parsed.at("properties").begin();it!=parsed.at("properties").end();++it) properties.emplace(it.key(),it.value().get<std::string>());
    for(auto it=parsed.at("property_map").begin();it!=parsed.at("property_map").end();++it) propertyMap.emplace(it.key(),std::make_pair(it.value().at("name").get<std::string>(),it.value().at("description").get<std::string>()));
}

nlohmann::json head::css_parser::parse_root_colors(const std::string& filePath)
{
    std::ifstream file(filePath, std::ios::binary);
    if (!file.is_open()) return nlohmann::json::array();
    std::stringstream buffer;
    buffer << file.rdbuf();
    return css_rust_call({{"op", "css_parse_root"}, {"content", buffer.str()}});
}

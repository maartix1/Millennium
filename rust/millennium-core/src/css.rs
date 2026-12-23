//! CSS root-variable parsing and color metadata extraction.
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ColorType { RawRgb=1, Rgb=2, RawRgba=3, Rgba=4, Hex=5, Unknown=6 }
fn trim(s:&str)->String{s.trim_matches([' ','\t','\n','\r']).to_string()}
pub fn expand_hex(s:&str)->String {
 let b=s.as_bytes(); if b.len()==4 && b[0]==b'#' { return format!("#{}{}{}{}{}{}",b[1] as char,b[1] as char,b[2] as char,b[2] as char,b[3] as char,b[3] as char); } s.to_string()
}
pub fn parse_color(s:&str)->ColorType {
 if s.starts_with("rgb("){ColorType::Rgb} else if s.starts_with("rgba("){ColorType::Rgba} else if s.starts_with('#'){ColorType::Hex}
 else if s.contains(", ") { let n=s.split(',').count(); if n==3 {ColorType::RawRgb} else if n==4 {ColorType::RawRgba} else {ColorType::Unknown} } else {ColorType::Unknown}
}
fn components(s:&str,t:ColorType)->Option<Vec<f64>> {
 let raw=if matches!(t,ColorType::Rgb|ColorType::Rgba) {s.split_once('(')?.1.strip_suffix(')')?} else {s};
 raw.split(',').map(|v|v.trim().parse::<f64>().ok()).collect()
}
pub fn to_hex(s:&str,t:ColorType)->Option<String>{
 if t==ColorType::Hex{return Some(s.to_string())}
 let v=components(s,t)?;
 if v.len()<3{return None}
 if matches!(t,ColorType::RawRgb|ColorType::Rgb){return Some(format!("#{:02x}{:02x}{:02x}",v[0] as i32,v[1] as i32,v[2] as i32))}
 if matches!(t,ColorType::RawRgba|ColorType::Rgba)&&v.len()==4{return Some(format!("#{:02x}{:02x}{:02x}{:02x}",v[0] as i32,v[1] as i32,v[2] as i32,(v[3]*255.0) as i32))}
 None
}
pub fn from_hex(s:&str,t:ColorType)->Option<String>{
 if t==ColorType::Unknown{return None}
 let h=s.strip_prefix('#').unwrap_or(s);
 if h.len()!=6 && h.len()!=8{return None}
 let r=u8::from_str_radix(&h[0..2],16).ok()?;let g=u8::from_str_radix(&h[2..4],16).ok()?;let b=u8::from_str_radix(&h[4..6],16).ok()?;
 let a=if h.len()==8{u8::from_str_radix(&h[6..8],16).ok()? as f64/255.0}else{1.0};
 Some(match t {ColorType::RawRgb=>format!("{r}, {g}, {b}"),ColorType::Rgb=>format!("rgb({r}, {g}, {b})"),ColorType::RawRgba=>format!("{r}, {g}, {b}, {a:.2}"),ColorType::Rgba=>format!("rgba({r}, {g}, {b}, {a:.2})"),_=>format!("#{h}")})
}
pub fn parse_root(content:&str)->Value {
 let Some(start)=content.find(":root") else{return json!([])};
 let Some(open_rel)=content[start..].find('{') else{return json!([])};
 let open=start+open_rel; let Some(close)=content[open+1..].rfind('}') else{return json!([])};
 let block=&content[open+1..open+1+close];
 let mut props=BTreeMap::<String,(String,String,String)>::new();let mut comment=String::new();let mut in_comment=false;
 for raw in block.lines(){let line=trim(raw);if line.is_empty(){continue}
 if line.starts_with("/*"){comment.clear();in_comment=true}
 if in_comment {comment.push_str(&line);comment.push('\n');if line.contains("*/"){in_comment=false}continue}
 let Some((k,v))=line.split_once(':') else{continue};let Some(v)=v.strip_suffix(';') else{continue};
 let key=trim(k);if key.is_empty()||!key.chars().all(|c|c.is_ascii_alphanumeric()||c=='-'||c=='_'){continue}
 let value=trim(v);let name=comment.lines().find_map(|l|l.split_once("@name").map(|x|trim(x.1.trim_end_matches("*/")))).unwrap_or_default();
 let desc=comment.lines().find_map(|l|l.split_once("@description").map(|x|trim(x.1.trim_end_matches("*/")))).unwrap_or_default();
 props.insert(key,(value, name, desc));comment.clear();
 }
 let mut out=Vec::new();
 for (prop,(value,name,desc)) in props {
 let expanded=expand_hex(&value);let ty=parse_color(&expanded);if ty==ColorType::Unknown{continue}
 out.push(json!({"color":prop,"name":if name.is_empty(){Value::Null}else{json!(name)},"description":if desc.is_empty(){Value::Null}else{json!(desc)},"type":ty as i32,"defaultColor":to_hex(&expanded,ty).unwrap_or_default()}));
 } json!(out)
}
pub fn trim(s: &str) -> String { s.trim_matches([' ', '\t', '\n', '\r']).to_string() }
pub fn try_raw_parse(s: &str) -> ColorType {
    if !s.contains(", ") { return ColorType::Unknown; }
    match s.split(',').count() { 3 => ColorType::RawRgb, 4 => ColorType::RawRgba, _ => ColorType::Unknown }
}
pub fn generate_color_metadata(properties: &BTreeMap<String, String>, property_map: &BTreeMap<String, (String, String)>) -> Value {
    let mut out = Vec::new();
    for (prop, value) in properties {
        let expanded = expand_hex(value);
        let ty = parse_color(&expanded);
        if ty == ColorType::Unknown { continue; }
        let (name, description) = property_map.get(prop).cloned().unwrap_or_default();
        out.push(json!({"color":prop,"name":if name.is_empty(){Value::Null}else{json!(name)},"description":if description.is_empty(){Value::Null}else{json!(description)},"type":ty as i32,"defaultColor":to_hex(&expanded,ty).unwrap_or_default()}));
    }
    json!(out)
}
pub fn extract_root_block(content: &str) -> String {
    let Some(start)=content.find(":root") else{return String::new()};
    let Some(open_rel)=content[start..].find('{') else{return String::new()};
    let open=start+open_rel;
    let Some(close_rel)=content[open+1..].rfind('}') else{return String::new()};
    content[open+1..open+1+close_rel].to_string()
}
pub fn parse_properties(block: &str) -> (BTreeMap<String,String>, BTreeMap<String,(String,String)>) {
    let mut props=BTreeMap::new(); let mut metadata=BTreeMap::new();
    let mut comment=String::new(); let mut in_comment=false;
    for raw in block.lines() {
        let line=trim(raw); if line.is_empty(){continue}
        if line.starts_with("/*"){comment.clear();in_comment=true}
        if in_comment {comment.push_str(&line);comment.push('\n');if line.contains("*/"){in_comment=false}continue}
        let Some((key,raw_value))=line.split_once(':') else{continue};
        let Some(value)=raw_value.strip_suffix(';') else{continue};
        let key=trim(key);
        if key.is_empty()||!key.chars().all(|c|c.is_ascii_alphanumeric()||c=='-'||c=='_'){continue}
        let value=trim(value);
        let name=comment.lines().find_map(|l|l.split_once("@name").map(|x|trim(x.1.trim_end_matches("*/")))).unwrap_or_default();
        let desc=comment.lines().find_map(|l|l.split_once("@description").map(|x|trim(x.1.trim_end_matches("*/")))).unwrap_or_default();
        props.insert(key.clone(),value); metadata.insert(key,(name,desc)); comment.clear();
    }
    (props,metadata)
}

#[cfg(test)] mod tests {use super::*;#[test]fn shorthand(){assert_eq!(expand_hex("#abc"),"#aabbcc")}#[test]fn color(){assert_eq!(parse_color("rgb(1, 2, 3)") as i32,2)}#[test]fn root_metadata(){let v=parse_root(":root {\n/* @name Accent */\n--accent: #abc;\n}");assert_eq!(v[0]["defaultColor"],"#aabbcc");}}

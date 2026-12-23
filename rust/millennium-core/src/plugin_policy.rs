//! Pure plugin lifecycle policy, separated from filesystem, config persistence and IPC.
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};
pub fn toggle_enabled(current:&[String],name:&str,enabled:bool)->Vec<String>{
 let mut out=current.to_vec();if enabled{if !out.iter().any(|x|x==name){out.push(name.to_string())}}else if let Some(i)=out.iter().position(|x|x==name){out.remove(i);}out
}
fn specs(v:&Value,field:&str)->Vec<String>{v.get(field).and_then(Value::as_array).map(|a|a.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default()}
fn split(s:&str)->(&str,&str){s.split_once('@').unwrap_or((s,""))}
fn version_cmp(a:&str,b:&str)->Option<std::cmp::Ordering>{
 fn parse(s:&str)->Option<(u64,u64,u64)>{let s=s.trim_start_matches(['v','V']);let mut p=s.split('.');Some((p.next()?.parse().ok()?,p.next()?.parse().ok()?,p.next()?.split(['-','+']).next()?.parse().ok()?))}
 Some(parse(a)?.cmp(&parse(b)?))
}
fn satisfies(v:&str,r:&str)->bool{if r.is_empty(){return true}let (op,t)=if let Some(x)=r.strip_prefix(">="){(">=",x)}else if let Some(x)=r.strip_prefix("<="){("<=",x)}else if let Some(x)=r.strip_prefix('>'){(">",x)}else if let Some(x)=r.strip_prefix('<'){("<",x)}else if let Some(x)=r.strip_prefix('='){("=",x)}else{("=",r)};
 match version_cmp(v,t){None=>true,Some(o)=>match op{">="=>o!=std::cmp::Ordering::Less,"<="=>o!=std::cmp::Ordering::Greater,">"=>o==std::cmp::Ordering::Greater,"<"=>o==std::cmp::Ordering::Less,_=>o==std::cmp::Ordering::Equal}}}
pub fn evaluate(request:&Value)->Value{
 let plugins=request.get("plugins").and_then(Value::as_array).cloned().unwrap_or_default();
 let enabled:BTreeSet<String>=request.get("enabled").and_then(Value::as_array).map(|a|a.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default();
 let mut active=BTreeMap::<String,String>::new();for p in &plugins{if let Some(n)=p.get("name").and_then(Value::as_str){if enabled.contains(n){active.entry(n.into()).or_insert_with(||p.get("version").and_then(Value::as_str).unwrap_or("").into());}}}
 let mut unmet=Vec::new();let mut dependents=Vec::new();let target=request.get("target").and_then(Value::as_str).unwrap_or("");
 let mut affected=BTreeSet::from([target.to_string()]);
 loop{let mut grew=false;for p in &plugins{let n=p.get("name").and_then(Value::as_str).unwrap_or("");if n.is_empty()||!enabled.contains(n)||affected.contains(n){continue}let req=specs(p,"requires");if req.iter().any(|s|affected.contains(split(s).0)){affected.insert(n.into());dependents.push(n.to_string());grew=true}}if !grew{break}}
 for p in &plugins{let n=p.get("name").and_then(Value::as_str).unwrap_or("");if !enabled.contains(n){continue}for s in specs(p,"requires"){let (dep,range)=split(&s);match active.get(dep){None=>unmet.push(json!({"plugin":n,"dependency":dep})),Some(v) if !satisfies(v,range)=>unmet.push(json!({"plugin":n,"dependency":dep})),_=>{}}}}
 json!({"unmet":unmet,"dependents":dependents})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toggles_enabled_plugins_without_duplicates() {
        let initial = vec!["a".to_string()];
        assert_eq!(toggle_enabled(&initial, "b", true), vec!["a", "b"]);
        assert_eq!(toggle_enabled(&initial, "a", true), vec!["a"]);
        assert!(toggle_enabled(&initial, "a", false).is_empty());
    }
    #[test]
    fn finds_enabled_dependents_transitively() {
        let request = json!({
            "plugins": [
                {"name":"base"},
                {"name":"middle","requires":["base"]},
                {"name":"top","requires":["middle"]}
            ],
            "enabled":["base","middle","top"],
            "target":"base"
        });
        let result = evaluate(&request);
        assert_eq!(result["dependents"], json!(["middle","top"]));
    }
}

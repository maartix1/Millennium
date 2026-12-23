//! Command-line token parsing and quoting, ported from src/util/cmdline_parser.cc.

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Command {
    pub exec: String,
    pub params: Vec<String>,
}
impl Command {
    pub fn new(full_cmd: Option<&str>) -> Self {
        let mut result=Self::default();
        if let Some(input)=full_cmd { result.parse(input); }
        result
    }
    pub fn executable(&self) -> &str {
        match self.exec.rfind(|c| c=='/' || c=='\\') { Some(i)=>&self.exec[i+1..], None=>&self.exec }
    }
    pub fn ensure_param(&mut self, key: &str, value: Option<&str>) {
        let entry=match value { Some(v)=>format!("{key}={v}"), None=>key.to_owned() };
        if let Some(existing)=self.params.iter_mut().find(|p| *p==key || p.strip_prefix(key).is_some_and(|tail| tail.starts_with('='))) {
            *existing=entry;
        } else { self.params.insert(0,entry); }
    }
    pub fn remove_param(&mut self, key: &str) {
        self.params.retain(|p| !(p==key || p.strip_prefix(key).is_some_and(|tail| tail.starts_with('='))));
    }
    pub fn build(&self) -> String {
        let mut out=quote_token(&self.exec);
        for p in &self.params { out.push(' '); out.push_str(&quote_token(p)); }
        out
    }
    fn parse(&mut self, input: &str) {
        let mut token=String::new(); let mut quote:Option<char>=None; let mut first=true;
        for c in input.chars() {
            // Accept both quote styles consistently on every platform.
            let is_quote = c == '"' || c == '\'';
            if is_quote && (quote.is_none() || quote==Some(c)) {
                quote=if quote.is_some(){None}else{Some(c)}; continue;
            }
            if c==' ' && quote.is_none() {
                if !token.is_empty() { self.flush(&mut token,&mut first); }
                continue;
            }
            token.push(c);
        }
        if !token.is_empty() { self.flush(&mut token,&mut first); }
    }
    fn flush(&mut self, token:&mut String, first:&mut bool) {
        if *first { self.exec=std::mem::take(token); *first=false; }
        else { self.params.push(std::mem::take(token)); }
    }
}
fn quote_token(s: &str) -> String {
    if cfg!(windows) {
        if s.bytes().any(|c| c == 32 || c == 61) {
            format!("{}{}{}", char::from(34), s, char::from(34))
        } else { s.to_owned() }
    } else {
        if !s.bytes().any(|c| matches!(c, 32 | 9 | 34 | 39)) { return s.to_owned(); }
        let mut out = String::from(char::from(34));
        for c in s.chars() {
            if c as u32 == 34 || c as u32 == 92 { out.push(char::from(92)); }
            out.push(c);
        }
        out.push(char::from(34));
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn parses_quoted_arguments() {
        let c=Command::new(Some("app --name=\"hello world\" 'two words'"));
        assert_eq!(c.exec,"app"); assert_eq!(c.params,vec!["--name=hello world","two words"]);
    }
    #[test] fn finds_executable_across_path_separators() {
        let c=Command::new(Some("\"/Program Files/app.exe\" --flag"));
        assert_eq!(c.executable(),"app.exe");
    }
    #[test] fn ensure_and_remove_match_exact_key_or_assignment() {
        let mut c=Command::new(Some("app --mode=old --model=x"));
        c.ensure_param("--mode",Some("new"));
        c.remove_param("--model");
        assert_eq!(c.params,vec!["--mode=new"]);
    }
    #[test] fn null_command_is_empty() { assert_eq!(Command::new(None),Command::default()); }
}

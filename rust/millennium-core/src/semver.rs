//! Semantic-version parsing and precedence matching, ported from src/util/semver.cc.

use std::cmp::Ordering;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: i32,
    pub minor: i32,
    pub patch: i32,
    pub prerelease: String,
    pub build: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub String);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.0) }
}
impl std::error::Error for ParseError {}

fn split(s: &str, delimiter: char) -> Vec<&str> { s.split(delimiter).collect() }
fn numeric(s: &str) -> bool { !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) }
fn leading_zero(s: &str) -> bool { s.len() > 1 && s.starts_with('0') }
fn valid_identifier(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
fn validate(s: &str, context: &str) -> Result<(), ParseError> {
    if s.is_empty() { return Err(ParseError(format!("Empty {context} not allowed"))); }
    for part in split(s, '.') {
        if part.is_empty() { return Err(ParseError(format!("Empty identifier in {context}: {s}"))); }
        if !valid_identifier(part) { return Err(ParseError(format!("Invalid characters in {context} identifier: {part}"))); }
        if numeric(part) && leading_zero(part) && context == "prerelease" {
            return Err(ParseError(format!("Leading zeros not allowed in numeric prerelease identifier: {part}")));
        }
    }
    Ok(())
}
fn parse_int(s: &str) -> Result<i32, ParseError> {
    if !numeric(s) { return Err(ParseError(format!("Invalid numeric part: {s}"))); }
    if leading_zero(s) { return Err(ParseError(format!("Leading zeros not allowed in numeric parts: {s}"))); }
    s.parse::<i32>().map_err(|_| ParseError(format!("Numeric part out of range or invalid: {s}")))
}

pub fn parse(input: &str) -> Result<Version, ParseError> {
    if input.is_empty() { return Err(ParseError("Empty version string".into())); }
    if input.starts_with('.') || input.ends_with('.') { return Err(ParseError("Version cannot start or end with '.'".into())); }
    let mut core = input.to_owned();
    let mut build = String::new();
    let mut prerelease = String::new();
    if let Some(pos) = core.find('+') {
        if pos == core.len() - 1 { return Err(ParseError("Empty build metadata after '+'".into())); }
        build = core[pos + 1..].to_owned();
        core.truncate(pos);
        validate(&build, "build metadata")?;
    }
    if let Some(pos) = core.find('-') {
        if pos == core.len() - 1 { return Err(ParseError("Empty prerelease after '-'".into())); }
        prerelease = core[pos + 1..].to_owned();
        core.truncate(pos);
        validate(&prerelease, "prerelease")?;
    }
    let parts = split(&core, '.');
    if parts.len() != 3 { return Err(ParseError("Semver requires exactly 3 numeric parts (major.minor.patch)".into())); }
    Ok(Version { major: parse_int(parts[0])?, minor: parse_int(parts[1])?, patch: parse_int(parts[2])?, prerelease, build })
}

pub fn cmp_pre_release(a: &str, b: &str) -> Result<Ordering, ParseError> {
    if a.is_empty() && b.is_empty() { return Ok(Ordering::Equal); }
    if a.is_empty() { return Ok(Ordering::Greater); }
    if b.is_empty() { return Ok(Ordering::Less); }
    let left=split(a,'.'); let right=split(b,'.');
    for (x,y) in left.iter().zip(right.iter()) {
        if x.is_empty() || y.is_empty() { return Err(ParseError("Empty prerelease identifier encountered".into())); }
        let xn=numeric(x); let yn=numeric(y);
        let ord=match (xn,yn) {
            (true,true) => {
                let xv=x.parse::<i32>().map_err(|_| ParseError("Invalid numeric prerelease identifier".into()))?;
                let yv=y.parse::<i32>().map_err(|_| ParseError("Invalid numeric prerelease identifier".into()))?;
                xv.cmp(&yv)
            },
            (true,false)=>Ordering::Less, (false,true)=>Ordering::Greater, (false,false)=>x.cmp(y),
        };
        if ord != Ordering::Equal { return Ok(ord); }
    }
    Ok(left.len().cmp(&right.len()))
}

pub fn cmp(a: &str, b: &str) -> Result<Ordering, ParseError> {
    let x=parse(a).map_err(|_| ParseError("Invalid semver format".into()))?;
    let y=parse(b).map_err(|_| ParseError("Invalid semver format".into()))?;
    let core=x.major.cmp(&y.major).then(x.minor.cmp(&y.minor)).then(x.patch.cmp(&y.patch));
    if core != Ordering::Equal { return Ok(core); }
    cmp_pre_release(&x.prerelease,&y.prerelease).map_err(|_| ParseError("Invalid semver format".into()))
}

/// Malformed versions deliberately return true, preserving the updater's permissive policy.
pub fn satisfies(version: &str, range: &str) -> bool {
    let mut op="="; let mut target=range;
    for candidate in [">=","<=",">","<","="] {
        if let Some(rest)=target.strip_prefix(candidate) { op=candidate; target=rest; break; }
    }
    let target=target.strip_prefix('v').or_else(|| target.strip_prefix('V')).unwrap_or(target);
    let current=version.strip_prefix('v').or_else(|| version.strip_prefix('V')).unwrap_or(version);
    match cmp(current,target) {
        Err(_) => true,
        Ok(ord) => match op { ">="=>ord!=Ordering::Less, "<="=>ord!=Ordering::Greater, ">"=>ord==Ordering::Greater, "<"=>ord==Ordering::Less, _=>ord==Ordering::Equal }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn parses_and_preserves_metadata() {
        let v=parse("1.2.3-beta.2+build.7").unwrap();
        assert_eq!((v.major,v.minor,v.patch),(1,2,3));
        assert_eq!(v.prerelease,"beta.2"); assert_eq!(v.build,"build.7");
    }
    #[test] fn compares_semver_precedence() {
        assert_eq!(cmp("1.0.0-alpha.2","1.0.0-alpha.10").unwrap(),Ordering::Less);
        assert_eq!(cmp("1.0.0","1.0.0-rc.1").unwrap(),Ordering::Greater);
        assert_eq!(cmp("1.0.0+one","1.0.0+two").unwrap(),Ordering::Equal);
    }
    #[test] fn rejects_invalid_core_numbers() {
        assert!(parse("01.0.0").is_err()); assert!(parse("1.0").is_err()); assert!(parse("1.0.0-01").is_err());
    }
    #[test] fn range_is_permissive_for_invalid_versions() {
        assert!(satisfies("not-a-version",">=99.0.0"));
        assert!(satisfies("v2.0.0",">=1.0.0"));
        assert!(!satisfies("1.0.0","<1.0.0"));
    }
}

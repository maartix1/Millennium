//! Bounded STAR payload primitives: parity verification and sub-entry decoding.
use serde_json::{json,Value};
const SEED:u32=0xA7C3E91F; const STRIDE:usize=64;
fn u32le(b:&[u8])->u32{u32::from_le_bytes([b[0],b[1],b[2],b[3]])}
fn step(h:u32,b:u8)->u32{(h^(b as u32)).wrapping_mul(0x01000193)}
fn u32step(mut h:u32,v:u32)->u32{for b in v.to_le_bytes(){h=step(h,b)}h}
pub fn strip_parity(w:&[u8])->Result<Vec<u8>,String>{
 if w.is_empty(){return Ok(vec![])}let mut out=Vec::with_capacity(w.len());let mut roll=SEED;let mut idx=0u32;let mut pos=0usize;
 while pos<w.len(){if w.len()-pos<12{return Err(format!("truncated parity stream at block {idx}"))}
 let end=(pos+STRIDE).min(w.len()-12);let p=&w[end..end+12];let stored_xor=u32le(p);let stored_roll=u32le(&p[4..]);let stored_idx=u32le(&p[8..]);
 let x=w[pos..end].iter().fold(0u32,|a,b|a^(*b as u32));let expected=u32step(roll,x);
 if stored_xor!=x{return Err(format!("parity xor mismatch at block {idx}"))}if stored_roll!=expected{return Err(format!("parity chain broken at block {idx}"))}if stored_idx!=idx{return Err(format!("parity block reordered at block {idx}"))}
 out.extend_from_slice(&w[pos..end]);roll=expected;idx+=1;pos=end+12;
 }Ok(out)
}
pub fn parse_entries(b:&[u8])->Result<Value,String>{
 if b.len()<4{return Err("sub-entry table too short".into())}let count=u32le(b) as usize;let mut pos=4usize;let mut out=Vec::with_capacity(count);
 if count>65536{return Err("sub-entry count exceeds limit".into())}
 for i in 0..count{if b.len()-pos<6{return Err(format!("sub-entry {i} header truncated"))}
 let nl=u16::from_le_bytes([b[pos],b[pos+1]]) as usize;let dl=u32le(&b[pos+2..]) as usize;pos+=6;
 let after=pos.checked_add(nl).ok_or("sub-entry length overflow")?;let end=after.checked_add(dl).ok_or("sub-entry length overflow")?;
 if end>b.len(){return Err(format!("sub-entry {i} data truncated"))}
 let name=std::str::from_utf8(&b[pos..after]).map_err(|_|format!("sub-entry {i} name is not UTF-8"))?;
 out.push(json!({"name":name,"data":b[after..end]}));pos=end;
 }Ok(json!(out))
}
pub fn decompress(src:&[u8])->Result<Vec<u8>,String>{
 if src.len()<4{return Err("star_decompress: input too short".into())}let size=u32le(src) as usize;if size>64*1024*1024{return Err("star_decompress: decompressed size exceeds 64 MB limit".into())}
 let mut out=Vec::with_capacity(size);let mut ip=4usize;
 while ip<src.len(){let token=src[ip];ip+=1;let mut lit=(token>>4) as usize;
 if lit==15{loop{if ip>=src.len(){return Err("star_decompress: truncated literal length".into())}let x=src[ip] as usize;ip+=1;lit=lit.checked_add(x).ok_or("star_decompress: literal overflow")?;if lit>size-out.len(){return Err("star_decompress: literal overflow".into())}if x!=255{break}}}
 if lit>size-out.len()||lit>src.len()-ip{return Err("star_decompress: literal overflow".into())}out.extend_from_slice(&src[ip..ip+lit]);ip+=lit;if ip>=src.len(){break}
 if src.len()-ip<2{return Err("star_decompress: truncated match offset".into())}let off=u16::from_le_bytes([src[ip],src[ip+1]]) as usize;ip+=2;if off==0||off>out.len(){return Err("star_decompress: invalid match offset".into())}
 let mut m=(token&15) as usize+4;if token&15==15{loop{if ip>=src.len(){return Err("star_decompress: truncated match length".into())}let x=src[ip] as usize;ip+=1;m=m.checked_add(x).ok_or("star_decompress: match overflow")?;if m>size-out.len(){return Err("star_decompress: match overflow".into())}if x!=255{break}}}
 if m>size-out.len(){return Err("star_decompress: match overflow".into())}for _ in 0..m{let x=out[out.len()-off];out.push(x)}
 }
 Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verifies_and_strips_parity_block() {
        let payload = vec![1u8, 2, 3];
        let xor = payload.iter().fold(0u32, |a, b| a ^ (*b as u32));
        let roll = u32step(SEED, xor);
        let mut woven = payload.clone();
        woven.extend_from_slice(&xor.to_le_bytes());
        woven.extend_from_slice(&roll.to_le_bytes());
        woven.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(strip_parity(&woven).unwrap(), payload);
    }
    #[test]
    fn rejects_bad_parity() {
        assert!(strip_parity(&[0u8; 12]).is_err());
    }
    #[test]
    fn parses_sub_entries() {
        let mut data = vec![1, 0, 0, 0, 3, 0, 2, 0, 0, 0];
        data.extend_from_slice(b"foo");
        data.extend_from_slice(&[9, 8]);
        let entries = parse_entries(&data).unwrap();
        assert_eq!(entries[0]["name"], "foo");
        assert_eq!(entries[0]["data"], json!([9, 8]));
    }
    #[test]
    fn decompresses_literal_block() {
        assert_eq!(decompress(&[3, 0, 0, 0, 0x30, b'a', b'b', b'c']).unwrap(), b"abc");
    }
}

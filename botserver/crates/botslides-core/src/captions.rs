//! Portable caption semantics. No clock, storage, DOM or service dependencies.
pub const MAX_TRACK_BYTES: usize = 262_144;
pub const MAX_CUES: usize = 4096;
// One bounded, exact-input cache per worker/native thread. A different track,
// language or trim always rebuilds; no caller may supply an unchecked index.
std::thread_local! {
    static TIMELINE: std::cell::RefCell<Option<(String, String, u64, Option<u64>, Vec<Cue>)>> = const { std::cell::RefCell::new(None) };
    static LOOKUPS: std::cell::RefCell<Vec<(String, Vec<Cue>, u64, Option<u64>)>> = const { std::cell::RefCell::new(Vec::new()) };
}
pub fn dispatch(input: serde_json::Value) -> Result<serde_json::Value, String> {
    if input.get("text").is_none() {
        let id=input.get("timeline_id").and_then(|v| v.as_str()).ok_or("invalid_request")?;
        let at=input.get("at_ms").and_then(|v| v.as_u64()).ok_or("invalid_time")?;
        return LOOKUPS.with(|cache| {
            let cache=cache.borrow();
            let (_,cues,start,end)=cache.iter().find(|(key,_,_,_)| key==id).ok_or("timeline_unavailable")?;
            Ok(serde_json::json!({"active_ids":active_cues(cues,at,*start,*end)}))
        }).map_err(str::to_string);
    }
    #[derive(serde::Deserialize)]
    struct Input { text: String, language: String, #[serde(default)] trim_start_ms: u64, trim_end_ms: Option<u64>, at_ms: Option<u64>, timeline_id: Option<String> }
    let req: Input = serde_json::from_value(input).map_err(|_| "invalid_request")?;
    let cues = TIMELINE.with(|cache| {
        let mut cache=cache.borrow_mut();
        if let Some((text,lang,start,end,cues))=cache.as_ref() {
            if text==&req.text && lang==&req.language && *start==req.trim_start_ms && *end==req.trim_end_ms { return Ok(cues.clone()); }
        }
        let cues=build_caption_timeline(&req.text,&req.language,req.trim_start_ms,req.trim_end_ms)?;
        *cache=Some((req.text.clone(),req.language.clone(),req.trim_start_ms,req.trim_end_ms,cues.clone()));
        Ok::<_, &'static str>(cues)
    }).map_err(str::to_string)?;
    if let Some(id)=&req.timeline_id {
        if id.is_empty() || id.len()>128 { return Err("invalid_timeline_id".into()); }
        LOOKUPS.with(|cache| {
            let mut cache=cache.borrow_mut();
            // IDs are opaque one-use registration nonces. Never overwrite a
            // live index, even if a caller accidentally reuses an old ID.
            if cache.iter().any(|(key,_,_,_)| key==id) { return Err("timeline_id_reused"); }
            if cache.len()>=8 { cache.remove(0); }
            cache.push((id.clone(),cues.clone(),req.trim_start_ms,req.trim_end_ms));
            Ok(())
        }).map_err(str::to_string)?;
    }
    let active_ids = req.at_ms.map(|at| active_cues(&cues, at, req.trim_start_ms, req.trim_end_ms));
    Ok(serde_json::json!({"cues":cues,"active_ids":active_ids,"timeline_id":req.timeline_id}))
}
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Cue {
    pub id: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}
fn stamp(s: &str) -> Result<u64, &'static str> {
    let parts: Vec<_> = s.split(':').collect();
    if parts.len() != 2 && parts.len() != 3 { return Err("invalid_time"); }
    let tail = parts[parts.len()-1];
    let t: Vec<_> = tail.split('.').collect();
    if t.len()!=2 || t[0].len()!=2 || t[1].len()!=3 { return Err("invalid_time"); }
    fn number(s: &str) -> Result<u64, &'static str> {
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) { return Err("invalid_time"); }
        s.parse().map_err(|_| "invalid_time")
    }
    let sec=number(t[0])?; let millis=number(t[1])?;
    let min=number(parts[parts.len()-2])?;
    if sec>=60 || min>=60 || parts[parts.len()-2].len()!=2 { return Err("invalid_time"); }
    let hour=if parts.len()==3 { number(parts[0])? } else { 0 };
    hour.checked_mul(3_600_000).and_then(|v| v.checked_add(min*60_000+sec*1000+millis)).filter(|v| *v <= 9_007_199_254_740_991).ok_or("invalid_time")
}
pub fn build_caption_timeline(text: &str, language: &str, trim_start_ms: u64, trim_end_ms: Option<u64>) -> Result<Vec<Cue>, &'static str> {
    if text.len()>MAX_TRACK_BYTES { return Err("track_too_large"); }
    if language.len()>63 || language.is_empty() || !language.split('-').all(|p| !p.is_empty() && p.len()<=8 && p.bytes().all(|b| b.is_ascii_alphanumeric())) { return Err("invalid_language"); }
    if trim_end_ms.is_some_and(|e| e<=trim_start_ms) { return Err("invalid_trim"); }
    if text.contains('\0') || text.contains('\u{fffd}') { return Err("invalid_encoding"); }
    let normalized=text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut lines=normalized.split('\n');
    let header=lines.next().unwrap_or("");
    if header.contains("-->") || (header!="WEBVTT" && !header.starts_with("WEBVTT ") && !header.starts_with("WEBVTT\t")) { return Err("invalid_webvtt"); }
    let rest=lines.collect::<Vec<_>>().join("\n");
    let mut cues=Vec::new();
    for block in rest.split("\n\n") {
        let block=block.trim_matches('\n');
        if block.is_empty() || block=="NOTE" || block.starts_with("NOTE ") || block.starts_with("NOTE\n") { continue; }
        let mut rows=block.split('\n');
        let first=rows.next().ok_or("invalid_webvtt")?;
        let timing=if first.contains("-->") { first } else { rows.next().ok_or("invalid_webvtt")? };
        let times: Vec<_>=timing.split("-->").collect();
        if times.len()!=2 { return Err("invalid_time"); }
        let start=stamp(times[0].trim())?;
        let end=stamp(times[1].split_whitespace().next().ok_or("invalid_time")?)?;
        if end<=start { return Err("invalid_range"); }
        let body=rows.collect::<Vec<_>>().join("\n");
        if body.is_empty() { return Err("empty_cue"); }
        if cues.len()>=MAX_CUES { return Err("too_many_cues"); }
        cues.push(Cue { id:cues.len(),start_ms:start,end_ms:end,text:body });
    }
    cues.sort_by_key(|c| (c.start_ms,c.id));
    Ok(cues)
}
pub fn active_cues(cues: &[Cue], media_time_ms: u64, trim_start_ms: u64, trim_end_ms: Option<u64>) -> Vec<usize> {
    if media_time_ms<trim_start_ms || trim_end_ms.is_some_and(|e| media_time_ms>=e) { return vec![]; }
    cues[..cues.partition_point(|c| c.start_ms<=media_time_ms)].iter().filter(|c| media_time_ms<c.end_ms).map(|c| c.id).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    const VTT:&str="WEBVTT\n\n00:00.000 --> 00:01.500\nOne\n\n00:01.500 --> 00:03.000\nTwo";
    #[test] fn production_boundaries_and_seek() {
        let c=build_caption_timeline(VTT,"en",0,None).unwrap();
        for (t,want) in [(1499,vec![0]),(1500,vec![1]),(3000,vec![]),(1,vec![0])] { assert_eq!(active_cues(&c,t,0,None),want); }
        assert!(active_cues(&c,1499,1500,None).is_empty());
        assert_eq!(active_cues(&c,1500,1500,Some(2500)),vec![1]);
        assert!(active_cues(&c,2500,1500,Some(2500)).is_empty());
    }
    #[test] fn refusal_and_literal_text() {
        assert_eq!(build_caption_timeline(&VTT.replace("00:01.500 --> 00:03.000","00:03.000 --> 00:01.500"),"en",0,None),Err("invalid_range"));
        assert_eq!(build_caption_timeline(&"x".repeat(MAX_TRACK_BYTES+1),"en",0,None),Err("track_too_large"));
        assert_eq!(build_caption_timeline(&VTT.replace("One","  日本 <b> literal\nline  "),"ja",0,None).unwrap()[0].text,"  日本 <b> literal\nline  ");
    }
    #[test] fn dispatch_uses_production_parser() {
        let input=serde_json::json!({"text":VTT,"language":"en","trim_start_ms":1500,"trim_end_ms":3000});
        let result=dispatch(input.clone()).unwrap();
        assert_eq!(result["cues"][1]["start_ms"],1500);
        for (at,want) in [(1499,serde_json::json!([])),(1500,serde_json::json!([1])),(3000,serde_json::json!([]))] {
            let mut lookup=input.clone(); lookup["at_ms"]=serde_json::json!(at);
            assert_eq!(dispatch(lookup).unwrap()["active_ids"],want);
        }
        let mut invalid=input.clone(); invalid["text"]=serde_json::json!(VTT.replace("00:00.000","00:60.000"));
        assert_eq!(dispatch(invalid).unwrap_err(),"invalid_time");
        let mut invalid=input.clone();invalid["trim_end_ms"]=serde_json::json!(1000);
        assert_eq!(dispatch(invalid).unwrap_err(),"invalid_trim");
        let mut invalid=input;invalid["text"]=serde_json::json!("WEBVTT\n\n00:00.000 --> 00:01.000\n�");
        assert_eq!(dispatch(invalid).unwrap_err(),"invalid_encoding");
    }
    #[test] fn registered_lookup_is_bounded_and_never_trusts_client_index() {
        dispatch(serde_json::json!({"text":VTT,"language":"en","timeline_id":"fixture-4852","trim_start_ms":0})).unwrap();
        for (at,want) in [(1499,serde_json::json!([0])),(1500,serde_json::json!([1])),(3000,serde_json::json!([]))] {
            assert_eq!(dispatch(serde_json::json!({"timeline_id":"fixture-4852","at_ms":at})).unwrap()["active_ids"],want);
        }
        assert_eq!(dispatch(serde_json::json!({"timeline_id":"missing","at_ms":0})).unwrap_err(),"timeline_unavailable");
        assert_eq!(dispatch(serde_json::json!({"text":VTT,"language":"en","timeline_id":"fixture-4852"})).unwrap_err(),"timeline_id_reused");
    }
}

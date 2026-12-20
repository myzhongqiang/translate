use std::io::Read as _;
use std::collections::HashMap;
use std::io::{BufRead,BufReader,Read,Write};
use std::process::{Command,Stdio};
use std::sync::{Arc,Condvar,Mutex};
use std::time::{Instant,SystemTime,UNIX_EPOCH};
#[derive(Clone)]
struct Channel{id:String,name:String,logo:String,tvg_id:String,src:String,engine:String,lang:String,tmode:String,group:String}
// No bundled EPG source: fresh installs start with an empty EPG URL and
// the user fills in their own guide address on the web UI. An empty URL
// means the subscription header carries no x-tvg-url.
const DEFAULT_EPG_URL:&str="";
// Generic tvg-id rule: empty tvg-id -> generate from the channel name:
// drop spaces/separators, uppercase ASCII, keep Chinese/digits
// (e.g. "News Channel" -> "NEWSCHANNEL", "频道A" -> "频道A").
// Hand-filled values are never overwritten.
fn generic_tvg_id(name:&str)->String{
 name.trim().strip_suffix("-翻译").unwrap_or(name.trim()).chars()
  .filter(|c|!c.is_whitespace()&&!"-_./\\\\·・:：()（）[]【】'\"".contains(*c))
  .map(|c|c.to_ascii_uppercase()).collect()}
fn fill_tvg_id(name:&str,tvg_id:&str)->String{
 let cur=tvg_id.trim();
 if cur.is_empty(){generic_tvg_id(name)}else{cur.to_string()}}
fn migrate_epg_url(u:&str)->String{
 // Keep whatever the user saved (including empty = disabled) as-is.
 u.to_string()}
fn valid_epg_url(u:&str)->bool{
 let u=u.trim(); if u.is_empty(){return true;}
 if !(u.starts_with("http://")||u.starts_with("https://")){return false;}
 let path=u.split(['?','#']).next().unwrap_or("").to_lowercase();
 path.ends_with(".xml")||path.ends_with(".xml.gz")}
fn sub_header(epg_url:&str)->String{
 if epg_url.trim().is_empty(){"#EXTM3U\n".to_string()}
 else{format!("#EXTM3U x-tvg-url=\"{}\"\n",epg_url.trim().replace('"',""))}}
fn extinf(c:&Channel)->String{
 let tid=if c.tvg_id.is_empty(){String::new()}else{format!("tvg-id=\"{}\" ",c.tvg_id.replace('"',""))};
 format!("#EXTINF:-1 {}tvg-logo=\"{}\" group-title=\"{}\",{}",tid,c.logo,c.group,c.name)}
struct ChanState{last_req:Instant,running:bool,seq:u64,dead:bool,gen:u64,last_stop:Option<Instant>,ready:bool,started:Instant}
#[derive(Clone)]
struct SubToken{id:String,name:String,hash:String,prefix:String,created:u64,expires:u64,enabled:bool}
struct Global{channels:Vec<Channel>,tokens:Vec<SubToken>,token_required:bool,epg_url:String,states:HashMap<String,ChanState>,fontsize:u32,bottom:u32,maxchars:u32,res:u32,idle:u64,maxch:usize,asrmax:usize,azure_key:String,azure_region:String,tencent_id:String,tencent_key:String,admin_hash:String,volc_ak:String,volc_sk:String,niu_key:String,aliyun_id:String,aliyun_secret:String,huawei_ak:String,huawei_sk:String,huawei_project:String,huawei_region:String,caiyun_token:String,mymemory_email:String,deepl_key:String,engine_order:Vec<String>,engine_off:Vec<String>,glossary:String,audio_pre:bool,asr_model:String,log:Vec<String>}
type G=Arc<Mutex<Global>>;
fn now_id()->String{format!("{}",SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis())}
fn save(g:&G){let s=g.lock().unwrap();let mut arr=vec![];for c in &s.channels{arr.push(serde_json::json!({"id":c.id,"name":c.name,"logo":c.logo,"tvg_id":c.tvg_id,"src":c.src,"engine":c.engine,"lang":c.lang,"tmode":c.tmode,"group":c.group}));}
 let v=serde_json::json!({"channels":arr,"fontsize":s.fontsize,"bottom":s.bottom,"maxchars":s.maxchars,"res":s.res,"idle":s.idle,"maxch":s.maxch,"asrmax":s.asrmax,"azure_key":s.azure_key,"azure_region":s.azure_region,"tencent_id":s.tencent_id,"tencent_key":s.tencent_key,"admin_hash":s.admin_hash,"volc_ak":s.volc_ak,"volc_sk":s.volc_sk,"niu_key":s.niu_key,"aliyun_id":s.aliyun_id,"aliyun_secret":s.aliyun_secret,"huawei_ak":s.huawei_ak,"huawei_sk":s.huawei_sk,"huawei_project":s.huawei_project,"huawei_region":s.huawei_region,"caiyun_token":s.caiyun_token,"mymemory_email":s.mymemory_email,"deepl_key":s.deepl_key,"token_required":s.token_required,"epg_url":s.epg_url,"engine_order":s.engine_order,"engine_off":s.engine_off,"glossary":s.glossary,"audio_pre":s.audio_pre,"asr_model":s.asr_model,"tokens":s.tokens.iter().map(|t|serde_json::json!({"id":t.id,"name":t.name,"hash":t.hash,"prefix":t.prefix,"created":t.created,"expires":t.expires,"enabled":t.enabled})).collect::<Vec<_>>()});
 std::fs::write(&format!("{}/config.json",data_dir()),v.to_string()).ok();}
fn load()->Global{
 let mut g=Global{channels:vec![],tokens:vec![],token_required:false,epg_url:DEFAULT_EPG_URL.into(),states:HashMap::new(),fontsize:36,bottom:70,maxchars:30,res:540,idle:90,maxch:2,asrmax:2,azure_key:String::new(),azure_region:"westus2".into(),tencent_id:String::new(),tencent_key:String::new(),admin_hash:String::new(),volc_ak:String::new(),volc_sk:String::new(),niu_key:String::new(),aliyun_id:String::new(),aliyun_secret:String::new(),huawei_ak:String::new(),huawei_sk:String::new(),huawei_project:String::new(),huawei_region:"cn-north-4".into(),caiyun_token:String::new(),mymemory_email:String::new(),deepl_key:String::new(),engine_order:default_engine_order(),engine_off:vec![],glossary:default_glossary().to_string(),audio_pre:true,asr_model:"sensevoice".into(),log:vec![]};
 if let Ok(t)=std::fs::read_to_string(&format!("{}/config.json",data_dir())){if let Ok(v)=serde_json::from_str::<serde_json::Value>(&t){
  g.fontsize=clamp_fontsize(v["fontsize"].as_u64().unwrap_or(36)as u32); g.bottom=v["bottom"].as_u64().unwrap_or(70)as u32; g.maxchars=v["maxchars"].as_u64().unwrap_or(30)as u32; g.res=v["res"].as_u64().unwrap_or(540)as u32; g.idle=v["idle"].as_u64().unwrap_or(90); g.maxch=v["maxch"].as_u64().unwrap_or(2)as usize; g.asrmax=(v["asrmax"].as_u64().unwrap_or(2)as usize).clamp(1,4);
  g.azure_key=v["azure_key"].as_str().unwrap_or("").into(); g.azure_region=v["azure_region"].as_str().unwrap_or("westus2").into();
  g.tencent_id=v["tencent_id"].as_str().unwrap_or("").into(); g.tencent_key=v["tencent_key"].as_str().unwrap_or("").into(); g.admin_hash=v["admin_hash"].as_str().unwrap_or("").into(); g.volc_ak=v["volc_ak"].as_str().unwrap_or("").into(); g.volc_sk=v["volc_sk"].as_str().unwrap_or("").into(); g.niu_key=v["niu_key"].as_str().unwrap_or("").into();
  g.aliyun_id=v["aliyun_id"].as_str().unwrap_or("").into(); g.aliyun_secret=v["aliyun_secret"].as_str().unwrap_or("").into();
  g.huawei_ak=v["huawei_ak"].as_str().unwrap_or("").into(); g.huawei_sk=v["huawei_sk"].as_str().unwrap_or("").into();
  g.huawei_project=v["huawei_project"].as_str().unwrap_or("").into(); g.huawei_region=v["huawei_region"].as_str().filter(|x|!x.is_empty()).unwrap_or("cn-north-4").into();
  g.caiyun_token=v["caiyun_token"].as_str().unwrap_or("").into(); g.mymemory_email=v["mymemory_email"].as_str().unwrap_or("").into(); g.deepl_key=v["deepl_key"].as_str().unwrap_or("").into();
  if g.azure_key.is_empty(){g.azure_key=std::env::var("AZURE_TRANSLATOR_KEY").unwrap_or_default();}
  if g.tencent_id.is_empty(){g.tencent_id=std::env::var("TENCENT_SECRET_ID").unwrap_or_default();}
  if g.tencent_key.is_empty(){g.tencent_key=std::env::var("TENCENT_SECRET_KEY").unwrap_or_default();}
  if g.volc_ak.is_empty(){g.volc_ak=std::env::var("VOLC_AK").unwrap_or_default();}
  if g.volc_sk.is_empty(){g.volc_sk=std::env::var("VOLC_SK").unwrap_or_default();}
  if g.niu_key.is_empty(){g.niu_key=std::env::var("NIU_APIKEY").unwrap_or_default();}
  if g.aliyun_id.is_empty(){g.aliyun_id=std::env::var("ALIYUN_ACCESS_KEY_ID").unwrap_or_default();}
  if g.aliyun_secret.is_empty(){g.aliyun_secret=std::env::var("ALIYUN_ACCESS_KEY_SECRET").unwrap_or_default();}
  if g.huawei_ak.is_empty(){g.huawei_ak=std::env::var("HUAWEI_AK").unwrap_or_default();}
  if g.huawei_sk.is_empty(){g.huawei_sk=std::env::var("HUAWEI_SK").unwrap_or_default();}
  if g.huawei_project.is_empty(){g.huawei_project=std::env::var("HUAWEI_PROJECT_ID").unwrap_or_default();}
  if g.caiyun_token.is_empty(){g.caiyun_token=std::env::var("CAIYUN_TOKEN").unwrap_or_default();}
  if g.mymemory_email.is_empty(){g.mymemory_email=std::env::var("MYMEMORY_EMAIL").unwrap_or_default();}
  if g.deepl_key.is_empty(){g.deepl_key=std::env::var("DEEPL_AUTH_KEY").unwrap_or_default();}
  g.token_required=v["token_required"].as_bool().unwrap_or(false);
  {let ord=v["engine_order"].as_array().map(|a|a.iter().filter_map(|x|x.as_str().map(|y|y.to_string())).collect()).unwrap_or_default();
   let off=v["engine_off"].as_array().map(|a|a.iter().filter_map(|x|x.as_str().map(|y|y.to_string())).collect()).unwrap_or_default();
   let (o,f)=sanitize_engines(ord,off);g.engine_order=o;g.engine_off=f;}
  if let Some(u)=v["epg_url"].as_str(){g.epg_url=migrate_epg_url(u);}
  // glossary/audio_pre (2026-12-19): absent in old configs -> built-in
  // default glossary + preprocessing on; present-but-empty glossary
  // means the user cleared it (disabled), kept as-is.
  if let Some(t)=v["glossary"].as_str(){g.glossary=t.to_string();}
  if let Some(b)=v["audio_pre"].as_bool(){g.audio_pre=b;}
  if let Some(t)=v["asr_model"].as_str(){g.asr_model=sanitize_asr_model(t).to_string();}
  if let Some(a)=v["tokens"].as_array(){for t in a{g.tokens.push(SubToken{id:t["id"].as_str().unwrap_or("").into(),name:t["name"].as_str().unwrap_or("").into(),hash:t["hash"].as_str().unwrap_or("").into(),prefix:t["prefix"].as_str().unwrap_or("").into(),created:t["created"].as_u64().unwrap_or(0),expires:t["expires"].as_u64().unwrap_or(0),enabled:t["enabled"].as_bool().unwrap_or(true)});}}
  if let Some(a)=v["channels"].as_array(){for c in a{g.channels.push(Channel{id:c["id"].as_str().unwrap_or("").into(),name:c["name"].as_str().unwrap_or("").into(),logo:c["logo"].as_str().unwrap_or("").into(),tvg_id:fill_tvg_id(c["name"].as_str().unwrap_or(""),c["tvg_id"].as_str().unwrap_or("")),src:c["src"].as_str().unwrap_or("").into(),engine:sanitize_channel_engine(c["engine"].as_str().unwrap_or("auto")).into(),lang:c["lang"].as_str().unwrap_or("auto").into(),tmode:c["tmode"].as_str().unwrap_or("online").into(),group:c["group"].as_str().unwrap_or(if c["lang"].as_str()==Some("yue"){"粤语台"}else{"英文频道"}).into()});}}}}
 // No bundled default channel (2026-12-17): a fresh install
 // starts with an empty channel list; users add their own channels.
 g}
fn bj_time()->String{
 let secs=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d|d.as_secs()).unwrap_or(0)+8*3600;
 let (d,t)=(secs/86400,secs%86400);
 let (mut y,mut rem)=(1970i64,d as i64);
 loop{let leap=if (y%4==0&&y%100!=0)||y%400==0{366}else{365};if rem<leap{break;}rem-=leap;y+=1;}
 let md=[31,if (y%4==0&&y%100!=0)||y%400==0{29}else{28},31,30,31,30,31,31,30,31,30,31];
 let mut mo=0;while rem>=md[mo]{rem-=md[mo];mo+=1;}
 format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}",y,mo+1,rem+1,t/3600,(t%3600)/60,t%60)
}
fn data_dir()->String{std::env::var("DATA_DIR").unwrap_or("/data".into())}
// ASR model choice (2026-12-20): global subtitle-page switch,
// SenseVoice (default, CPU) or Qwen3-ASR on the Intel iGPU (OpenVINO).
// Anything else in config/API falls back to SenseVoice.
fn sanitize_asr_model(v:&str)->&'static str{if v=="qwen3"{"qwen3"}else{"sensevoice"}}
// Per-channel ASR engine (2026-12-20): each channel picks
// auto/sensevoice/whisper/qwen3 in its edit form; "auto" (and any
// unknown/legacy value) follows the global subtitle-page default.
fn sanitize_channel_engine(v:&str)->&'static str{match v{"sensevoice"=>"sensevoice","whisper"=>"whisper","qwen3"=>"qwen3",_=>"auto"}}
fn resolve_channel_asr(engine:&str,global:&str)->&'static str{match sanitize_channel_engine(engine){"sensevoice"=>"sensevoice","whisper"=>"whisper","qwen3"=>"qwen3",_=>sanitize_asr_model(global)}}
fn asr_timeout_secs(model:&str,first:bool)->u64{
 // Qwen3 GPU first call includes OpenVINO compile/cache load (~7-14s
 // measured on the NAS) on top of inference; SenseVoice load is ~1s.
 match (model,first){("qwen3",true)=>45,("qwen3",false)=>20,(_,true)=>20,(_,false)=>12}}
// Translation quota counting (2026-12-17): Azure Translator F0 and
// Volcengine machine translation both give 2,000,000 free source characters
// per month; Volcengine has no per-character usage alert, so the container
// counts itself. Successful Azure/Volc calls add the source text's Unicode
// character count (same basis as both providers' billing). Cache hits and
// failed calls are not counted. Persisted to /data/usage.json bucketed by
// UTC+8 calendar month, last 6 months kept; a new month starts at 0.
// Counting starts at deployment: earlier same-month usage is unknown here,
// the provider bill remains authoritative.
const QUOTA_LIMIT:u64=2_000_000; // azure + volc free chars/month
const NIU_DAY_LIMIT:u64=200_000; // niu free chars/day
// month "YYYY-MM" -> (azure, volc, tencent, niu); niu also keeps day
// buckets "YYYY-MM-DD" -> (0,0,0,niu_today). Homepage shows a quota card
// for every service whose key is filled on the keys page (
// 2026-12-17): azure/volc monthly free quota, tencent monthly usage with
// estimated cost (no free quota, 58 CNY per 1M chars), niu daily free
// quota plus monthly total. Google needs no key and is not counted.
type UsageMap=std::collections::BTreeMap<String,std::collections::BTreeMap<String,u64>>;
static USAGE:Mutex<Option<UsageMap>>=Mutex::new(None);
fn bj_month()->String{bj_time()[..7].to_string()}
fn usage_path()->String{format!("{}/usage.json",data_dir())}
fn usage_load_from(path:&str)->UsageMap{
 let mut map=UsageMap::new();
 if let Ok(t)=std::fs::read_to_string(path){
  if let Ok(v)=serde_json::from_str::<serde_json::Value>(&t){
   if let Some(obj)=v.as_object(){
    for (bucket,e) in obj{
     let mut inner=std::collections::BTreeMap::new();
     if let Some(o)=e.as_object(){for (svc,n) in o{if let Some(n)=n.as_u64(){inner.insert(svc.clone(),n);}}}
     map.insert(bucket.clone(),inner);}}}}
 map}
fn usage_save_to(path:&str,map:&UsageMap){
 let mut obj=serde_json::Map::new();
 for (bucket,inner) in map{
  let mut o=serde_json::Map::new();
  for (svc,n) in inner{o.insert(svc.clone(),serde_json::json!(n));}
  obj.insert(bucket.clone(),serde_json::Value::Object(o));}
 std::fs::write(path,serde_json::Value::Object(obj).to_string()).ok();}
fn usage_add_to(map:&mut UsageMap,bucket:&str,svc:&str,chars:u64)->u64{
 let e=map.entry(bucket.to_string()).or_default();
 let total={let v=e.entry(svc.to_string()).or_insert(0);*v+=chars;*v};
 // keep only the most recent 6 month buckets and 8 day buckets;
 // the "total" bucket (DeepL cumulative) is never pruned
 for (len,keep) in [(7usize,6usize),(10,8)]{
  loop{let keys:Vec<String>=map.keys().filter(|k|k.len()==len).cloned().collect();
   if keys.len()<=keep{break;}map.remove(&keys[0]);}}
 total}
// Adds chars to the month bucket (all services), the day bucket
// (niu/mymemory daily quotas) and the cumulative "total" bucket
// (DeepL one-off allowance). Returns (month, day, total) for svc.
fn usage_add(svc:&str,chars:u64)->(u64,u64,u64){
 let mut guard=USAGE.lock().unwrap();
 let map=guard.get_or_insert_with(||usage_load_from(&usage_path()));
 let month_total=usage_add_to(map,&bj_month(),svc,chars);
 let day_total=if svc=="niu"||svc=="mymemory"{usage_add_to(map,&bj_time()[..10],svc,chars)}else{0};
 let total=if svc=="deepl"{usage_add_to(map,"total",svc,chars)}else{0};
 usage_save_to(&usage_path(),map);
 (month_total,day_total,total)}
// (month, per-service month usage, niu today, mymemory today, deepl total)
fn usage_current()->(String,std::collections::BTreeMap<String,u64>,u64,u64,u64){
 let month=bj_month();
 let mut guard=USAGE.lock().unwrap();
 let map=guard.get_or_insert_with(||usage_load_from(&usage_path()));
 let month_map=map.get(&month).cloned().unwrap_or_default();
 let today=map.get(&bj_time()[..10]);
 let niu_today=today.and_then(|e|e.get("niu")).cloned().unwrap_or(0);
 let mm_today=today.and_then(|e|e.get("mymemory")).cloned().unwrap_or(0);
 let deepl_total=map.get("total").and_then(|e|e.get("deepl")).cloned().unwrap_or(0);
 (month,month_map,niu_today,mm_today,deepl_total)}
const MILLION_LIMIT:u64=1_000_000; // aliyun/huawei/caiyun free chars/month, deepl one-off total
const MYMEMORY_DAY_LIMIT:u64=50_000; // with email; 5,000 anonymous
fn fmt_num(n:u64)->String{
 let s=n.to_string();let mut out=String::new();
 for (i,c) in s.chars().enumerate(){if i>0&&(s.len()-i)%3==0{out.push(',');}out.push(c);}
 out}
fn quota_card(name:&str,used:u64,limit:u64,period:&str,extra:&str)->String{
 let pct=used as f64*100.0/limit as f64;
 let color=if pct>=95.0{"#ef4444"}else if pct>=80.0{"#f59e0b"}else{"#22c55e"};
 format!("<div class=\"quota\"><div class=\"qhead\"><span>{}</span><span class=\"qnum\" style=\"color:{}\">{}{} / {} 字符 · {:.1}%</span></div><div class=\"qbar\"><div class=\"qfill\" style=\"width:{:.1}%;background:{}\"></div></div><div class=\"qsub\">{}免费额度{}，计数自部署后开始，以官网账单为准{}</div></div>",
  name,color,period,fmt_num(used),fmt_num(limit),pct,pct.min(100.0),color,period,
  if pct>=100.0{"已用完，超出部分开始计费"}else if pct>=95.0{"即将用完"}else if pct>=80.0{"已用八成"}else{"充足"},extra)}
fn tencent_card(used:u64)->String{
 let cost=used as f64*58.0/1_000_000.0;
 let width=(used as f64*100.0/1_000_000.0).min(100.0);
 format!("<div class=\"quota\"><div class=\"qhead\"><span>腾讯翻译</span><span class=\"qnum\" style=\"color:#4da3ff\">本月已用 {} 字符</span></div><div class=\"qbar\"><div class=\"qfill\" style=\"width:{:.1}%;background:#4da3ff\"></div></div><div class=\"qsub\">无免费额度，58 元/百万字符，本月估算费用 ¥{:.2}，以官网账单为准</div></div>",
  fmt_num(used),width,cost)}
fn app_dir()->String{std::env::var("APP_DIR").unwrap_or("/app".into())}
// P1: one global ureq Agent with a connection pool. Every source playlist,
// segment download and translation call reuses keep-alive connections
// instead of a fresh TCP+TLS handshake per request.
fn agent()->&'static ureq::Agent{
 static AGENT:std::sync::OnceLock<ureq::Agent>=std::sync::OnceLock::new();
 AGENT.get_or_init(||ureq::AgentBuilder::new()
  .timeout_connect(std::time::Duration::from_secs(5))
  .timeout_read(std::time::Duration::from_secs(15))
  .build())}
fn log(g:&G,m:String){let m=format!("[{}] {}",bj_time(),m);println!("{}",m);let mut s=g.lock().unwrap();s.log.push(m);if s.log.len()>40{s.log.remove(0);}}
// Global ASR concurrency limit: at most N channels recognise at once
// (web UI 「同时识别频道数」, 1-4, default 2, applied immediately).
// 2026-12-17 NAS log: several channels recognised simultaneously, the N100
// was saturated, SenseVoice hit the 8s timeout, got killed and the model
// reload made the next segment slower still (timeout death spiral,
// consecutive segments without subtitles, load 8.7). Extra channels now
// queue for a permit instead of piling onto the CPU. Queue wait is capped
// (20s) and does NOT count towards the recognition timeout; on queue
// timeout the segment simply gets no subtitle. Whisper shares the same
// semaphore (it is even heavier). The cold-start first segment still
// skips ASR entirely and never takes a permit.
struct AsrSemaphore{state:Mutex<(usize,usize)>,cond:Condvar} // (active, limit) - limit adjustable at runtime from the web UI
struct AsrPermit(Arc<AsrSemaphore>);
impl Drop for AsrPermit{
 fn drop(&mut self){
  let mut st=self.0.state.lock().unwrap();
  st.0=st.0.saturating_sub(1);
  self.0.cond.notify_all();
 }
}
enum AsrAcquire{Granted(AsrPermit,std::time::Duration),QueueTimeout,Cancelled}
impl AsrSemaphore{
 fn new(limit:usize)->Arc<Self>{Arc::new(Self{state:Mutex::new((0,limit.clamp(1,4))),cond:Condvar::new()})}
 // Web UI 「同时识别频道数」: takes effect immediately, no restart.
 // Raising the limit wakes queued channels; lowering it lets running
 // recognitions finish and blocks new ones until active < limit.
 fn set_limit(&self,limit:usize){
  let mut st=self.state.lock().unwrap();
  st.1=limit.clamp(1,4);
  self.cond.notify_all();
 }
 #[cfg(test)]
 fn limit(&self)->usize{self.state.lock().unwrap().1}
 // Wait up to `timeout` for a permit. `cancelled` is polled while
 // queueing (channel stopped / superseded) so a queued request abandons
 // promptly instead of holding the stage thread. `on_queue` fires once
 // if the caller actually has to wait.
 fn acquire(self:&Arc<Self>,timeout:std::time::Duration,cancelled:&dyn Fn()->bool,on_queue:&dyn Fn(usize))->AsrAcquire{
  let start=Instant::now();
  let mut st=self.state.lock().unwrap();
  let mut queued=false;
  loop{
   if st.0<st.1{st.0+=1;return AsrAcquire::Granted(AsrPermit(self.clone()),start.elapsed());}
   if cancelled(){return AsrAcquire::Cancelled;}
   let waited=start.elapsed();
   if waited>=timeout{return AsrAcquire::QueueTimeout;}
   if !queued{queued=true;on_queue(st.1);} // pass limit: callback must not re-lock the semaphore
   let slice=std::cmp::min(std::time::Duration::from_millis(500),timeout-waited);
   let (guard,_)=self.cond.wait_timeout(st,slice).unwrap();
   st=guard;
  }
 }
}
fn asr_semaphore()->&'static Arc<AsrSemaphore>{
 static SEM:std::sync::OnceLock<Arc<AsrSemaphore>>=std::sync::OnceLock::new();
 SEM.get_or_init(||AsrSemaphore::new(2))}


// Encode command builder (testable). Three paths, tried in order when
// HWACCEL=vaapi: (1) VAAPI decode+scale, CPU drawtext on the small frame,
// VAAPI encode; (2) CPU decode/scale/drawtext + VAAPI encode (previous
// behaviour); (3) libx264 software. drawtext is a CPU filter, so path 1
// downloads the already-downscaled frame (540p, 4x smaller than 1080p),
// draws subtitles, and uploads again.
fn build_encode_cmds(raw:&str,ts:&str,sub:&str,fontsize:u32,bottom:u32,res:u32,ts_offset:f64,hw:&str)->Vec<(&'static str,Vec<String>)>{
 let (w,h)=(res*16/9,res);
 let draw=format!("drawtext=fontfile={}/font.ttf:textfile={}:fontsize={}:fontcolor=white:borderw=2:bordercolor=black:shadowcolor=black@0.8:shadowx=2:shadowy=2:x=(w-text_w)/2:y=h-{}",app_dir(),sub,fontsize,bottom);
 let vf_cpu=format!("fps=25,scale={}:{},{}",w,h,draw);
 let off=format!("{:.3}",ts_offset);
 let tail=|codec:&[&str]|->Vec<String>{
  let mut v:Vec<String>=codec.iter().map(|x|x.to_string()).collect();
  v.extend(["-r","25","-g","50","-keyint_min","50","-sc_threshold","0","-output_ts_offset",&off,"-c:a","aac",ts].iter().map(|x|x.to_string()));
  v
 };
 let mut cmds=vec![];
 if hw=="vaapi"{
  // Path 1: full VAAPI decode + scale_vaapi, hwdownload small frame,
  // fps+drawtext on CPU, hwupload, h264_vaapi encode.
  let vf_gpu=format!("scale_vaapi=w={}:h={}:format=nv12,hwdownload,format=nv12,fps=25,{},format=nv12,hwupload",w,h,draw);
  let mut c:Vec<String>=["-y","-hwaccel","vaapi","-hwaccel_device","/dev/dri/renderD128","-hwaccel_output_format","vaapi","-threads","4","-i",raw,"-vf",&vf_gpu].iter().map(|x|x.to_string()).collect();
  c.extend(tail(&["-c:v","h264_vaapi","-b:v","2500k","-maxrate","2500k","-bufsize","5000k"]));
  cmds.push(("VAAPI硬解+硬编",c));
  // Path 2: previous behaviour, CPU decode + VAAPI encode.
  let vf2=format!("{},format=nv12,hwupload",vf_cpu);
  let mut c:Vec<String>=["-y","-vaapi_device","/dev/dri/renderD128","-threads","4","-i",raw,"-vf",&vf2].iter().map(|x|x.to_string()).collect();
  c.extend(tail(&["-c:v","h264_vaapi","-b:v","2500k","-maxrate","2500k","-bufsize","5000k"]));
  cmds.push(("CPU解码+VAAPI硬编",c));
 }
 // Path 3: software fallback, always present.
 let mut c:Vec<String>=["-y","-threads","4","-i",raw,"-vf",&vf_cpu].iter().map(|x|x.to_string()).collect();
 c.extend(tail(&["-c:v","libx264","-preset","ultrafast","-tune","zerolatency","-threads","2","-crf","28","-b:v","2500k","-maxrate","2500k","-bufsize","5000k"]));
 cmds.push(("libx264软件编码",c));
 cmds
}

fn run(cmd:&str,args:&[&str])->bool{Command::new(cmd).args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s|s.success()).unwrap_or(false)}
fn probe_height(path:&str)->u32{let out=Command::new("ffprobe").args(["-v","error","-select_streams","v:0","-show_entries","stream=height","-of","csv=p=0",path]).output();
 out.ok().and_then(|o|String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").trim().parse::<u32>().ok()).filter(|h|*h>=144&&*h<=4320).unwrap_or(0)}
fn probe_dur(path:&str)->f64{let out=Command::new("ffprobe").args(["-v","error","-show_entries","format=duration","-of","csv=p=0",path]).output();
 out.ok().and_then(|o|String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok()).filter(|d|*d>0.5&&*d<30.0).unwrap_or(5.0)}
fn urlencoding(s:&str)->String{let mut o=String::new();for b in s.bytes(){match b{b'A'..=b'Z'|b'a'..=b'z'|b'0'..=b'9'|b'-'|b'_'|b'.'|b'~'=>o.push(b as char),_=>o.push_str(&format!("%{:02X}",b))}}o}
fn urldecode(s:&str)->String{let b=s.as_bytes();let mut o=vec![];let mut i=0;while i<b.len(){if b[i]==b'%'&&i+2<b.len(){if let Ok(v)=u8::from_str_radix(&s[i+1..i+3],16){o.push(v);i+=3;continue;}}o.push(if b[i]==b'+'{b' '}else{b[i]});i+=1;}String::from_utf8_lossy(&o).to_string()}
// P0: Google free endpoint circuit breaker. On 302-sorry/429/timeout/non-JSON
// the shared proxy exit IP is rate-limited; skip Google for 10 minutes
// (GOOGLE_CIRCUIT_SECS overrides, for tests) instead of wasting 2-3.5s
// per segment, then automatically probe once after expiry.
static GOOGLE_BLOCKED_UNTIL:Mutex<Option<Instant>>=Mutex::new(None);
fn google_circuit_secs()->u64{std::env::var("GOOGLE_CIRCUIT_SECS").ok().and_then(|v|v.parse().ok()).unwrap_or(600)}
fn google_translate(g:&G,text:&str,sl:&str)->Option<String>{
 {let until=*GOOGLE_BLOCKED_UNTIL.lock().unwrap();
  if let Some(u)=until{if Instant::now()<u{
   log(g,format!("[翻译] 谷歌熔断中（剩{}秒），跳过谷歌走备用",(u-Instant::now()).as_secs()));
   return None;}}}
 let base=std::env::var("GOOGLE_TRANSLATE_URL").unwrap_or("https://translate.googleapis.com/translate_a/single".into());
 let url=format!("{}?client=gtx&sl={}&tl=zh-CN&dt=t&q={}",base,sl,urlencoding(text));
 let result=(||->Option<String>{
  let resp=agent().get(&url).timeout(std::time::Duration::from_secs(3)).call().ok()?;
  if resp.status()!=200{return None;}
  let v=resp.into_json::<serde_json::Value>().ok()?;
  let mut out=String::new();
  if let Some(arr)=v[0].as_array(){for x in arr{if let Some(s)=x[0].as_str(){out.push_str(s);}}}
  if out.is_empty(){None}else{Some(out)}})();
 if result.is_none(){
  let secs=google_circuit_secs();
  *GOOGLE_BLOCKED_UNTIL.lock().unwrap()=Some(Instant::now()+std::time::Duration::from_secs(secs));
  log(g,format!("[翻译] 谷歌接口失败（302/429/超时），熔断{}秒，切换备用翻译",secs));
 }
 result}
// P1: translation cache, 500 entries LRU-ish (FIFO eviction is fine here:
// repeated news phrases are the win, exact LRU order is not critical).
static TRANS_CACHE:Mutex<Option<(HashMap<String,String>,std::collections::VecDeque<String>)>>=Mutex::new(None);
fn cache_get(key:&str)->Option<String>{
 let mut guard=TRANS_CACHE.lock().unwrap();
 let (map,_)=guard.get_or_insert_with(||(HashMap::new(),std::collections::VecDeque::new()));
 map.get(key).cloned()}
fn cache_put(key:String,val:String){
 let mut guard=TRANS_CACHE.lock().unwrap();
 let (map,order)=guard.get_or_insert_with(||(HashMap::new(),std::collections::VecDeque::new()));
 if !map.contains_key(&key){order.push_back(key.clone());}
 map.insert(key,val);
 while order.len()>500{if let Some(old)=order.pop_front(){map.remove(&old);}}}
fn truncate_words(s:&str,max_chars:usize)->String{
 let s=s.trim();
 if s.chars().count()<=max_chars{return s.to_string();}
 let mut out=String::new();
 for w in s.split_whitespace(){
  let add=if out.is_empty(){w.chars().count()}else{1+w.chars().count()};
  if out.chars().count()+add>max_chars{break;}
  if !out.is_empty(){out.push(' ');}
  out.push_str(w);
 }
 if out.is_empty(){s.chars().take(max_chars).collect()}else{out}}

// ---- Context / sentence-merge / tail-display helpers (2026-12-17) ----
// Playback path is unchanged: no extra waiting, same encode/pull/ASR
// concurrency. These only change WHAT text is sent to translation and
// WHICH part of the translation is burned into the frame.
const SENT_END:&str="。！？.!?…";
fn split_sentences(s:&str)->Vec<String>{
 let mut out=vec![];let mut cur=String::new();
 for c in s.trim().chars(){
  cur.push(c);
  if SENT_END.contains(c){let t=cur.trim().to_string();if !t.is_empty(){out.push(t);}cur=String::new();}
 }
 let t=cur.trim().to_string();if !t.is_empty(){out.push(t);}
 out}
// Last sentence of a segment, capped at ~80 chars (tail kept, cut at a
// word/clause boundary when possible). Used as translation context.
fn context_of(prev:&str)->String{
 let last=split_sentences(prev).pop().unwrap_or_default();
 if last.chars().count()<=80{return last;}
 let tail:String=last.chars().skip(last.chars().count()-80).collect();
 // drop the partial first word/clause so context starts cleanly
 if let Some(i)=tail.find(|c:char|c==' '||"，。、；：,;:".contains(c)){
  if i>0&&i<40{return tail[i+tail[i..].chars().next().unwrap().len_utf8()..].trim().to_string();}
 }
 tail}
fn ends_sentence(s:&str)->bool{
 let t=s.trim().trim_end_matches(|c:char|"\"'”’）)】」".contains(c));
 t.chars().last().map(|c|SENT_END.contains(c)).unwrap_or(false)}
fn starts_continuation(s:&str)->bool{
 let t=s.trim();
 if t.is_empty(){return false;}
 // English: lowercase first letter, or a continuation word
 if let Some(c)=t.chars().next(){if c.is_ascii_lowercase(){return true;}}
 let first_word:String=t.chars().take_while(|c|c.is_ascii_alphabetic()).collect::<String>().to_lowercase();
 if ["and","but","or","so","because","which","that","to","of","in","on","at","for","with","from","by","as","than","then","while","when","if"].contains(&first_word.as_str()){return true;}
 // Cantonese/Mandarin continuation starters
 ["但系","所以","因为","然後","然后","跟住","之後","之后","而","但","就","都","也","还","仲","咁","嘅","同埋","而且","不過","不过"].iter().any(|w|t.starts_with(w))}
// Same sentence cut by a segment boundary?
fn is_continuation(prev:&str,cur:&str)->bool{
 !prev.trim().is_empty()&&!cur.trim().is_empty()&&(!ends_sentence(prev)||starts_continuation(cur))}
// Join a cut sentence back together (space only between ASCII words).
fn merge_cut(prev:&str,cur:&str)->String{
 let a=context_of(prev);let b=cur.trim();
 let need_space=a.chars().last().map(|c|c.is_ascii_alphanumeric()).unwrap_or(false)
   &&b.chars().next().map(|c|c.is_ascii_alphanumeric()).unwrap_or(false);
 if need_space{format!("{} {}",a,b)}else{format!("{}{}",a,b)}}
// What is actually sent to the translation service.
fn build_send_text(ctx:&str,text:&str)->String{
 if ctx.trim().is_empty(){text.to_string()}else{format!("{}\n{}",ctx.trim(),text)}}
// Extract the current sentence's translation from a context+current
// reply. Returns None when the service merged everything into one line
// (caller then falls back to translating the current sentence alone),
// so the subtitle is never blank or shifted onto the context sentence.
fn extract_current(translated:&str,ctx:&str)->Option<String>{
 let t=translated.trim();
 if t.is_empty(){return None;}
 if ctx.trim().is_empty(){return Some(t.replace("\n"," "));}
 let lines:Vec<&str>=t.lines().map(|l|l.trim()).filter(|l|!l.is_empty()).collect();
 if lines.len()>=2{
  let last=lines[lines.len()-1];
  if !last.is_empty(){return Some(last.to_string());}
 }
 None}
// Display tail-first: over-long translations keep the LAST complete
// sentence (what was just said), not the head. Still too long: cut
// from the tail at a clause boundary, else hard tail cut.
fn tail_display(s:&str,max:usize)->String{
 let t=s.trim();
 if max==0||t.chars().count()<=max{return t.to_string();}
 let sents=split_sentences(t);
 if let Some(last)=sents.last(){
  if last.chars().count()<=max{
   // include the previous sentence too when it fits (short tail)
   if sents.len()>=2{
    let prev=&sents[sents.len()-2];
    let joined=format!("{}{}",prev,last);
    if joined.chars().count()<=max{return joined;}
   }
   return last.clone();
  }
 }
 let tail:String=t.chars().skip(t.chars().count()-max).collect();
 // cut at the first clause boundary inside the tail if enough remains
 for (i,c) in tail.char_indices(){
  if "，。、；：,;: ".contains(c){
   let rest=tail[i+c.len_utf8()..].trim();
   if rest.chars().count()>=max/2{return rest.to_string();}
   break;
  }
 }
 tail.trim().to_string()}
// clean() + tail_display: strip ASCII letters (existing behaviour for
// translated text) then keep the tail sentence within maxchars.
fn clean_tail(s:&str,n:u32)->String{
 let stripped:String=s.chars().filter(|c|!c.is_ascii_alphabetic()).collect();
 tail_display(stripped.trim(),n as usize)}
// ---- ASR hallucination fragments (2026-12-19) ----
// Language-locked SenseVoice hallucinates a fixed fragment on music /
// non-speech audio: en-locked outputs a lone "The." (music/news channels
// music segments), which then translates to 「这个。」 and spams the
// subtitle. Discard ONLY when the whole segment, normalised, is
// exactly a known fragment and nothing else — a real short sentence
// ("The meeting starts", "Thank you for joining us") never matches,
// so normal speech is untouched. Discarded fragments are not shown,
// not translated (no quota), and do not update prev_text, so a cut
// sentence before the fragment can still merge with the next real
// segment instead of being polluted by the fragment.
fn is_hallucination_fragment(text:&str)->bool{
 // normalise: trim, drop surrounding punctuation/quotes, collapse
 // inner whitespace, lowercase ASCII
 let t=text.trim().trim_matches(|c:char|c.is_whitespace()
   ||".!?…。！？、,，;；:：\"'“”‘’()（）[]【】-—·".contains(c));
 if t.is_empty(){return false;} // empty already handled as silence
 let norm=t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
 matches!(norm.as_str(),
  // English fragments (en-locked hallucination on music/non-English)
  "the"|"thanks"|"thank you"|"thank you very much"
  |"thanks for watching"|"thank you for watching"
  // Chinese/Cantonese equivalents (yue/zh-locked on music)
  |"谢谢观看"|"多谢观看"|"感謝觀看"|"感谢观看"|"多謝觀看")
}
// P0: fallback chain. Primary service first, then the other configured
// services; only services with keys filled are tried. Cantonese keeps
// Azure -> Tencent -> local dictionary. Returns (text, is_original):
// when everything fails the original text is shown instead of a blank.
// Fallback order (2026-12-17): primary first, then
// azure -> volc -> aliyun -> huawei -> caiyun -> deepl -> mymemory ->
// google -> tencent -> niu. Services without keys are skipped.
// Cantonese (yue) is only supported by azure/aliyun/deepl/tencent
// (verified against provider docs 2026-12-17: Huawei MT lists only
// en/zh now, Caiyun only zh/en/ja, MyMemory has no Cantonese pair);
// unsupported services are skipped, local dictionary is the last resort.
const CHAIN_ORDER:[&str;10]=["azure","volc","aliyun","huawei","caiyun","deepl","mymemory","google","tencent","niu"];
fn default_engine_order()->Vec<String>{CHAIN_ORDER.iter().map(|x|x.to_string()).collect()}
// Sanitize saved engine order/off lists (2026-12-19): unknown or
// duplicate names dropped, missing platforms appended in default order.
// Old configs without these fields default to all-on, default order.
fn sanitize_engines(order:Vec<String>,off:Vec<String>)->(Vec<String>,Vec<String>){
 let mut o:Vec<String>=vec![];
 for x in order{if CHAIN_ORDER.contains(&x.as_str())&&!o.contains(&x){o.push(x);}}
 for x in CHAIN_ORDER{if !o.iter().any(|y|y==x){o.push(x.to_string());}}
 let mut f:Vec<String>=vec![];
 for x in off{if CHAIN_ORDER.contains(&x.as_str())&&!f.contains(&x){f.push(x);}}
 (o,f)}
fn svc_supports_yue(svc:&str)->bool{["azure","aliyun","deepl","tencent"].contains(&svc)}
// Engine switch + order (2026-12-19): the saved order IS the
// failover order; switched-off engines never run. A channel pinned to
// one platform tries it first (if on), then the rest of the chain.
fn chain_order_cfg(tmode:&str,yue:bool,order:&[String],off:&[String])->Vec<String>{
 let enabled:Vec<String>=order.iter().filter(|x|!off.contains(x)).cloned().collect();
 let usable=|svc:&str|!yue||svc_supports_yue(svc);
 let mut out:Vec<String>=vec![];
 if CHAIN_ORDER.contains(&tmode)&&enabled.iter().any(|x|x==tmode)&&usable(tmode){out.push(tmode.to_string());}
 for svc in &enabled{if svc!=tmode&&usable(svc){out.push(svc.clone());}}
 out}
fn chain_order(tmode:&str,yue:bool)->Vec<String>{chain_order_cfg(tmode,yue,&default_engine_order(),&[])}
fn engine_free_note(svc:&str)->&'static str{match svc{
 "azure"=>"注册免费额度：200万字符/月，长期免费",
 "volc"=>"注册免费额度：200万字符/月免费，超出后付费",
 "aliyun"=>"注册免费额度：100万字符/月免费",
 "huawei"=>"注册免费额度：100万字符/月；NLP已下线，可能无法开通",
 "caiyun"=>"注册免费额度：100万字符新用户礼包，1个月有效",
 "deepl"=>"注册免费额度：100万字符总量，用完不重置",
 "mymemory"=>"免费额度：免注册5千字符/天，填邮箱5万字符/天",
 "google"=>"免费接口：无额度保证，可能限流",
 "tencent"=>"无免费额度，付费（58元/百万字符）",
 "niu"=>"注册免费额度：约20万字符/天",
 _=>""}}
fn engine_meta(svc:&str)->(&'static str,&'static str,&'static str){match svc{
 "azure"=>("微软 Azure","微","#1f9cf0"),"volc"=>("火山引擎","火","#f04e23"),
 "aliyun"=>("阿里云","阿","#e8590c"),"huawei"=>("华为云","华","#d90429"),
 "caiyun"=>("彩云小译","彩","#9333ea"),"deepl"=>("DeepL","D","#4c5fd5"),
 "mymemory"=>("MyMemory","M","#0891b2"),"google"=>("谷歌","G","#4285f4"),
 "tencent"=>("腾讯云","腾","#00a6a6"),"niu"=>("小牛翻译","牛","#2f9e44"),
 _=>("在线","译","#2563eb")}}
fn svc_label(svc:&str)->&'static str{match svc{"azure"=>"微软","volc"=>"火山","aliyun"=>"阿里云","huawei"=>"华为云","caiyun"=>"彩云小译","deepl"=>"DeepL","mymemory"=>"MyMemory","google"=>"谷歌","tencent"=>"腾讯","niu"=>"小牛",_=>"在线"}}
// (limit, period label) for quota-threshold logging; None = not counted
fn svc_quota(svc:&str,mm_email:bool)->Option<(u64,&'static str)>{
 match svc{
  "azure"|"volc"=>Some((QUOTA_LIMIT,"本月")),
  "aliyun"|"huawei"|"caiyun"=>Some((MILLION_LIMIT,"本月")),
  "deepl"=>Some((MILLION_LIMIT,"累计")),
  "mymemory"=>Some((if mm_email{MYMEMORY_DAY_LIMIT}else{5_000},"今日")),
  "niu"=>Some((NIU_DAY_LIMIT,"今日")),
  _=>None}}

// ---- Proper-noun glossary + audio preprocessing (2026-12-19) ----
// Glossary: one entry per line, `variant1|variant2=固定译法`. Variants
// may be the English name left untranslated by an engine or a wrong
// Chinese rendering; after translation every variant is force-replaced
// with the fixed rendering. Editable on the 设置 page; clearing the box
// disables it. Only a generic example entry is shipped; users add
// their own entries.
fn default_glossary()->&'static str{"Foo|Bar=示例译法"}
fn parse_glossary(text:&str)->Vec<(Vec<String>,String)>{
 let mut out=vec![];
 for line in text.lines(){
  let line=line.trim();
  if line.is_empty()||line.starts_with('#'){continue;}
  if let Some((src,dst))=line.split_once('='){
   let dst=dst.trim().to_string();
   let vars:Vec<String>=src.split('|').map(|x|x.trim().to_string()).filter(|x|!x.is_empty()&&*x!=dst).collect();
   if !dst.is_empty()&&!vars.is_empty(){out.push((vars,dst));}
  }
 }
 // longest variant first so "Foo Bar" wins over "Foo"
 out.sort_by_key(|(vars,_)|std::cmp::Reverse(vars.iter().map(|v|v.chars().count()).max().unwrap_or(0)));
 out}
// Case-insensitive replace for ASCII variants (word-ish: neighbours must
// not be ASCII letters, so "Foobar" is untouched); plain replace for
// CJK variants.
fn replace_variant(text:&str,variant:&str,dst:&str)->String{
 if variant.chars().all(|c|c.is_ascii()){
  let (tl,vl)=(text.to_lowercase(),variant.to_lowercase());
  let mut out=String::new(); let mut i=0;
  while let Some(pos)=tl[i..].find(&vl){
   let start=i+pos; let end=start+vl.len();
   let before_ok=start==0||!tl.as_bytes()[start-1].is_ascii_alphabetic();
   let after_ok=end>=tl.len()||!tl.as_bytes()[end].is_ascii_alphabetic();
   out.push_str(&text[i..start]);
   if before_ok&&after_ok{out.push_str(dst);}else{out.push_str(&text[start..end]);}
   i=end;
  }
  out.push_str(&text[i..]); out
 }else{
  text.replace(variant,dst)
 }
}
fn apply_glossary(zh:&str,glossary_text:&str)->String{
 if zh.is_empty()||glossary_text.trim().is_empty(){return zh.to_string();}
 let mut out=zh.to_string();
 for (vars,dst) in parse_glossary(glossary_text){
  let mut vars=vars; vars.sort_by_key(|v|std::cmp::Reverse(v.chars().count()));
  for v in &vars{out=replace_variant(&out,v,&dst);}
 }
 out
}
// Audio preprocessing before ASR (2026-12-19): highpass rumble,
// FFT denoise, dynamic loudness normalisation. Runs only on the ASR
// wav extraction (CPU, ~10s segment), never on the VAAPI encode chain,
// so it adds no playback latency beyond the existing ASR stage.
// Tuned 2026-12-19 on real+controlled segments: stronger denoise
// (nf=-25) erased quiet speech and dynaudnorm p=0.9 clipped segment
// starts; nf=-40 + p=0.7 kept quiet speech, fixed noisy words, and
// turned music hallucination into a discardable fragment.
const AUDIO_PRE_FILTER:&str="highpass=f=80,afftdn=nf=-40,dynaudnorm=f=200:g=15:p=0.7:m=5";
fn audio_extract_args(raw:&str,wav:&str,pre:bool)->Vec<String>{
 let mut a:Vec<String>=vec!["-y".into(),"-i".into(),raw.into(),"-vn".into()];
 if pre{a.push("-af".into());a.push(AUDIO_PRE_FILTER.into());}
 a.extend(["-ar".into(),"16000".into(),"-ac".into(),"1".into(),wav.into()]);
 a}
fn translate_chain(g:&G,ch:&Channel,text:&str,sl:&str,ctx:&str)->(String,bool){
 if ch.tmode=="local"{
  // local dictionary: no context (word substitution has no use for it)
  return if ch.lang=="yue"{(yue_to_mandarin(text),false)}else{(text.to_string(),true)};
 }
 let send_text=build_send_text(ctx,text);
 let (azure_key,azure_region,tencent_id,tencent_key,volc_ak,volc_sk,niu_key,
      aliyun_id,aliyun_secret,huawei_ak,huawei_sk,huawei_project,huawei_region,
      caiyun_token,mymemory_email,deepl_key,engine_order,engine_off)={
  let s=g.lock().unwrap();
  (s.azure_key.clone(),s.azure_region.clone(),s.tencent_id.clone(),s.tencent_key.clone(),s.volc_ak.clone(),s.volc_sk.clone(),s.niu_key.clone(),
   s.aliyun_id.clone(),s.aliyun_secret.clone(),s.huawei_ak.clone(),s.huawei_sk.clone(),s.huawei_project.clone(),s.huawei_region.clone(),
   s.caiyun_token.clone(),s.mymemory_email.clone(),s.deepl_key.clone(),s.engine_order.clone(),s.engine_off.clone())};
 let configured=|svc:&str|match svc{
  "google"|"mymemory"=>true, // no key needed (mymemory email only raises quota)
  "azure"=>!azure_key.is_empty(),
  "tencent"=>!tencent_id.is_empty()&&!tencent_key.is_empty(),
  "volc"=>!volc_ak.is_empty()&&!volc_sk.is_empty(),
  "niu"=>!niu_key.is_empty(),
  "aliyun"=>!aliyun_id.is_empty()&&!aliyun_secret.is_empty(),
  "huawei"=>!huawei_ak.is_empty()&&!huawei_sk.is_empty()&&!huawei_project.is_empty(),
  "caiyun"=>!caiyun_token.is_empty(),
  "deepl"=>!deepl_key.is_empty(),
  _=>false};
 let yue=ch.lang=="yue"||sl=="yue";
 // all engines switched off: show original text (2026-12-19)
 if engine_order.iter().all(|x|engine_off.contains(x)){return (text.to_string(),true);}
 let order=chain_order_cfg(&ch.tmode,yue,&engine_order,&engine_off);
 let primary=order.first().cloned().unwrap_or_default();
 for svc in &order{
  let svc=svc.as_str();
  if !configured(svc){continue;}
  // cache key includes platform + context (2026-12-17)
  let cache_key=format!("{}|{}|ctx:{}|{}",svc,sl,ctx,text);
  if let Some(hit)=cache_get(&cache_key){
   log(g,format!("[{}] 翻译缓存命中（{}）",ch.name,svc_label(svc)));
   return (hit,false);
  }
  // Each attempt returns (translation, billed source chars, effective
  // context actually sent). DeepL takes context via its native
  // parameter (not billed); MyMemory may drop context over 500 bytes.
  let (r,billed,eff_ctx):(Option<String>,u64,String)=match svc{
   "deepl"=>(deepl_translate(text,ctx,sl,&deepl_key),text.chars().count() as u64,String::new()),
   "mymemory"=>{let (send,used_ctx)=mymemory_fit(ctx,text);
     let n=send.chars().count() as u64;
     (mymemory_translate(&send,sl,&mymemory_email),n,used_ctx)}
   _=>{
     let r=match svc{
      "google"=>google_translate(g,&send_text,sl),
      "azure"=>azure_translate(&send_text,sl,&azure_key,&azure_region),
      "tencent"=>tencent_translate(&send_text,sl,&tencent_id,&tencent_key),
      "volc"=>volc_translate(&send_text,sl,&volc_ak,&volc_sk),
      "niu"=>niu_translate(&send_text,sl,&niu_key),
      "aliyun"=>aliyun_translate(&send_text,sl,&aliyun_id,&aliyun_secret),
      "huawei"=>huawei_translate(&send_text,sl,&huawei_ak,&huawei_sk,&huawei_project,&huawei_region),
      "caiyun"=>caiyun_translate(&send_text,sl,&caiyun_token),
      _=>None,
     };
     (r,send_text.chars().count() as u64,ctx.to_string())}
  };
  if matches!(&r,Some(zh) if !zh.trim().is_empty()){
   if let Some((limit,period))=svc_quota(svc,!mymemory_email.is_empty()){
    let (month_total,day_total,total)=usage_add(svc,billed);
    let used=match period{"今日"=>day_total,"累计"=>total,_=>month_total};
    let pct=used as f64*100.0/limit as f64;
    let before=(used-billed) as f64*100.0/limit as f64;
    for th in [80.0,95.0,100.0]{
     if before<th&&pct>=th{
      log(g,format!("[额度] {}{}已用 {} / {} 字符（{:.1}%）{}",svc_label(svc),period,fmt_num(used),fmt_num(limit),pct,
       if th>=100.0{"，免费额度已用完，超出开始计费"}else{"，接近免费额度上限"}));
     }}}
   else if svc=="tencent"{usage_add(svc,billed);}
  }
  match r{
   Some(zh) if !zh.trim().is_empty()&&zh.trim()!=send_text.trim()&&zh.trim()!=text.trim()=>{
    if svc!=primary.as_str(){log(g,format!("[{}] {}翻译失败，已切换{}成功",ch.name,svc_label(&primary),svc_label(svc)));}
    match extract_current(&zh,&eff_ctx){
     Some(cur)=>{
      cache_put(cache_key,cur.clone());
      return (cur,false);
     }
     None=>{
      // service merged context+current into one line: retranslate the
      // current sentence alone rather than showing a shifted subtitle
      log(g,format!("[{}] 上下文译文未分行，回退只译当前句",ch.name));
      return translate_chain(g,ch,text,sl,"");
     }
    }
   }
   _=>{log(g,format!("[{}] {}翻译失败，尝试下一个",ch.name,svc_label(svc)));}
  }
 }
 if yue{return (yue_to_mandarin(text),false);}
 log(g,format!("[{}] 所有翻译服务失败，字幕显示原文",ch.name));
 (text.to_string(),true)}

fn sha256_hex(data:&[u8])->String{use sha2::{Sha256,Digest};format!("{:x}",Sha256::digest(data))}
fn hmac(key:&[u8],data:&str)->Vec<u8>{use hmac::{Hmac,Mac};let mut m=Hmac::<sha2::Sha256>::new_from_slice(key).unwrap();m.update(data.as_bytes());m.finalize().into_bytes().to_vec()}

fn tencent_translate(text:&str,src:&str,id:&str,key:&str)->Option<String>{
 if id.is_empty()||key.is_empty(){return None;}
 let ts=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
 let date=chrono_date(ts);
 let payload=serde_json::json!({"SourceText":text,"Source":src,"Target":"zh","ProjectId":0}).to_string();
 let canon=format!("POST\n/\n\ncontent-type:application/json; charset=utf-8\nhost:tmt.tencentcloudapi.com\n\ncontent-type;host\n{}",sha256_hex(payload.as_bytes()));
 let scope=format!("{}/tmt/tc3_request",date);
 let to_sign=format!("TC3-HMAC-SHA256\n{}\n{}\n{}",ts,scope,sha256_hex(canon.as_bytes()));
 let k1=hmac(format!("TC3{}",key).as_bytes(),&date);
 let k2=hmac(&k1,"tmt"); let k3=hmac(&k2,"tc3_request");
 let sig=hmac(&k3,&to_sign).iter().map(|b|format!("{:02x}",b)).collect::<String>();
 let auth=format!("TC3-HMAC-SHA256 Credential={}/{}, SignedHeaders=content-type;host, Signature={}",id,scope,sig);
 let turl=std::env::var("TENCENT_TRANSLATE_URL").unwrap_or("https://tmt.tencentcloudapi.com".into());
 let resp=agent().post(&turl).set("Authorization",&auth)
  .set("Content-Type","application/json; charset=utf-8").set("Host","tmt.tencentcloudapi.com")
  .set("X-TC-Action","TextTranslate").set("X-TC-Version","2018-03-21").set("X-TC-Region","ap-guangzhou")
  .set("X-TC-Timestamp",&ts.to_string()).timeout(std::time::Duration::from_secs(4)).send_string(&payload).ok()?;
 let v=resp.into_json::<serde_json::Value>().ok()?;
 v["Response"]["TargetText"].as_str().map(|s|s.to_string())
}
fn chrono_date(ts:u64)->String{
 let days=(ts/86400) as i64; let (mut y,mut m,mut d)=(1970i64,1i64,1i64); let mut rem=days;
 loop{let leap=(y%4==0&&y%100!=0)||y%400==0;let dy=if leap{366}else{365};if rem<dy{break;}rem-=dy;y+=1;}
 let md=[31,if (y%4==0&&y%100!=0)||y%400==0{29}else{28},31,30,31,30,31,31,30,31,30,31];
 for i in 0..12{if rem<md[i]{m=i as i64+1;d=rem+1;break;}rem-=md[i];}
 format!("{:04}-{:02}-{:02}",y,m,d)
}
fn azure_translate(text:&str,src:&str,key:&str,region:&str)->Option<String>{
 if key.is_empty(){return None;}
 let from=if src=="yue"{"yue"}else{src};
 let base=std::env::var("AZURE_TRANSLATE_URL").unwrap_or("https://api.cognitive.microsofttranslator.com/translate".into());
 let url=if from=="auto"{format!("{}?api-version=3.0&to=zh-Hans",base)}else{format!("{}?api-version=3.0&from={}&to=zh-Hans",base,from)};
 let body=serde_json::json!([{"Text":text}]).to_string();
 let resp=agent().post(&url).set("Ocp-Apim-Subscription-Key",&key).set("Ocp-Apim-Subscription-Region",&region)
  .set("Content-Type","application/json").timeout(std::time::Duration::from_secs(4)).send_string(&body).ok()?;
 let v=resp.into_json::<serde_json::Value>().ok()?;
 v[0]["translations"][0]["text"].as_str().map(|s|s.to_string())
}
fn clean(s:&str,n:u32)->String{s.chars().filter(|c|!c.is_ascii_alphabetic()).collect::<String>().trim().chars().take(n as usize).collect()}


fn local_translate(text:&str)->Option<String>{
 use std::io::{BufRead,BufReader,Write};
 static MT: std::sync::Mutex<Option<(std::process::Child,std::process::ChildStdin,BufReader<std::process::ChildStdout>)>> = std::sync::Mutex::new(None);
 let mut guard=MT.lock().unwrap();
 if guard.is_none(){
   let mut child=std::process::Command::new("python3").arg(format!("{}/localmt.py",app_dir()))
     .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().ok()?;
   let stdin=child.stdin.take()?; let stdout=BufReader::new(child.stdout.take()?);
   *guard=Some((child,stdin,stdout));
 }
 let result=(||->Option<String>{
  let (_,stdin,stdout)=guard.as_mut()?;
  writeln!(stdin,"{}",text.replace("\n"," ")).ok()?;
  let mut line=String::new(); stdout.read_line(&mut line).ok()?;
  let out=line.trim().to_string(); if out.is_empty(){None}else{Some(out)}})();
 if result.is_none(){
  if let Some((mut child,_,_))=guard.take(){child.kill().ok();child.wait().ok();}
 }
 result
}

fn niu_translate(text:&str,src:&str,key:&str)->Option<String>{
 let from=if src=="yue"{"yue"}else{src};
 let resp=agent().post("https://api.niutrans.com/NiuTransServer/translation").timeout(std::time::Duration::from_secs(4))
  .send_form(&[("from",from),("to","zh"),("apikey",key),("src_text",text)]).ok()?;
 let v:serde_json::Value=resp.into_json().ok()?;
 v["tgt_text"].as_str().map(|x|x.to_string()).filter(|x|!x.is_empty())
}
fn volc_translate(text:&str,src:&str,ak:&str,sk:&str)->Option<String>{
 use sha2::{Sha256,Digest}; use hmac::{Hmac,Mac};
 let body=if src=="auto"||src=="yue"{serde_json::json!({"TargetLanguage":"zh","TextList":[text]})}
  else{serde_json::json!({"SourceLanguage":src,"TargetLanguage":"zh","TextList":[text]})}.to_string();
 let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
 let date=chrono_date(now).replace("-","");
 let xdate=format!("{}T{:02}{:02}{:02}Z",date,(now/3600)%24,(now/60)%60,now%60);
 let payload_hash=format!("{:x}",Sha256::digest(body.as_bytes()));
 let canon=format!("POST\n/\nAction=TranslateText&Version=2020-06-01\ncontent-type:application/json\nhost:translate.volcengineapi.com\nx-content-sha256:{}\nx-date:{}\n\ncontent-type;host;x-content-sha256;x-date\n{}",payload_hash,xdate,payload_hash);
 let scope=format!("{}/cn-north-1/translate/request",date);
 let sts=format!("HMAC-SHA256\n{}\n{}\n{:x}",xdate,scope,Sha256::digest(canon.as_bytes()));
 let hm=|k:&[u8],m:&str|{let mut h=Hmac::<Sha256>::new_from_slice(k).unwrap();h.update(m.as_bytes());h.finalize().into_bytes().to_vec()};
 let k1=hm(sk.as_bytes(),&date); let k2=hm(&k1,"cn-north-1"); let k3=hm(&k2,"translate"); let k4=hm(&k3,"request");
 let sig=hm(&k4,&sts).iter().map(|b|format!("{:02x}",b)).collect::<String>();
 let auth=format!("HMAC-SHA256 Credential={}/{}, SignedHeaders=content-type;host;x-content-sha256;x-date, Signature={}",ak,scope,sig);
 let vurl=std::env::var("VOLC_TRANSLATE_URL").unwrap_or("https://translate.volcengineapi.com/?Action=TranslateText&Version=2020-06-01".into());
 let resp=agent().post(&vurl)
  .set("Content-Type","application/json").set("X-Date",&xdate).set("X-Content-Sha256",&payload_hash)
  .set("Authorization",&auth).timeout(std::time::Duration::from_secs(4)).send_string(&body).ok()?;
 let v:serde_json::Value=resp.into_json().ok()?;
 v["TranslationList"][0]["Translation"].as_str().map(|x|x.to_string()).filter(|x|!x.is_empty())
}

// ---- Aliyun machine translation (TranslateGeneral, RPC HMAC-SHA1) ----
// Official: mt.cn-hangzhou.aliyuncs.com, Version 2018-10-12,
// SourceLanguage/TargetLanguage/SourceText/FormatType/Scene.
// Cantonese yue -> zh is supported (only counterpart is Simplified
// Chinese). Free 1,000,000 chars/month, overage billed.
fn sha1(data:&[u8])->[u8;20]{
 let mut h:[u32;5]=[0x67452301,0xEFCDAB89,0x98BADCFE,0x10325476,0xC3D2E1F0];
 let bit_len=(data.len() as u64)*8;
 let mut msg=data.to_vec();msg.push(0x80);
 while msg.len()%64!=56{msg.push(0);}
 msg.extend_from_slice(&bit_len.to_be_bytes());
 for chunk in msg.chunks(64){
  let mut w=[0u32;80];
  for i in 0..16{w[i]=u32::from_be_bytes([chunk[i*4],chunk[i*4+1],chunk[i*4+2],chunk[i*4+3]]);}
  for i in 16..80{w[i]=(w[i-3]^w[i-8]^w[i-14]^w[i-16]).rotate_left(1);}
  let (mut a,mut b,mut c,mut d,mut e)=(h[0],h[1],h[2],h[3],h[4]);
  for i in 0..80{
   let (f,k)=match i{0..=19=>((b&c)|((!b)&d),0x5A827999u32),20..=39=>(b^c^d,0x6ED9EBA1),40..=59=>((b&c)|(b&d)|(c&d),0x8F1BBCDC),_=>(b^c^d,0xCA62C1D6)};
   let tmp=a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(w[i]);
   e=d;d=c;c=b.rotate_left(30);b=a;a=tmp;
  }
  h[0]=h[0].wrapping_add(a);h[1]=h[1].wrapping_add(b);h[2]=h[2].wrapping_add(c);h[3]=h[3].wrapping_add(d);h[4]=h[4].wrapping_add(e);
 }
 let mut out=[0u8;20];
 for i in 0..5{out[i*4..i*4+4].copy_from_slice(&h[i].to_be_bytes());}
 out}
fn hmac_sha1(key:&[u8],data:&[u8])->[u8;20]{
 let mut k=if key.len()>64{sha1(key).to_vec()}else{key.to_vec()};
 k.resize(64,0);
 let ipad:Vec<u8>=k.iter().map(|b|b^0x36).collect();
 let opad:Vec<u8>=k.iter().map(|b|b^0x5c).collect();
 let mut inner=ipad;inner.extend_from_slice(data);
 let mut outer=opad;outer.extend_from_slice(&sha1(&inner));
 sha1(&outer)}
fn base64_encode(data:&[u8])->String{
 const T:&[u8]=b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
 let mut out=String::new();
 for c in data.chunks(3){
  let n=((c[0] as u32)<<16)|((*c.get(1).unwrap_or(&0) as u32)<<8)|(*c.get(2).unwrap_or(&0) as u32);
  out.push(T[(n>>18)as usize&63]as char);out.push(T[(n>>12)as usize&63]as char);
  out.push(if c.len()>1{T[(n>>6)as usize&63]as char}else{'='});
  out.push(if c.len()>2{T[n as usize&63]as char}else{'='});
 }
 out}
// Aliyun percent-encode: unreserved A-Za-z0-9-_.~ kept, rest %XX
// (space %20, * %2A, ~ stays ~) per RFC3986 as in official examples.
fn aliyun_percent_encode(s:&str)->String{urlencoding(s)}
fn aliyun_signature(method:&str,params:&[(String,String)],secret:&str)->String{
 let mut sorted=params.to_vec();sorted.sort();
 let canon=sorted.iter().map(|(k,v)|format!("{}={}",aliyun_percent_encode(k),aliyun_percent_encode(v))).collect::<Vec<_>>().join("&");
 let to_sign=format!("{}&{}&{}",method,aliyun_percent_encode("/"),aliyun_percent_encode(&canon));
 base64_encode(&hmac_sha1(format!("{}&",secret).as_bytes(),to_sign.as_bytes()))}
fn utc_timestamp(ts:u64)->String{
 format!("{}T{:02}:{:02}:{:02}Z",chrono_date(ts),(ts/3600)%24,(ts/60)%60,ts%60)}
fn aliyun_translate(text:&str,src:&str,id:&str,secret:&str)->Option<String>{
 if id.is_empty()||secret.is_empty(){return None;}
 let ts=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
 let nonce=format!("{}-{}",ts,now_id());
 let mut params:Vec<(String,String)>=vec![
  ("AccessKeyId".into(),id.into()),("Action".into(),"TranslateGeneral".into()),
  ("Format".into(),"JSON".into()),("FormatType".into(),"text".into()),
  ("Scene".into(),"general".into()),("SignatureMethod".into(),"HMAC-SHA1".into()),
  ("SignatureNonce".into(),nonce),("SignatureVersion".into(),"1.0".into()),
  ("SourceLanguage".into(),src.into()),("SourceText".into(),text.into()),
  ("TargetLanguage".into(),"zh".into()),("Timestamp".into(),utc_timestamp(ts)),
  ("Version".into(),"2018-10-12".into())];
 let sig=aliyun_signature("POST",&params,secret);
 params.push(("Signature".into(),sig));
 let body=params.iter().map(|(k,v)|format!("{}={}",aliyun_percent_encode(k),aliyun_percent_encode(v))).collect::<Vec<_>>().join("&");
 let base=std::env::var("ALIYUN_TRANSLATE_URL").unwrap_or("https://mt.cn-hangzhou.aliyuncs.com".into());
 let resp=agent().post(&base).set("Content-Type","application/x-www-form-urlencoded")
  .timeout(std::time::Duration::from_secs(4)).send_string(&body).ok()?;
 let v=resp.into_json::<serde_json::Value>().ok()?;
 if v["Code"].as_str()!=Some("200"){return None;}
 v["Data"]["Translated"].as_str().map(|s|s.to_string()).filter(|s|!s.is_empty())
}
// ---- Huawei Cloud machine translation (NLP, SDK-HMAC-SHA256) ----
// Official: POST https://nlp-ext.{region}.myhuaweicloud.com/v1/
// {project_id}/machine-translation/text-translation, body
// {text,from,to,scene}. Language list now only en/zh (others marked
// retiring; no Cantonese). NOTE: Huawei announced the NLP service
// shutdown for 2025-12-30; kept as an optional slot as requested.
fn huawei_authorization(ak:&str,sk:&str,method:&str,uri:&str,host:&str,body:&str,x_sdk_date:&str)->String{
 let canon_uri=if uri.ends_with('/'){uri.to_string()}else{format!("{}/",uri)};
 let canon_headers=format!("content-type:application/json\nhost:{}\nx-sdk-date:{}\n",host,x_sdk_date);
 let signed="content-type;host;x-sdk-date";
 let canon=format!("{}\n{}\n\n{}\n{}\n{}",method,canon_uri,canon_headers,signed,sha256_hex(body.as_bytes()));
 let to_sign=format!("SDK-HMAC-SHA256\n{}\n{}",x_sdk_date,sha256_hex(canon.as_bytes()));
 let sig=hmac(sk.as_bytes(),&to_sign).iter().map(|b|format!("{:02x}",b)).collect::<String>();
 format!("SDK-HMAC-SHA256 Access={}, SignedHeaders={}, Signature={}",ak,signed,sig)}
fn huawei_translate(text:&str,src:&str,ak:&str,sk:&str,project:&str,region:&str)->Option<String>{
 if ak.is_empty()||sk.is_empty()||project.is_empty()||src=="yue"{return None;}
 let from=if src=="auto"{"auto"}else{src};
 let body=serde_json::json!({"text":text,"from":from,"to":"zh","scene":"common"}).to_string();
 let uri=format!("/v1/{}/machine-translation/text-translation",project);
 let base=std::env::var("HUAWEI_TRANSLATE_URL").unwrap_or_else(|_|format!("https://nlp-ext.{}.myhuaweicloud.com",region));
 let host=base.split("://").nth(1).unwrap_or("").split('/').next().unwrap_or("").to_string();
 let ts=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
 let xdate=format!("{}T{:02}{:02}{:02}Z",chrono_date(ts).replace("-",""),(ts/3600)%24,(ts/60)%60,ts%60);
 let auth=huawei_authorization(ak,sk,"POST",&uri,&host,&body,&xdate);
 let resp=agent().post(&format!("{}{}",base,uri))
  .set("Content-Type","application/json").set("X-Sdk-Date",&xdate).set("Authorization",&auth)
  .timeout(std::time::Duration::from_secs(4)).send_string(&body).ok()?;
 let v=resp.into_json::<serde_json::Value>().ok()?;
 v["translated_text"].as_str().map(|s|s.to_string()).filter(|s|!s.is_empty())
}
// ---- Caiyun Xiaoyi (LingoCloud) ----
// Official: POST api.interpreter.caiyunai.com/v1/translator,
// X-Authorization: token <TOKEN>, body {source,trans_type,media}.
// Directions only zh/en/ja (en2zh, ja2zh); no Cantonese.
fn caiyun_trans_type(src:&str)->Option<&'static str>{
 match src{"en"=>Some("en2zh"),"ja"=>Some("ja2zh"),_=>None}}
fn caiyun_translate(text:&str,src:&str,token:&str)->Option<String>{
 if token.is_empty(){return None;}
 let trans_type=caiyun_trans_type(src)?;
 let body=serde_json::json!({"source":text,"trans_type":trans_type,"media":"text","request_id":"nbc-translate"}).to_string();
 let base=std::env::var("CAIYUN_TRANSLATE_URL").unwrap_or("https://api.interpreter.caiyunai.com/v1/translator".into());
 let resp=agent().post(&base).set("Content-Type","application/json")
  .set("X-Authorization",&format!("token {}",token))
  .timeout(std::time::Duration::from_secs(4)).send_string(&body).ok()?;
 let v=resp.into_json::<serde_json::Value>().ok()?;
 match &v["target"]{
  serde_json::Value::String(t)=>Some(t.clone()).filter(|s|!s.is_empty()),
  serde_json::Value::Array(a)=>a.first().and_then(|x|x.as_str()).map(|s|s.to_string()).filter(|s|!s.is_empty()),
  _=>None}
}
// ---- MyMemory ----
// Official: GET api.mymemory.translated.net/get?q=&langpair=en|zh-CN
// [&de=email]. q max 500 bytes. 5,000 chars/day anonymous by IP,
// 50,000/day with a valid email in de. No Cantonese pair.
fn mymemory_fit(ctx:&str,text:&str)->(String,String){
 let full=build_send_text(ctx,text);
 if full.len()<=500{return (full,ctx.to_string());}
 if text.len()<=500{return (text.to_string(),String::new());}
 // current sentence alone over 500 bytes: truncate on a char boundary
 let mut cut=500;while !text.is_char_boundary(cut){cut-=1;}
 (text[..cut].to_string(),String::new())}
fn mymemory_translate(text:&str,src:&str,email:&str)->Option<String>{
 if src=="yue"||src=="auto"{return None;}
 let base=std::env::var("MYMEMORY_TRANSLATE_URL").unwrap_or("https://api.mymemory.translated.net/get".into());
 let mut url=format!("{}?q={}&langpair={}%7Czh-CN",base,urlencoding(text),src);
 if !email.is_empty(){url.push_str(&format!("&de={}",urlencoding(email)));}
 let resp=agent().get(&url).timeout(std::time::Duration::from_secs(4)).call().ok()?;
 let v=resp.into_json::<serde_json::Value>().ok()?;
 let status=v["responseStatus"].as_i64().unwrap_or(0);
 if status!=200{return None;}
 let out=v["responseData"]["translatedText"].as_str()?.to_string();
 // quota/refusal notices come back as translatedText with status 200
 let up=out.to_uppercase();
 if out.is_empty()||up.contains("QUERY LENGTH LIMIT")||up.contains("INVALID")||up.contains("PLEASE SELECT"){return None;}
 Some(out)
}
// ---- DeepL ----
// Official: POST /v2/translate, Authorization: DeepL-Auth-Key <key>.
// Keys ending :fx use api-free.deepl.com, others api.deepl.com.
// context parameter guides translation, is not translated and not
// billed. YUE source supported (quality_optimized/default model).
fn deepl_endpoint(key:&str)->&'static str{
 if key.ends_with(":fx"){"https://api-free.deepl.com/v2/translate"}else{"https://api.deepl.com/v2/translate"}}
fn deepl_source_lang(src:&str)->Option<&'static str>{
 match src{"en"=>Some("EN"),"yue"=>Some("YUE"),"ja"=>Some("JA"),"ko"=>Some("KO"),
  "fr"=>Some("FR"),"de"=>Some("DE"),"es"=>Some("ES"),_=>None}}
fn deepl_translate(text:&str,ctx:&str,src:&str,key:&str)->Option<String>{
 if key.is_empty(){return None;}
 let mut body=serde_json::json!({"text":[text],"target_lang":"ZH-HANS"});
 if let Some(sl)=deepl_source_lang(src){body["source_lang"]=serde_json::json!(sl);}
 if !ctx.trim().is_empty(){body["context"]=serde_json::json!(ctx.trim());}
 let base=std::env::var("DEEPL_TRANSLATE_URL").unwrap_or_else(|_|deepl_endpoint(key).to_string());
 let resp=agent().post(&base).set("Authorization",&format!("DeepL-Auth-Key {}",key))
  .set("Content-Type","application/json").timeout(std::time::Duration::from_secs(4))
  .send_string(&body.to_string()).ok()?;
 let v=resp.into_json::<serde_json::Value>().ok()?;
 v["translations"][0]["text"].as_str().map(|s|s.to_string()).filter(|s|!s.is_empty())
}
fn yue_to_mandarin(s:&str)->String{
 let pairs=[("佢哋","他们"),("我哋","我们"),("你哋","你们"),("点解","为什么"),("点样","怎样"),("边度","哪里"),("几时","什么时候"),("而家","现在"),("听日","明天"),("琴日","昨天"),("真系","真的"),("唔系","不是"),("唔好","不要"),("冇","没有"),("仲","还"),("佢","他"),("唔","不"),("咁","这么"),("嘅","的"),("喺","在"),("俾","给"),("睇","看"),("讲","说"),("食","吃"),("饮","喝"),("返","回"),("嚟","来"),("咗","了"),("啲","些"),("乜","什么"),("系","是"),("嘈","吵"),("鸣","鸣"),("声","声"),("听","听"),("钟意","喜欢"),("知","知道"),("识","会"),("谂","想"),("攞","拿"),("畀","给"),("咩","什么"),("嗰","那"),("呢","这"),("个","个"),("啦","了"),("喇","了"),("㗎","的"),("吓","一下"),("先","先"),("至","才"),("晒","完"),("埋","也"),("添","还"),("咋","而已"),("啫","而已"),("㖞","呢"),("咁样","这样"),("噉","这样"),("边个","谁"),("边","哪"),("几多","多少"),("点","怎么"),("做乜","干什么"),("做咩","干什么"),("唔该","谢谢"),("多谢","谢谢"),("早晨","早上好"),("夜晚","晚上"),("晏昼","下午"),("朝早","早上"),("寻日","昨天"),("上昼","上午"),("下昼","下午"),("屋企","家里"),("返工","上班"),("放工","下班"),("返学","上学"),("细路","小孩"),("老豆","爸爸"),("老母","妈妈"),("阿妈","妈妈"),("阿爸","爸爸"),("靓","漂亮"),("衰","坏"),("劲","厉害"),("正","好"),("掂","行"),("得","可以"),("唔得","不行"),("好唔好","好不好"),("系唔系","是不是"),("有冇","有没有"),("去边","去哪"),("嚟自","来自")];
 let mut out=s.to_string();
 for (a,b) in pairs{out=out.replace(a,b);}
 out}

fn is_cjk(s:&str)->bool{s.chars().filter(|c|('\u{4e00}'..='\u{9fff}').contains(c)).count()>s.chars().count()/3}

fn resolve_url(base:&str,rel:&str)->String{
 if rel.starts_with("http://")||rel.starts_with("https://"){return rel.to_string();}
 if let Some(i)=base.find("://"){
   let rest=&base[i+3..];
   if rel.starts_with("//"){return format!("{}:{}", &base[..i], rel);}
   if rel.starts_with('/'){let host=rest.split('/').next().unwrap_or("");return format!("{}://{}{}",&base[..i],host,rel);}
 }
 let dir=match base.rfind('/'){Some(i)=>&base[..i+1],None=>base};
 format!("{}{}",dir,rel)
}
fn fetch_text(url:&str)->Option<String>{
 agent().get(url).set("User-Agent","Mozilla/5.0").timeout(std::time::Duration::from_secs(8)).call().ok()?.into_string().ok()
}

// Source variant selection: when the source master playlist offers several
// renditions, pull the one CLOSEST to the chosen output resolution
// (540 out -> 576 rendition; 720 out with only 576/1080 -> 576,
// diff 144 < 360, output at 576 without upscaling; exact 720 -> 720).
// Equidistant heights -> higher rendition (quality first); same height
// -> lowest bandwidth (cheaper pull). No RESOLUTION anywhere ->
// approximate by BANDWIDTH (target ~6 bit/px: 540->1.75M, 720->3.1M),
// closest bandwidth, equidistant -> higher. Audio-only variants
// (CODECS present but no video codec) are ignored.
#[derive(Clone,Debug,PartialEq)]
struct Variant{url:String,w:u32,h:u32,bw:u64}
fn parse_variants(pl:&str,base:&str)->Vec<Variant>{
 let mut out=vec![];
 let lines:Vec<&str>=pl.lines().collect();
 for i in 0..lines.len(){
  let line=lines[i].trim();
  if !line.starts_with("#EXT-X-STREAM-INF"){continue;}
  if i+1>=lines.len()||lines[i+1].trim().starts_with('#')||lines[i+1].trim().is_empty(){continue;}
  if let Some(c)=line.split("CODECS=").nth(1){
   let codecs=c.trim_start_matches('"').split('"').next().unwrap_or("");
   let has_video=["avc1","hvc1","hev1","vp09","vp9","av01","mp4v"].iter().any(|v|codecs.contains(v));
   if !codecs.is_empty()&&!has_video{continue;}
  }
  let bw=line.split("BANDWIDTH=").nth(1).and_then(|v|v.split(',').next()).and_then(|v|v.trim().parse::<u64>().ok()).unwrap_or(0);
  let (mut w,mut h)=(0u32,0u32);
  if let Some(r)=line.split("RESOLUTION=").nth(1){
   let r=r.split(',').next().unwrap_or("");
   if let Some((a,b))=r.split_once('x'){w=a.trim().parse().unwrap_or(0);h=b.trim().parse().unwrap_or(0);}
  }
  out.push(Variant{url:resolve_url(base,lines[i+1].trim()),w,h,bw});
 }
 out
}
fn pick_variant(vars:&[Variant],target_h:u32)->Option<Variant>{
 if vars.is_empty(){return None;}
 if vars.len()==1{return Some(vars[0].clone());}
 let with_h:Vec<&Variant>=vars.iter().filter(|v|v.h>0).collect();
 if !with_h.is_empty(){
  // closest height to target; equidistant -> higher; same height -> lowest bw
  let mut all=with_h.clone();
  all.sort_by(|a,b|a.h.abs_diff(target_h).cmp(&b.h.abs_diff(target_h))
   .then(b.h.cmp(&a.h)).then(a.bw.cmp(&b.bw)));
  return Some(all[0].clone());
 }
 // No RESOLUTION info: closest bandwidth to target; equidistant -> higher.
 let target_bw=(target_h as u64)*(target_h as u64)*6;
 let mut all:Vec<&Variant>=vars.iter().collect();
 all.sort_by(|a,b|a.bw.abs_diff(target_bw).cmp(&b.bw.abs_diff(target_bw))
  .then(b.bw.cmp(&a.bw)));
 Some(all[0].clone())
}

// ---- Subscription tokens ----
// Multiple named tokens with expiry (1/7/30/90 days or never). Only the
// SHA-256 hash is stored (sha2 already a dependency for admin password);
// plaintext shown once at creation. Master switch defaults OFF so existing
// subscription links keep working until the user enables it.
fn gen_token()->String{
 let mut buf=[0u8;24];
 if let Ok(mut f)=std::fs::File::open("/dev/urandom"){use std::io::Read as _;let _=f.read_exact(&mut buf);}
 buf.iter().map(|b|format!("{:02x}",b)).collect()
}
fn ct_eq(a:&str,b:&str)->bool{
 let (a,b)=(a.as_bytes(),b.as_bytes());
 if a.len()!=b.len(){return false;}
 let mut d=0u8;for i in 0..a.len(){d|=a[i]^b[i];}d==0
}
fn clamp_fontsize(v:u32)->u32{v.clamp(20,150)}
fn token_valid(tokens:&[SubToken],plain:&str,now:u64)->bool{
 if plain.is_empty(){return false;}
 let h=sha256_hex(plain.as_bytes());
 tokens.iter().any(|t|t.enabled&&ct_eq(&t.hash,&h)&&(t.expires==0||now<t.expires))
}
fn now_secs()->u64{SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_secs()).unwrap_or(0)}

// ---- Unified auto resolution (all channels, same rule) ----
// res=0 means auto: start at the rendition closest to 720p, then follow
// measured segment-download throughput (EWMA). Downgrade when measured
// speed < current bitrate*1.1 or a segment takes longer to download than
// its duration; upgrade only when speed > next bitrate*1.5 for 3 straight
// segments; switches at least 30s apart. Pure decision fn for tests.
#[derive(PartialEq,Debug,Clone,Copy)]
enum AutoAction{Stay,Up,Down}
fn auto_decide(cur_bw:u64,has_lower:bool,higher_bw:Option<u64>,ewma_bps:f64,dl_secs:f64,seg_dur:f64,up_streak:u32,since_switch_secs:f64)->(AutoAction,u32){
 if since_switch_secs<30.0{return (AutoAction::Stay,0);}
 if has_lower&&cur_bw>0&&(ewma_bps<(cur_bw as f64)*1.1||(seg_dur>0.0&&dl_secs>seg_dur)){
  return (AutoAction::Down,0);
 }
 if let Some(hb)=higher_bw{
  if hb>0&&ewma_bps>(hb as f64)*1.5{
   let streak=up_streak+1;
   if streak>=3{return (AutoAction::Up,0);}
   return (AutoAction::Stay,streak);
  }
 }
 (AutoAction::Stay,0)
}
fn ewma_update(prev:Option<f64>,sample:f64)->f64{
 match prev{None=>sample,Some(p)=>p*0.6+sample*0.4}
}
struct AutoCtx{vars:Vec<Variant>,cur:usize}
// Resolve a channel source to the rendition matching the output res.
// Non-master sources and fetch failures return the original URL (the
// ffmpeg capture fallback then handles it as before).
fn resolve_source(g:&G,ch:&Channel)->(String,Option<AutoCtx>){
 let target={let s=g.lock().unwrap();s.res};
 let auto=target==0;
 let pick_target=if auto{720}else{target};
 if let Some(pl)=fetch_text(&ch.src){
  if pl.contains("#EXT-X-STREAM-INF"){
   let mut vars=parse_variants(&pl,&ch.src);
   if let Some(v)=pick_variant(&vars,pick_target){
    let desc=if v.h>0{format!("{}x{}",v.w,v.h)}else{"无分辨率信息".to_string()};
    if auto{
     log(g,format!("[{}] 源站选档(自动): {} {:.2}Mbps（共{}档，按网速升降）",ch.name,desc,v.bw as f64/1e6,vars.len()));
     vars.sort_by_key(|x|x.bw);
     vars.dedup_by(|a,b|a.url==b.url);
     let cur=vars.iter().position(|x|x.url==v.url).unwrap_or(0);
     let url=vars[cur].url.clone();
     if vars.len()>1{return (url,Some(AutoCtx{vars,cur}));}
     return (url,None);
    }
    log(g,format!("[{}] 源站选档: {} {:.2}Mbps（共{}档，目标输出{}p）",ch.name,desc,v.bw as f64/1e6,vars.len(),target));
    return (v.url,None);
   }
  }
 }
 (ch.src.clone(),None)
}
// ---- Playlist tail parsing / poll cadence / live-edge jump ----
// DVR-style playlists hold ~1875 segments (2h window, 3.84s each):
// polling the whole list every 700ms and offering every segment kept
// the CDN busy, and a pipeline that fell behind never caught up --
// the old segments stay in the list for 2h, so the expiry gap-jump
// below never fired and playback chased stale segments forever.
// Fixes: parse only the tail, poll at half the target duration
// (2s floor), and jump to the live edge when badly behind. The jump
// only applies to large DVR lists (>32 segments): small lists
// (short ~20, very short ~6) keep their exact old behaviour and
// self-heal via gap_jump when segments expire.
const PLAYLIST_TAIL:usize=64;
const LIVE_JUMP_MIN_LIST:usize=33;
const LIVE_JUMP_MAX_LAG_SEGS:u64=6;
const LIVE_JUMP_MAX_LAG_SECS:f64=30.0;
#[derive(Debug,PartialEq)]
struct ParsedPlaylist{media_seq:u64,total:usize,target_dur:f64,avg_dur:f64,
 segs:Vec<(u64,String,f64)>,unsupported:bool}
// Parse a media playlist keeping only the last `tail` segments.
// Segment seqs stay exact: seq = media_seq + index in the full list,
// counted while scanning (resolving/offering 1875 URLs per poll was
// the waste; counting lines is not). total = full segment count.
fn parse_playlist_tail(pl:&str,base:&str,tail:usize)->ParsedPlaylist{
 let tail=tail.max(1);
 let mut media_seq:u64=0;let mut target_dur=0.0f64;let mut pending_dur=0.0f64;
 let mut unsupported=false;let mut total:usize=0;
 let mut kept:std::collections::VecDeque<(usize,String,f64)>=std::collections::VecDeque::new();
 for line in pl.lines(){
  let line=line.trim();
  if let Some(v)=line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:"){media_seq=v.trim().parse().unwrap_or(0);}
  else if let Some(v)=line.strip_prefix("#EXT-X-TARGETDURATION:"){target_dur=v.trim().parse().unwrap_or(0.0);}
  else if line.starts_with("#EXT-X-MAP")||line.starts_with("#EXT-X-KEY"){unsupported=true;}
  else if let Some(v)=line.strip_prefix("#EXTINF:"){pending_dur=v.split(',').next().and_then(|x|x.trim().parse().ok()).unwrap_or(0.0);}
  else if !line.is_empty()&&!line.starts_with('#'){
   kept.push_back((total,line.to_string(),pending_dur));
   if kept.len()>tail{kept.pop_front();}
   total+=1;
  }
 }
 let segs:Vec<(u64,String,f64)>=kept.into_iter()
  .map(|(i,u,d)|(media_seq+i as u64,resolve_url(base,&u),d)).collect();
 let durs:Vec<f64>=segs.iter().map(|x|x.2).filter(|d|*d>0.0).collect();
 let avg_dur=if durs.is_empty(){target_dur}else{durs.iter().sum::<f64>()/durs.len() as f64};
 ParsedPlaylist{media_seq,total,target_dur,avg_dur,segs,unsupported}
}
// Playlist reload cadence: half the target duration (HLS convention
// for an unchanged playlist), floored at 2s so a 3.84s-segment DVR
// source is no longer hammered every 700ms, capped at 5s so long-
// segment sources still notice new segments promptly.
fn poll_interval_ms(target_dur:f64,avg_dur:f64)->u64{
 let d=if target_dur>0.0{target_dur}else{avg_dur};
 if d<=0.0{return 2000;}
 ((d*500.0).round() as u64).clamp(2000,5000)
}
// Behind the live edge by >6 segments or >30s on a large DVR list?
// Jump to the second-to-last segment (same landing spot as cold
// start) and discard the backlog. Returns (target, skipped, lag_secs).
// lag = edge - deliver (newer segments after the delivery point);
// the >30s arm needs lag>2 so one long segment cannot trip it.
fn live_jump_target(deliver:u64,media_seq:u64,total:usize,avg_dur:f64)->Option<(u64,u64,f64)>{
 if total<LIVE_JUMP_MIN_LIST||total<2{return None;}
 let edge=media_seq+total as u64-1;
 if deliver>=edge{return None;}
 let lag=edge-deliver;
 let lag_secs=lag as f64*avg_dur.max(0.0);
 if lag>LIVE_JUMP_MAX_LAG_SEGS||(lag>2&&lag_secs>LIVE_JUMP_MAX_LAG_SECS){
  let target=edge-1;
  if target>deliver{return Some((target,target-deliver,lag_secs));}
 }
 None
}
// ---- Segment download: parallel Range parts vs single connection ----
// NAS->VPS style links can throttle a single TCP connection to ~1Mbps
// while parallel connections aggregate several times that. A 576p
// segment (2.34MB) needs ~20s single-connection but ~6s over 4 ranges.
fn valid_ts(buf:&[u8])->bool{
 buf.len()>10000&&buf[0]==0x47&&(buf.len()<=188||buf[188]==0x47)
}
// "bytes 0-0/2340000" -> Some(2340000); "*" total -> None.
fn parse_range_total(h:&str)->Option<u64>{
 h.rsplit('/').next()?.trim().parse::<u64>().ok().filter(|t|*t>0)
}
// Split [0,total) into n contiguous inclusive ranges.
fn range_parts(total:u64,n:u64)->Vec<(u64,u64)>{
 if total==0||n==0{return vec![];}
 let n=n.min(total);
 let chunk=(total+n-1)/n;
 let mut out=vec![];let mut start=0u64;
 while start<total{
  let end=(start+chunk).min(total)-1;
  out.push((start,end));start=end+1;
 }
 out
}
fn assemble_parts(parts:Vec<Vec<u8>>,total:u64)->Option<Vec<u8>>{
 let mut buf=Vec::with_capacity(total as usize);
 for part in parts{buf.extend_from_slice(&part);}
 if buf.len() as u64==total{Some(buf)}else{None}
}
fn read_body(r:ureq::Response)->Option<Vec<u8>>{
 use std::io::Read;let mut buf=vec![];
 r.into_reader().read_to_end(&mut buf).ok().map(|_|buf)
}
// Plain single-connection download, 30s timeout for slow links.
// The _ex form also reports 404/410 ("gone": the segment expired
// from the source window) so capture can restart at the live edge
// immediately instead of retrying a dead segment (slow-source cold
// start race) while the player spins.
fn is_gone_status(code:u16)->bool{code==404||code==410}
fn download_single_ex(url:&str)->(Option<Vec<u8>>,bool){
 match agent().get(url).set("User-Agent","Mozilla/5.0")
  .timeout(std::time::Duration::from_secs(30)).call(){
  Ok(r) if r.status()==200=>(read_body(r).filter(|b|valid_ts(b)),false),
  Ok(r)=>(None,is_gone_status(r.status())),
  Err(ureq::Error::Status(code,_))=>(None,is_gone_status(code)),
  Err(_)=>(None,false),
 }
}
#[cfg(test)]
fn download_single(url:&str)->Option<Vec<u8>>{download_single_ex(url).0}
// Per-host download memory (15 min): a host whose Range probe is
// slow/times out, or whose range parts fail, is remembered as Slow
// and gets plain single-connection downloads (and reduced prefetch,
// see prefetch_parallel_for) instead of 4 range parts per segment
// hammering a struggling CDN. A host that ignores Range (probe
// answers 200 with the whole segment) is remembered as NoRange:
// still single-connection, but prefetch parallelism stays -- that
// parallelism is exactly what throttled links rely on.
const PROBE_SLOW_SECS:f64=2.5;
const PROBE_TIMEOUT_SECS:u64=4;
const HOST_MEMORY_TTL_SECS:u64=900;
#[derive(Clone,Copy,Debug,PartialEq)]
enum HostMode{Normal,SingleSlow,SingleNoRange}
#[derive(Default)]
struct HostMemory{until:HashMap<String,(u64,HostMode)>}
fn host_key(url:&str)->String{
 if let Some(i)=url.find("://"){
  let auth=url[i+3..].split('/').next().unwrap_or("");
  format!("{}://{}", &url[..i],auth)
 }else{url.to_string()}
}
impl HostMemory{
 fn mark(&mut self,url:&str,mode:HostMode,now:u64){
  self.until.insert(host_key(url),(now+HOST_MEMORY_TTL_SECS,mode));
 }
 fn mode(&mut self,url:&str,now:u64)->HostMode{
  let k=host_key(url);
  match self.until.get(&k){
   Some(&(exp,mode)) if now<exp=>mode,
   Some(_)=>{self.until.remove(&k);HostMode::Normal}
   None=>HostMode::Normal,
  }
 }
 fn is_slow(&mut self,url:&str,now:u64)->bool{self.mode(url,now)==HostMode::SingleSlow}
}
fn host_memory()->&'static Mutex<HostMemory>{
 static M:std::sync::OnceLock<Mutex<HostMemory>>=std::sync::OnceLock::new();
 M.get_or_init(||Mutex::new(HostMemory::default()))
}
fn probe_is_slow(elapsed_secs:f64,threshold_secs:f64)->bool{elapsed_secs>threshold_secs}
// Range parts per segment: slow host = single connection; short
// segments (<5s, e.g. 3.84s) split in 2 instead of 4 so total
// concurrency stays bounded; everything else keeps the old 4.
fn range_parts_for(seg_dur:f64,host_slow:bool)->u64{
 if host_slow{1}else if seg_dur>0.0&&seg_dur<5.0{2}else{4}
}
fn download_range_part(url:&str,start:u64,end:u64)->Option<Vec<u8>>{
 let r=agent().get(url).set("User-Agent","Mozilla/5.0")
  .set("Range",&format!("bytes={}-{}",start,end))
  .timeout(std::time::Duration::from_secs(20)).call().ok()?;
 if r.status()!=206{return None;}
 let buf=read_body(r)?;
 if buf.len() as u64==end-start+1{Some(buf)}else{None}
}
#[derive(Clone,Copy,Debug,PartialEq)]
enum SegDl{Ok,Failed,Gone}
// Download one segment to path. Known slow/no-range host -> straight
// single connection. Otherwise probe with Range bytes=0-0 (4s cap,
// was 30s): a fast 206 with a total length -> parallel range parts
// assembled in order; a slow 206 -> remember host as slow and go
// single; a 200 means Range is ignored, its body IS the segment
// (remember no-range, no second request); 404/410 -> Gone at once
// (no pointless single retry); 429/503 -> Failed for capture retry
// without branding the host slow; transport error/timeout ->
// remember slow + single download.
fn download_segment_inner(url:&str,path:&str,seg_dur:f64,
  memory:&Mutex<HostMemory>,probe_slow_secs:f64)->SegDl{
 let (buf,gone)=if memory.lock().unwrap().mode(url,now_secs())!=HostMode::Normal{
  download_single_ex(url)
 }else{
  let t0=std::time::Instant::now();
  let probe=agent().get(url).set("User-Agent","Mozilla/5.0")
   .set("Range","bytes=0-0")
   .timeout(std::time::Duration::from_secs(PROBE_TIMEOUT_SECS)).call();
  let elapsed=t0.elapsed().as_secs_f64();
  match probe{
   Ok(r) if r.status()==206=>{
    if probe_is_slow(elapsed,probe_slow_secs){
     memory.lock().unwrap().mark(url,HostMode::SingleSlow,now_secs());
     download_single_ex(url)
    }else{
     match r.header("Content-Range").and_then(parse_range_total){
      Some(total) if total>262144=>{
       let parts=range_parts(total,range_parts_for(seg_dur,false));
       let handles:Vec<_>=parts.into_iter().map(|(a,b)|{
        let u=url.to_string();
        std::thread::spawn(move||download_range_part(&u,a,b))
       }).collect();
       let mut chunks=Vec::new();let mut all_ok=true;
       for h in handles{
        match h.join(){Ok(Some(c))=>chunks.push(c),_=>{all_ok=false;break;}}
       }
       if all_ok{(assemble_parts(chunks,total).filter(|b|valid_ts(b)),false)}
       else{
        memory.lock().unwrap().mark(url,HostMode::SingleSlow,now_secs());
        download_single_ex(url)
       }
      }
      _=>download_single_ex(url),
     }
    }
   }
   Ok(r) if r.status()==200=>{
    let mode=if probe_is_slow(elapsed,probe_slow_secs){HostMode::SingleSlow}else{HostMode::SingleNoRange};
    memory.lock().unwrap().mark(url,mode,now_secs());
    (read_body(r).filter(|b|valid_ts(b)),false)
   }
   Ok(r)=>(None,is_gone_status(r.status())),
   Err(ureq::Error::Status(code,_))=>{
    if is_gone_status(code)||code==429||code==503{(None,is_gone_status(code))}
    else{download_single_ex(url)}
   }
   Err(_)=>{
    memory.lock().unwrap().mark(url,HostMode::SingleSlow,now_secs());
    download_single_ex(url)
   }
  }
 };
 match buf{
  Some(b)=>if std::fs::write(path,&b).is_ok(){SegDl::Ok}else{SegDl::Failed},
  None=>if gone{SegDl::Gone}else{SegDl::Failed},
 }
}
fn download_segment_ex(url:&str,path:&str,seg_dur:f64)->SegDl{
 download_segment_inner(url,path,seg_dur,host_memory(),PROBE_SLOW_SECS)
}
#[cfg(test)]
fn download_segment(url:&str,path:&str)->bool{
 download_segment_ex(url,path,0.0)==SegDl::Ok
}
// ---- Multi-segment parallel prefetch scheduler (pure logic) ----
// Throttled sources ignore Range, so per-segment range parallelism does
// nothing there; instead download up to 4 DIFFERENT segments concurrently
// (playlist holds ~5) and deliver strictly in seq order. Single-connection
// throttling (~1Mbps) aggregates ~4x, enough for a 1.76Mbps rendition.
const PREFETCH_PARALLEL:usize=4;
const PREFETCH_WINDOW:u64=8;
// Prefetch concurrency: short segments (<5s) or a remembered-slow
// host get 2 concurrent segment downloads instead of 4. Worst case
// case drops from 4 prefetch x 4 range parts (+probes, ~20 conns)
// to 2 x single = 2; normal long-segment sources keep 4.
fn prefetch_parallel_for(seg_dur:f64,host_slow:bool)->usize{
 if host_slow||(seg_dur>0.0&&seg_dur<5.0){2}else{PREFETCH_PARALLEL}
}
#[derive(Default)]
struct Prefetch{
 deliver:Option<u64>,
 queue:std::collections::BTreeMap<u64,String>,
 inflight:std::collections::BTreeSet<u64>,
 done:std::collections::BTreeMap<u64,Option<String>>,
}
impl Prefetch{
 // First playlist: start at second-to-last segment (cold-start policy).
 fn init(&mut self,media_seq:u64,len:usize){
  if self.deliver.is_none(){self.deliver=Some(media_seq+len.saturating_sub(2) as u64);}
 }
 fn known(&self,seq:u64)->bool{
  self.queue.contains_key(&seq)||self.inflight.contains(&seq)||self.done.contains_key(&seq)
 }
 // Enqueue a discovered segment if within the prefetch window ahead of
 // the delivery point and not already tracked/delivered.
 fn offer(&mut self,seq:u64,url:String){
  let d=match self.deliver{Some(d)=>d,None=>return};
  if seq<d||seq>=d+PREFETCH_WINDOW||self.known(seq){return;}
  self.queue.insert(seq,url);
 }
 // Gap: delivery seq expired from playlist and never started -> jump.
 fn gap_jump(&mut self,media_seq:u64){
  if let Some(d)=self.deliver{
   if media_seq>d&&!self.known(d){self.deliver=Some(media_seq);}
  }
 }
 // Pop up to `max` smallest queued seqs to start downloading.
 fn startable(&mut self,max:usize)->Vec<(u64,String)>{
  let mut out=vec![];
  while self.inflight.len()<max{
   let seq=match self.queue.keys().next(){Some(s)=>*s,None=>break};
   let url=self.queue.remove(&seq).unwrap();
   self.inflight.insert(seq);
   out.push((seq,url));
  }
  out
 }
 fn complete(&mut self,seq:u64,path:Option<String>){
  self.inflight.remove(&seq);
  // Late completion of a segment a live jump already skipped past:
  // drop it (and its file) instead of parking it in done forever.
  if self.deliver.map(|d|seq>=d).unwrap_or(true){
   self.done.insert(seq,path);
  }else if let Some(f)=path{
   std::fs::remove_file(f).ok();
  }
 }
 // Live-edge jump: discard queued/inflight/done backlog below the
 // target (inflight threads finish on their own and are ignored by
 // complete()); anything already fetched at/after the target is kept.
 // Returns how many segments were skipped.
 fn jump_to(&mut self,target:u64)->u64{
  let d=match self.deliver{Some(d)=>d,None=>return 0};
  if target<=d{return 0;}
  self.queue.retain(|s,_|*s>=target);
  self.inflight.retain(|s|*s>=target);
  for (seq,path) in self.done.iter(){
   if *seq<target{
    if let Some(f)=path{std::fs::remove_file(f).ok();}
   }
  }
  self.done.retain(|s,_|*s>=target);
  self.deliver=Some(target);
  target-d
 }
 fn abandon(&mut self,seq:u64){
  self.queue.remove(&seq);
  self.inflight.remove(&seq);
 }
 // Drain completed segments in delivery order; None = failed, skip it.
 fn deliverable(&mut self)->Vec<(u64,Option<String>)>{
  let mut out=vec![];
  loop{
   let d=match self.deliver{Some(d)=>d,None=>break};
   match self.done.remove(&d){
    Some(p)=>{out.push((d,p));self.deliver=Some(d+1);}
    None=>break,
   }
  }
  out
 }
}
// Direct HLS segment capture with multi-segment parallel prefetch: poll
// the source playlist (half target duration, 2s floor; tail-only
// parse), download upcoming segments concurrently (4, or 2 for short
// segments / slow hosts), deliver to the pipeline strictly in seq
// order. A failed segment is skipped (live: skipping beats
// stalling); 5 consecutive failures hand back to the ffmpeg capture
// fallback, same as before. Two live-edge protections on top:
// - large DVR lists: falling >6 segments / >30s behind jumps to the
//   second-to-last segment, discarding the backlog (logged);
// - a segment answering 404/410 (expired from the source window,
//   slow-source cold-start race) restarts capture immediately at the
//   fresh live edge instead of retrying/skipping while the player
//   spins. Restarts re-resolve the source (fresh variant URL) and
//   are capped when no segment gets delivered in between.
#[derive(Clone,Copy,Debug,PartialEq)]
enum CaptureEnd{Stopped,Fallback,Restart}
const MAX_GONE_RESTARTS:u32=3;
// Restart bookkeeping: a session that delivered resets the counter.
fn gone_restart_next(restarts:u32,delivered_any:bool)->Option<u32>{
 let next=if delivered_any{1}else{restarts+1};
 if next>MAX_GONE_RESTARTS{None}else{Some(next)}
}
// A gone segment only forces a restart if delivery has not already
// jumped past it (live jump may have skipped it while in flight).
fn should_restart_on_gone(gone_seq:u64,deliver:Option<u64>)->bool{
 deliver.map(|d|gone_seq>=d).unwrap_or(true)
}
fn capture_hls(g:&G,ch:&Channel,gen:u64,url:&str,auto:Option<AutoCtx>,tx:&std::sync::mpsc::SyncSender<(u64,String)>)->bool{
 let mut url=url.to_string();
 let mut auto=auto;
 let mut restarts:u32=0;
 loop{
  let (end,delivered_any)=capture_session(g,ch,gen,&url,auto,tx,restarts);
  match end{
   CaptureEnd::Stopped=>return true,
   CaptureEnd::Fallback=>return false,
   CaptureEnd::Restart=>{
    match gone_restart_next(restarts,delivered_any){
     Some(n)=>{restarts=n;}
     None=>{
      log(g,format!("[{}] 源分片连续404且无分片送达，重启{}次仍失败，转ffmpeg抓取",ch.name,MAX_GONE_RESTARTS));
      return false;
     }
    }
    {let s=g.lock().unwrap();if let Some(st)=s.states.get(&ch.id){if st.gen!=gen||st.dead{return true;}}else{return true;}}
    log(g,format!("[{}] 立即重启频道抓取（第{}次，重新拉取直播边缘）",ch.name,restarts));
    std::thread::sleep(std::time::Duration::from_millis(200));
    let (u,a)=resolve_source(g,ch);
    url=u;auto=a;
   }
  }
 }
}
fn capture_session(g:&G,ch:&Channel,gen:u64,url:&str,auto:Option<AutoCtx>,tx:&std::sync::mpsc::SyncSender<(u64,String)>,restart_idx:u32)->(CaptureEnd,bool){
 let mut url=url.to_string();
 let mut auto=auto;
 let mut ewma:Option<f64>=None;
 let mut up_streak:u32=0;
 let mut last_switch=std::time::Instant::now();
 let mut seg_durs:HashMap<u64,f64>=HashMap::new();
 let mut delivered_any=false;
 if fetch_text(&url).is_none(){return (CaptureEnd::Fallback,delivered_any);}
 // Restart sessions get their own unique capdir: segments already
 // handed downstream still live as files in the previous session's
 // dir, and the restart counter resets after a delivery, so the
 // index alone could collide with a dir still being encoded from.
 static CAPDIR_SEQ:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
 let capdir=if restart_idx==0{format!("/tmp/{}_cap",ch.id)}
  else{format!("/tmp/{}_cap_r{}_{}",ch.id,restart_idx,
   CAPDIR_SEQ.fetch_add(1,std::sync::atomic::Ordering::Relaxed))};
 std::fs::remove_dir_all(&capdir).ok();std::fs::create_dir_all(&capdir).ok();
 let mut pf=Prefetch::default();
 let mut fail_count:u32=0;
 let (rtx,rrx)=std::sync::mpsc::channel::<(u64,Option<String>,u64,f64,usize,SegDl)>();
 let mut last_poll:Option<std::time::Instant>=None;
 let mut poll_ms:u64=2000;
 let mut seg_dur_avg:f64=0.0;
 let mut seg_host_url=String::new();
 loop{
   {let s=g.lock().unwrap(); if let Some(st)=s.states.get(&ch.id){if st.gen!=gen||st.dead{return (CaptureEnd::Stopped,delivered_any);}}else{return (CaptureEnd::Stopped,delivered_any);}}
   // Poll playlist at half the target duration (2s floor), not 700ms.
   if last_poll.map(|t|t.elapsed().as_millis() as u64>=poll_ms).unwrap_or(true){
     last_poll=Some(std::time::Instant::now());
     if let Some(pl)=fetch_text(&url){
       let parsed=parse_playlist_tail(&pl,&url,PLAYLIST_TAIL);
       // fMP4/encrypted sources cannot be fed segment-by-segment.
       if parsed.unsupported{return (CaptureEnd::Fallback,delivered_any);}
       if parsed.total==0&&pf.deliver.is_none(){return (CaptureEnd::Fallback,delivered_any);}
       poll_ms=poll_interval_ms(parsed.target_dur,parsed.avg_dur);
       seg_dur_avg=parsed.avg_dur;
       for (seq_no,_,d) in &parsed.segs{seg_durs.insert(*seq_no,*d);}
       if let Some((_,u,_))=parsed.segs.first(){seg_host_url=u.clone();}
       pf.init(parsed.media_seq,parsed.total);
       // Large DVR list and badly behind? Jump to the live edge and
       // discard the backlog instead of chasing stale segments.
       if let Some(d)=pf.deliver{
         if let Some((target,skipped,lag_secs))=live_jump_target(d,parsed.media_seq,parsed.total,parsed.avg_dur){
           let dropped=pf.jump_to(target);
           log(g,format!("[{}] 落后直播边缘约{:.0}秒，跳到倒数第二片，丢弃积压{}片（跳片{}）",
             ch.name,lag_secs,dropped,skipped));
         }
       }
       pf.gap_jump(parsed.media_seq);
       for (seq_no,seg_url,_) in parsed.segs{
         pf.offer(seq_no,seg_url);
       }
       if let Some(d)=pf.deliver{seg_durs.retain(|seq_no,_|*seq_no+2>=d);}
     }
   }
   // Start downloads up to the parallelism cap (2 for short
   // segments / remembered-slow hosts, else 4).
   let host_slow=!seg_host_url.is_empty()
     &&host_memory().lock().unwrap().is_slow(&seg_host_url,now_secs());
   let starts=pf.startable(prefetch_parallel_for(seg_dur_avg,host_slow));
   let parallel_now=(pf.inflight.len()).max(1);
   for (seq_no,seg_url) in starts{
     let path=format!("{}/raw{:05}.ts",capdir,seq_no%100000);
     let seg_dur=seg_durs.get(&seq_no).cloned().unwrap_or(seg_dur_avg);
     let rtx2=rtx.clone();
     std::thread::spawn(move||{
       let t0=std::time::Instant::now();
       let mut status=SegDl::Failed;
       for attempt in 0..2{
         status=download_segment_ex(&seg_url,&path,seg_dur);
         // Gone is final: no retry, capture restarts at live edge.
         if status!=SegDl::Failed{break;}
         if attempt==0{std::thread::sleep(std::time::Duration::from_millis(300));}
       }
       let ok=status==SegDl::Ok;
       let bytes=if ok{std::fs::metadata(&path).map(|m|m.len()).unwrap_or(0)}else{0};
       let _=rtx2.send((seq_no,if ok{Some(path)}else{None},bytes,t0.elapsed().as_secs_f64(),parallel_now,status));
     });
   }
   // Collect finished downloads (brief wait so the loop does not spin).
   let mut finished:Vec<(u64,u64,f64,usize)>=vec![];
   let mut gone_seq:Option<u64>=None;
   let mut received:Vec<(u64,Option<String>,u64,f64,usize,SegDl)>=vec![];
   match rrx.recv_timeout(std::time::Duration::from_millis(120)){
     Ok(first)=>{received.push(first);
       while let Ok(more)=rrx.try_recv(){received.push(more);}}
     Err(std::sync::mpsc::RecvTimeoutError::Timeout)=>{}
     Err(std::sync::mpsc::RecvTimeoutError::Disconnected)=>return (CaptureEnd::Stopped,delivered_any),
   }
   for (seq_no,path,b,secs,par,status) in received{
     if status==SegDl::Gone{
       pf.abandon(seq_no);
       if gone_seq.map(|gs|seq_no<gs).unwrap_or(true){gone_seq=Some(seq_no);}
     }else{
       pf.complete(seq_no,path);
       finished.push((seq_no,b,secs,par));
     }
   }
   // Auto resolution: feed measured throughput into the decision fn.
   // Per-segment speed x parallelism estimates aggregate link speed.
   if auto.is_some(){
     for (seq_no,bytes,secs,par) in finished{
       if bytes==0||secs<=0.0{continue;}
       let sample=((bytes as f64)*8.0/secs.max(0.05)*(par as f64)).min(200_000_000.0);
       ewma=Some(ewma_update(ewma,sample));
       let ctx=auto.as_mut().unwrap();
       let cur_bw=ctx.vars[ctx.cur].bw;
       let higher=ctx.vars.get(ctx.cur+1).map(|v|v.bw);
       let seg_dur=seg_durs.get(&seq_no).cloned().unwrap_or(0.0);
       let (action,streak)=auto_decide(cur_bw,ctx.cur>0,higher,ewma.unwrap(),secs,seg_dur,up_streak,last_switch.elapsed().as_secs_f64());
       up_streak=streak;
       let new_cur=match action{AutoAction::Up=>Some(ctx.cur+1),AutoAction::Down=>Some(ctx.cur-1),AutoAction::Stay=>None};
       if let Some(nc)=new_cur{
         let old=ctx.vars[ctx.cur].clone();ctx.cur=nc;let nv=ctx.vars[nc].clone();
         log(g,format!("[{}] 自动分辨率{}档: {}p/{:.2}Mbps -> {}p/{:.2}Mbps（实测网速约{:.2}Mbps）",
           ch.name,if action==AutoAction::Up{"升"}else{"降"},old.h,old.bw as f64/1e6,nv.h,nv.bw as f64/1e6,ewma.unwrap()/1e6));
         url=nv.url.clone();
         pf.queue.clear(); // re-offer upcoming segments from new rendition; inflight/done keep delivering in order
         last_switch=std::time::Instant::now();
         last_poll=None;
       }
     }
   }
   // Deliver in seq order; first segment does not wait for later ones.
   for (_seq_no,path) in pf.deliverable(){
     match path{
       Some(path)=>{
         fail_count=0;
         let seq={let mut s=g.lock().unwrap();let st=s.states.get_mut(&ch.id).unwrap();st.seq+=1;st.seq};
         if tx.send((seq,path)).is_err(){return (CaptureEnd::Stopped,delivered_any);}
         delivered_any=true;
       }
       None=>{
         fail_count+=1;
         if fail_count>=5{return (CaptureEnd::Fallback,delivered_any);}
       }
     }
   }
   // Expired segment: restart capture at the fresh live edge now
   // (good segments ahead of it were just delivered above).
   if let Some(gs)=gone_seq{
     if should_restart_on_gone(gs,pf.deliver){
       log(g,format!("[{}] 源分片404/410（seq {}，已过期），不等重试/跳片",ch.name,gs));
       return (CaptureEnd::Restart,delivered_any);
     }
   }
 }
}

fn pipeline(g:G,ch:Channel,gen:u64,keep_stale:bool){
 // Watchdog: mark dead within 0.5s of idle expiry so the slot frees
 // immediately instead of after the current segment finishes processing.
 {let g2=g.clone();let id=ch.id.clone();std::thread::spawn(move||loop{
   std::thread::sleep(std::time::Duration::from_millis(500));
   let mut s=g2.lock().unwrap(); let idle=s.idle;
   match s.states.get_mut(&id){Some(st) if st.gen==gen&&!st.dead=>{
     // While the first playlist of this run is not published yet, playlist
     // polls from a waiting viewer refresh last_req (see ensure_running);
     // cap that grace at 120s so a dead source cannot be kept alive forever
     // by background playlist polling.
     let grace_expired=!st.ready&&st.started.elapsed().as_secs()>=120;
     if grace_expired||st.last_req.elapsed().as_secs()>=idle{st.dead=true;st.last_stop=Some(Instant::now());break;}}
     _=>break}
 });}
 let dir=format!("{}/ch/{}",data_dir(),ch.id); std::fs::create_dir_all(&dir).ok();
 // Cold-start fix: when the previous run stopped recently, KEEP its
 // playlist/segments servable while this run warms up. A re-entering
 // player opens instantly on the tail of the previous session, then the
 // first new playlist (session-unique segment names + discontinuity)
 // switches it to live. Previously the playlist was deleted up front,
 // so the player hung in the handler wait (up to 30s) and got a 404.
 // Stale files are removed right after the first new playlist is
 // published. Old/stale-forever content (keep_stale=false) is dropped
 // up front as before.
 let mut stale_segs:Vec<std::path::PathBuf>=vec![];
 if keep_stale{
   if let Ok(rd)=std::fs::read_dir(&dir){for e in rd.flatten(){let n=e.file_name().to_string_lossy().to_string();if n.starts_with("seg")&&n.ends_with(".ts"){stale_segs.push(e.path());}}}
 }else{
   std::fs::remove_file(format!("{}/index.m3u8",dir)).ok();
   if let Ok(rd)=std::fs::read_dir(&dir){for e in rd.flatten(){let n=e.file_name().to_string_lossy().to_string();if n.starts_with("seg")&&n.ends_with(".ts"){std::fs::remove_file(e.path()).ok();}}}
 }
 let session=now_id();
 // sensevoice daemon (spawned/respawned inside the stage thread)
 let sv:Option<(std::process::Child,std::process::ChildStdin,std::sync::mpsc::Receiver<String>)>=None;
 let mut segs:Vec<(u64,f64,bool)>=vec![]; let mut ts_offset:f64=0.0; let mut need_disc=true; let mut hw_logged=false; let mut src_h:u32=0;
 // double-buffer: capture next segment in parallel while processing current,
 // so segment production keeps up with playback (no stalls)
 let (tx,rx)=std::sync::mpsc::sync_channel::<(u64,String)>(2);
 {
   let g2=g.clone(); let ch2=ch.clone();
   std::thread::spawn(move||{
     let (src_url,auto_ctx)=resolve_source(&g2,&ch2);
     if capture_hls(&g2,&ch2,gen,&src_url,auto_ctx,&tx){return;}
     // Fallback: ffmpeg segment muxer for non-HLS / unparseable sources.
     let capdir=format!("/tmp/{}_cap",ch2.id);
     std::fs::remove_dir_all(&capdir).ok(); std::fs::create_dir_all(&capdir).ok();
     let mut child=Command::new("ffmpeg").args(["-y","-user_agent","Mozilla/5.0","-i",&src_url,"-c","copy","-f","segment","-segment_time","5","-reset_timestamps","1",&format!("{}/raw%05d.ts",capdir)]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
     let mut n:u64=0;
     loop{
       {let s=g2.lock().unwrap(); if let Some(st)=s.states.get(&ch2.id){if st.gen!=gen||st.dead||st.last_req.elapsed().as_secs()>=s.idle{break;}}else{break;}}
       let cur=format!("{}/raw{:05}.ts",capdir,n);
       let next=format!("{}/raw{:05}.ts",capdir,n+1);
       if std::path::Path::new(&next).exists(){
         let seq={let mut s=g2.lock().unwrap();let st=s.states.get_mut(&ch2.id).unwrap();st.seq+=1;st.seq};
         if tx.send((seq,cur)).is_err(){break;}
         n+=1;
       } else {
         if let Some(c)=&mut child{ if let Ok(Some(_))=c.try_wait(){break;} }
         std::thread::sleep(std::time::Duration::from_millis(500));
       }
     }
     if let Some(c)=&mut child{c.kill().ok();c.wait().ok();}
   });
 }
 // Stage thread: ASR+translate next segment while main thread encodes
 // current one, so publish cadence is not serialised behind API latency.
 let (tx2,rx2)=std::sync::mpsc::sync_channel::<(u64,String,f64,String,bool,String)>(2);
 {
   let g2=g.clone(); let ch2=ch.clone();
   std::thread::spawn(move||{
     let mut sv=sv;
     let mut sv_kind=String::new(); // which model the live daemon runs
     let mut qwen3_failed=false; // sticky fallback until engine choice changes
     let mut prev_asr=String::new();
     let mut first_seg=true; let mut first_asr=true;
     let mut prev_text=String::new(); // previous segment ASR text (context/merge source)
     // P1: SenseVoice daemon reader thread so reads can time out
     // (12s; first recognition after spawn 20s for model load). Queue
     // wait for the ASR permit happens before this and is not counted.
     // On timeout/EOF the daemon is killed+waited (no zombie) and respawned
     // for the next segment; this segment simply gets no subtitle rather
     // than stalling the pipeline or cold-starting Whisper (~9.6s).
     let spawn_sv=|g:&G,name:&str,lang:&str,model:&str|->Option<(std::process::Child,std::process::ChildStdin,std::sync::mpsc::Receiver<String>)>{
       // lock recognition to the channel language instead of auto-guess;
       // both daemons read SENSEVOICE_LANG (auto/zh/en/ja/ko/yue)
       let script=if model=="qwen3"{"qwen3_gpu.py"}else{"sensevoice.py"};
       let mut child=Command::new("python3").arg(format!("{}/{}",app_dir(),script)).env("SENSEVOICE_LANG",lang).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
       let stdin=child.stdin.take()?;
       let stdout=child.stdout.take()?;
       let (ltx,lrx)=std::sync::mpsc::channel::<String>();
       std::thread::spawn(move||{
         let mut rd=BufReader::new(stdout);
         loop{let mut line=String::new();
          match rd.read_line(&mut line){Ok(0)|Err(_)=>break,Ok(_)=>{if ltx.send(line).is_err(){break;}}}}});
       log(g,format!("[{}] ASR daemon 已启动 ({})",name,if model=="qwen3"{"Qwen3核显"}else{"SenseVoice"}));
       Some((child,stdin,lrx))};
     loop{
      {let s=g2.lock().unwrap(); if let Some(st)=s.states.get(&ch2.id){if st.gen!=gen||st.dead{break;}}else{break;}}
      let (seq,raw)=match rx.recv_timeout(std::time::Duration::from_millis(500)){Ok(v)=>v,Err(std::sync::mpsc::RecvTimeoutError::Timeout)=>continue,Err(_)=>break};
      let wav=format!("/tmp/{}_a{}.wav",ch2.id,seq);
      // Per-channel engine is read live each segment (edit form change
      // applies next segment, same as the global default switch).
      let cur_engine={let s=g2.lock().unwrap();s.channels.iter().find(|c|c.id==ch2.id).map(|c|c.engine.clone()).unwrap_or_else(||ch2.engine.clone())};
      let cur_global={g2.lock().unwrap().asr_model.clone()};
      let cur_asr=resolve_channel_asr(&cur_engine,&cur_global);
      if prev_asr!=cur_asr{if !prev_asr.is_empty(){qwen3_failed=false;}prev_asr=cur_asr.to_string();}
      let dur=probe_dur(&raw);
      // Cold-start fast path: the first segment of a run is published
      // without subtitles instead of waiting for SenseVoice model load +
      // ASR + translation. The daemon is spawned now so it warms up in
      // parallel; subtitles start from the second segment. No timestamp
      // shift: segment order/durations are unchanged, only the first
      // segment's burned text is blank.
      if first_seg{
        first_seg=false;
        if cur_asr!="whisper"&&sv.is_none(){
          let want=if qwen3_failed{"sensevoice".to_string()}else{cur_asr.to_string()};
          sv=spawn_sv(&g2,&ch2.name,&ch2.lang,&want);sv_kind=want;}
        log(&g2,format!("[{}] 冷启动首分片快速通道（无字幕，字幕自第二分片起）",ch2.name));
        if tx2.send((seq,raw,dur,String::new(),false,wav)).is_err(){break;}
        continue;
      }
      if std::fs::metadata(&raw).map(|m|m.len()).unwrap_or(0)<10000{log(&g2,format!("[{}] capture fail",ch2.name));let _=tx2.send((seq,raw,dur,String::new(),false,wav));continue;}
      {let pre={g2.lock().unwrap().audio_pre};
       let args=audio_extract_args(&raw,&wav,pre);
       let argrefs:Vec<&str>=args.iter().map(|x|x.as_str()).collect();
       if !run("ffmpeg",&argrefs)&&pre{
        // filter chain unavailable on this ffmpeg build: plain extract
        log(&g2,format!("[{}] 音频预处理失败，回退普通抽取",ch2.name));
        run("ffmpeg",&["-y","-i",&raw,"-vn","-ar","16000","-ac","1",&wav]);
       }}
      let mut text=String::new();
      // ASR permit: max N channels recognising at once (SenseVoice,
      // Qwen3 and Whisper all share it, incl. multi-channel Qwen3). Queue wait (<=20s) is separate from the
      // recognition timeout below. No permit -> no subtitle this segment,
      // pipeline keeps moving.
      let permit=match asr_semaphore().acquire(std::time::Duration::from_secs(20),
        &||{let s=g2.lock().unwrap();match s.states.get(&ch2.id){Some(st)=>st.gen!=gen||st.dead,None=>true}},
        &|lim|log(&g2,format!("[{}] 识别排队等待（最多{}个频道同时识别）",ch2.name,lim))){
       AsrAcquire::Granted(p,waited)=>{
         if waited>=std::time::Duration::from_millis(500){log(&g2,format!("[{}] 识别排队 {:.1} 秒后开始",ch2.name,waited.as_secs_f64()));}
         Some(p)}
       AsrAcquire::QueueTimeout=>{log(&g2,format!("[{}] 识别排队超过20秒，本分片无字幕",ch2.name));None}
       AsrAcquire::Cancelled=>{log(&g2,format!("[{}] 频道已停止，放弃排队识别",ch2.name));None}
      };
      if permit.is_some()&&cur_asr!="whisper"{
        // Model switch is read per segment: changing it on the subtitle
        // page respawns the daemon on the next segment. Qwen3 failure
        // (no GPU/model/OpenVINO, timeout, EOF) falls back to SenseVoice
        // for the rest of this run and retries this segment once.
        let want=if qwen3_failed{"sensevoice".to_string()}else{cur_asr.to_string()};
        if sv.is_some()&&sv_kind!=want{
          log(&g2,format!("[{}] 识别模型切换 {} -> {}，重启 daemon",ch2.name,sv_kind,want));
          if let Some((mut child,_,_))=sv.take(){child.kill().ok();child.wait().ok();}
          first_asr=true;
        }
        if sv.is_none(){sv=spawn_sv(&g2,&ch2.name,&ch2.lang,&want);sv_kind=want.clone();}
        let asr_t0=Instant::now();
        let mut attempt=0;
        loop{
          attempt+=1;
          let mut sv_dead=false;
          if let Some((_,stdin,lrx))=&mut sv{
            if writeln!(stdin,"{}",wav).is_err()||stdin.flush().is_err(){sv_dead=true;}
            else{match lrx.recv_timeout(std::time::Duration::from_secs(asr_timeout_secs(&sv_kind,first_asr))){
              Ok(line)=>{text=line.trim().to_string();}
              Err(_)=>{sv_dead=true;}
            }}
          }else{sv_dead=true;}
          first_asr=false;
          if !sv_dead{break;}
          if let Some((mut child,_,_))=sv.take(){child.kill().ok();child.wait().ok();}
          if sv_kind=="qwen3"&&attempt==1{
            qwen3_failed=true;
            log(&g2,format!("[{}] Qwen3核显不可用/超时，自动回退 SenseVoice（本轮不再重试 Qwen3）",ch2.name));
            sv=spawn_sv(&g2,&ch2.name,&ch2.lang,"sensevoice");sv_kind="sensevoice".to_string();
            first_asr=true;
            continue;
          }
          log(&g2,format!("[{}] ASR 超时/无响应，重启 daemon，本分片无字幕",ch2.name));
          break;
        }
        log(&g2,format!("[{}] ASR耗时 {:.2}s ({})",ch2.name,asr_t0.elapsed().as_secs_f64(),sv_kind));
      }
      if permit.is_some()&&cur_asr=="whisper"{
        // Whisper only when explicitly chosen; 20s cap, kill+wait on timeout.
        if let Ok(mut child)=Command::new(format!("{}/whisper-cli",app_dir())).args(["-m",&format!("{}/model.bin",app_dir()),"-f",&wav,"-l","auto","-nt","-np"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn(){
          let deadline=Instant::now()+std::time::Duration::from_secs(20);
          loop{
            match child.try_wait(){
              Ok(Some(_))=>break,
              Ok(None)=>{if Instant::now()>deadline{child.kill().ok();log(&g2,format!("[{}] Whisper 超时已终止",ch2.name));break;}
                std::thread::sleep(std::time::Duration::from_millis(200));}
              Err(_)=>break,
            }
          }
          let mut out=String::new();
          if let Some(mut so)=child.stdout.take(){so.read_to_string(&mut out).ok();}
          child.wait().ok();
          text=out.trim().replace("\n"," ");
        }
      }
      drop(permit); // recognition done; translation is network-only
      let sl=if ch2.lang=="auto"{"auto"}else{&ch2.lang};
      let (zh,is_orig)=if is_hallucination_fragment(&text){
        // hallucination fragment on music/non-speech: blank subtitle,
        // no translation/quota; prev_text kept unchanged so the
        // fragment neither merges into nor replaces the real context
        log(&g2,format!("[{}] 丢弃ASR幻觉碎片: {}",ch2.name,text.trim()));
        (String::new(),false)}
        else if text.is_empty()||text.to_lowercase().contains("music"){
        prev_text.clear(); // silence/music: drop stale context
        (String::new(),false)}
        else if is_cjk(&text)&&ch2.lang=="auto"&&ch2.tmode!="local"{
        prev_text=text.clone();
        (text.clone(),false)}
        else{
        // sentence cut by the segment boundary -> merge and translate
        // the whole sentence; otherwise send previous sentence as
        // context so pronouns/references resolve correctly
        let (cur,ctx)=if is_continuation(&prev_text,&text){
          log(&g2,format!("[{}] 断句合并翻译",ch2.name));
          (merge_cut(&prev_text,&text),String::new())
        }else{
          (text.clone(),context_of(&prev_text))
        };
        let r=translate_chain(&g2,&ch2,&cur,sl,&ctx);
        // keep the merged sentence so a 3-way cut keeps accumulating;
        // cap stored history at 200 chars (context_of caps at 80 anyway)
        prev_text=if cur.chars().count()>200{cur.chars().skip(cur.chars().count()-200).collect()}else{cur};
        r};
      // glossary force-replace on translated text only (never on
      // original-text fallback, which must stay verbatim)
      let zh=if !is_orig&&!zh.is_empty(){
        let gl={g2.lock().unwrap().glossary.clone()};
        apply_glossary(&zh,&gl)}else{zh};
      log(&g2,format!("[{}] {} -> {}",ch2.name,text.chars().take(60).collect::<String>(),zh.chars().take(40).collect::<String>()));
      if tx2.send((seq,raw,dur,zh,is_orig,wav)).is_err(){break;}
     }
     if let Some((mut child,_,_))=sv{child.kill().ok();child.wait().ok();}
   });
 }
 loop{
  {let s=g.lock().unwrap(); if let Some(st)=s.states.get(&ch.id){if st.gen!=gen||st.dead||st.last_req.elapsed().as_secs()>=s.idle{break;}}else{break;}}
  let (seq,raw,dur,zh,is_orig,wav)=match rx2.recv_timeout(std::time::Duration::from_millis(500)){Ok(v)=>v,Err(std::sync::mpsc::RecvTimeoutError::Timeout)=>continue,Err(_)=>break};
  let ts=format!("{}/seg{}_{}.ts",dir,session,seq); let sub=format!("/tmp/{}_sub.txt",ch.id);
  if std::fs::metadata(&raw).map(|m|m.len()).unwrap_or(0)<10000{need_disc=true;continue;}
  // P0: translated text goes through clean(); original-text fallback is
  // shown as-is, word-truncated, never cleaned into a blank.
  let maxchars={let s=g.lock().unwrap();s.maxchars};
  let sub_text=if zh.is_empty(){" ".to_string()}
    else if is_orig{tail_display(&zh,(maxchars*2)as usize)}
    else{let c=clean_tail(&zh,maxchars);if c.is_empty(){tail_display(&zh,(maxchars*2)as usize)}else{c}};
  std::fs::write(&sub,sub_text).ok();
  // Never upscale: if the pulled rendition is below the chosen output
  // height, output at source height (even) instead of stretching.
  let auto_res={g.lock().unwrap().res==0};
  if src_h==0||auto_res{let h=probe_height(&raw);if h>0{src_h=h;}}
  let (fontsize,bottom,res)={let s=g.lock().unwrap();
   let eff=if s.res==0{if src_h>0{(src_h&!1).clamp(240,1080)}else{720}}
     else if src_h>0&&src_h<s.res{src_h&!1}else{s.res};
   (s.fontsize*eff/1080,s.bottom*eff/1080,eff)};
  let hw=std::env::var("HWACCEL").unwrap_or_default();
  let seg_ok=|p:&str|std::fs::metadata(p).map(|m|m.len()>10000).unwrap_or(false);
  // Try encode paths in order: VAAPI decode+encode, CPU decode+VAAPI
  // encode, libx264. A path counts as failed if ffmpeg errors or the
  // output segment is missing/too small; then remove it and fall back.
  for (label,args) in build_encode_cmds(&raw,&ts,&sub,fontsize,bottom,res,ts_offset,&hw){
    if seg_ok(&ts){break;}
    let argv:Vec<&str>=args.iter().map(|x|x.as_str()).collect();
    if run("ffmpeg",&argv)&&seg_ok(&ts){
      if !hw_logged{hw_logged=true;log(&g,format!("[{}] 编码路径: {}",ch.name,label));}
      break;
    }
    std::fs::remove_file(&ts).ok();
    log(&g,format!("[{}] {} 失败，尝试下一条编码路径",ch.name,label));
  }
  if !seg_ok(&ts){need_disc=true;continue;}
  // Capture cuts on source keyframes: a "5s" segment is rarely exactly 5.0s.
  // Declare probed duration and advance timestamps by it; assuming 5.0/seq*5
  // overlaps/gaps timestamps and can freeze players (audio keeps playing).
  segs.push((seq,dur,need_disc)); need_disc=false; ts_offset+=dur;
  if segs.len()>12{let (old,_,_)=segs.remove(0);std::fs::remove_file(format!("{}/seg{}_{}.ts",dir,session,old)).ok();}
  let target=segs.iter().map(|x|x.1).fold(0.0f64,f64::max).ceil() as u64;
  let mut pl=format!("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:{}\n#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-MEDIA-SEQUENCE:{}\n",target.max(1),segs[0].0);
  for (sq,d,disc) in &segs{if *disc{pl.push_str("#EXT-X-DISCONTINUITY\n");}pl.push_str(&format!("#EXTINF:{:.3},\nseg{}_{}.ts\n",d,session,sq));}
  std::fs::write(format!("{}/index.m3u8.tmp",dir),pl).ok();
  std::fs::rename(format!("{}/index.m3u8.tmp",dir),format!("{}/index.m3u8",dir)).ok();
  if !stale_segs.is_empty(){
    for f in stale_segs.drain(..){std::fs::remove_file(f).ok();}
    log(&g,format!("[{}] 冷启动完成，已切换到新分片",ch.name));
  }
  {let mut s=g.lock().unwrap();if let Some(st)=s.states.get_mut(&ch.id){if st.gen==gen{st.ready=true;}}}
  std::fs::remove_file(&raw).ok(); std::fs::remove_file(&wav).ok();
 }
 {let mut s=g.lock().unwrap();if let Some(st)=s.states.get_mut(&ch.id){if st.gen==gen{st.running=false;}}}
 log(&g,format!("[{}] 已停止（无人观看）",ch.name));
}
// What a /ch/ request should do about the channel pipeline.
// - Running: pipeline up (playlist may still be warming up; stale
//   playlist, if kept, is served meanwhile).
// - Stale: pipeline down, stopped <90s ago, stale playlist on disk.
//   Playlist polls (Threadfin background refresh) must not resurrect a
//   just-stopped channel, so serve the stale playlist immediately
//   without starting; a segment request (real viewer) restarts.
// - Busy: all maxch slots taken by other channels. Answered fast with
//   503 for BOTH playlist and segment requests, instead of serving a
//   stale playlist whose segments then 503 one by one (player spins).
// - Missing: unknown channel id.
#[derive(Clone,Copy,Debug,PartialEq)]
enum Ensure{Running,Stale,Busy,Missing}
fn ensure_decision(running:bool,slots_full:bool,is_segment:bool,last_stop_secs:Option<u64>,stale_exists:bool)->Ensure{
 if running{return Ensure::Running;}
 if slots_full{return Ensure::Busy;}
 if !is_segment{
   if let Some(t)=last_stop_secs{ if t<90&&stale_exists{return Ensure::Stale;} }
 }
 Ensure::Running // caller starts the pipeline
}
fn ensure_running(g:&G,id:&str,is_segment:bool)->Ensure{
 let mut s=g.lock().unwrap();
 let running_n=s.states.values().filter(|v|v.running&&!v.dead).count(); let maxch=s.maxch;
 let ch=s.channels.iter().find(|c|c.id==id).cloned();
 if ch.is_none(){return Ensure::Missing;}
 let stale_exists=std::path::Path::new(&format!("{}/ch/{}/index.m3u8",data_dir(),id)).exists();
 let st=s.states.entry(id.to_string()).or_insert(ChanState{last_req:Instant::now(),running:false,seq:0,dead:false,gen:0,last_stop:None,ready:false,started:Instant::now()});
 let is_running=st.running&&!st.dead;
 // Only segment (.ts) requests count as watching once the channel is
 // ready. Playlist polls alone (Threadfin/player background refresh)
 // must not keep translation alive. Exception: while the first
 // playlist of a cold start is not published yet, a polling viewer is
 // genuinely waiting to open, so refresh the idle clock (watchdog caps
 // this grace at 120s).
 if is_segment||(is_running&&!st.ready){st.last_req=Instant::now();}
 let last_stop_secs=st.last_stop.map(|t|t.elapsed().as_secs());
 match ensure_decision(is_running,running_n>=maxch,is_segment,last_stop_secs,stale_exists){
   Ensure::Running if is_running=>Ensure::Running,
   Ensure::Stale=>Ensure::Stale,
   Ensure::Busy=>Ensure::Busy,
   _=>{
     // Start (cold). Keep the previous session's playlist/segments
     // servable during warm-up if it stopped within 10 minutes.
     let keep_stale=stale_exists&&last_stop_secs.map(|t|t<600).unwrap_or(false);
     st.last_req=Instant::now();
     st.running=true; st.dead=false; st.ready=false; st.started=Instant::now(); st.gen+=1; let gen=st.gen; drop(s);
     let gg=g.clone(); let ch=ch.unwrap();
     log(g,format!("[{}] 启动翻译{}",ch.name,if keep_stale{"（保留旧列表秒开）"}else{""}));
     std::thread::spawn(move||pipeline(gg,ch,gen,keep_stale));
     Ensure::Running
   }
 }
}
fn main(){
 std::fs::create_dir_all(format!("{}/ch",data_dir())).ok();
 let g:G=Arc::new(Mutex::new(load())); asr_semaphore().set_limit(g.lock().unwrap().asrmax); save(&g);
 let port=std::env::var("PORT").unwrap_or("8080".into());
 let server=tiny_http::Server::http(format!("0.0.0.0:{}",port)).unwrap();
 // One thread per request: single-threaded loop blocked playlist/segment/UI
 // behind a slow download or the up-to-30s cold-start playlist wait.
 for req in server.incoming_requests(){let gg=g.clone();std::thread::spawn(move||handle(req,gg));}
}

fn base64_decode(s:&str)->String{
 let t:Vec<u8>=s.bytes().filter(|b|b.is_ascii_alphanumeric()||*b==b'+'||*b==b'/').collect();
 let mut out=vec![];let mut buf=0u32;let mut bits=0;
 for c in t{let v=match c{b'A'..=b'Z'=>(c-b'A')as u32,b'a'..=b'z'=>(c-b'a'+26)as u32,b'0'..=b'9'=>(c-b'0'+52)as u32,b'+'=>62,_=>63};
  buf=(buf<<6)|v;bits+=6;if bits>=8{bits-=8;out.push((buf>>bits)as u8);}}
 String::from_utf8_lossy(&out).into_owned()
}
// Public base URL for subscription/channel links.
// Behind a reverse proxy (DSM HTTPS 1243 -> container HTTP), the proxy
// sends X-Forwarded-Proto: https and the original Host (with port);
// generated links must then be https://host:1243/... so players keep
// using the encrypted entry. Direct LAN access (no forwarded proto)
// keeps the historical http://hostname:SUB_PORT form.
fn base_url(raw_host:&str,forwarded_proto:Option<&str>,sub_port:&str)->String{
 // First value only (proxies may append ", ..."), keep host[:port] as sent.
 let host=raw_host.split(',').next().unwrap_or("").trim();
 let host_ok=!host.is_empty()&&host.chars().all(|c|c.is_ascii_alphanumeric()||matches!(c,'.'|'-'|':'|'['|']'));
 let proto=forwarded_proto.unwrap_or("").split(',').next().unwrap_or("").trim().to_ascii_lowercase();
 if proto=="https"&&host_ok{
  return format!("https://{}",host);
 }
 let hostname=host.split(':').next().unwrap_or("").trim();
 let hostname=if hostname.is_empty(){"127.0.0.1"}else{hostname};
 format!("http://{}:{}",hostname,sub_port)
}
fn handle(mut req:tiny_http::Request,g:G){
  let full_url=req.url().to_string();
  let (url,query)=match full_url.split_once('?'){Some((a,b))=>(a.to_string(),b.to_string()),None=>(full_url.clone(),String::new())};
  let qparam=|name:&str|->String{
    for kv in query.split('&'){let mut it=kv.splitn(2,'=');
      if it.next().unwrap_or("")==name{return urldecode(it.next().unwrap_or(""));}}
    String::new()};
  let req_token=qparam("token");
  // Subscription token gate (default off). When on, /sub.m3u and /ch/*
  // (playlist + segments) require a valid, enabled, unexpired token.
  if url=="/sub.m3u"||url.starts_with("/ch/"){
    let (required,ok)={let s=g.lock().unwrap();
      (s.token_required,token_valid(&s.tokens,&req_token,now_secs()))};
    if required&&!ok{
      req.respond(tiny_http::Response::from_string("forbidden: valid token required").with_status_code(403)).ok(); return;
    }
  }

  // Admin auth: protect management page + /api/* only; /sub.m3u and /ch/* stay open.
  let protected=url=="/"||url=="/index.html"||url.starts_with("/api/");
  if protected{
    let hash={g.lock().unwrap().admin_hash.clone()};
    if !hash.is_empty(){
      let auth=req.headers().iter().find(|h|h.field.as_str().to_ascii_lowercase()=="authorization").map(|h|h.value.as_str().to_string()).unwrap_or_default();
      let ok=auth.strip_prefix("Basic ").map(|b|{
        use sha2::{Sha256,Digest};
        let dec=base64_decode(b.trim());
        let pw=dec.splitn(2,':').nth(1).unwrap_or("");
        format!("{:x}",Sha256::digest(pw.as_bytes()))==hash}).unwrap_or(false);
      if !ok{
        let h=tiny_http::Header::from_bytes(&b"WWW-Authenticate"[..],&b"Basic realm=\"admin\""[..]).unwrap();
        req.respond(tiny_http::Response::from_string("unauthorized").with_status_code(401).with_header(h)).ok(); return;
      }
    }
  }
  let header_val=|name:&str|req.headers().iter().find(|h|h.field.as_str().to_ascii_lowercase()==name).map(|h|h.value.as_str().to_string());
  let raw_host=header_val("x-forwarded-host").or_else(||header_val("host")).unwrap_or_default();
  let sub_port=std::env::var("SUB_PORT").unwrap_or("1239".into());
  let host=base_url(&raw_host,header_val("x-forwarded-proto").as_deref(),&sub_port);
  if url=="/"||url=="/index.html"{
   let (chs,epg_url,keys,fontsize,bottom,maxchars,res,idle,maxch,asrmax,logs,states,tokens,token_required,glossary,audio_pre,asr_model)={let s=g.lock().unwrap();
     (s.channels.clone(),s.epg_url.clone(),(!s.azure_key.is_empty(),s.azure_region.clone(),!s.tencent_id.is_empty()&&!s.tencent_key.is_empty(),!s.volc_ak.is_empty()&&!s.volc_sk.is_empty(),!s.niu_key.is_empty(),!s.aliyun_id.is_empty()&&!s.aliyun_secret.is_empty(),!s.huawei_ak.is_empty()&&!s.huawei_sk.is_empty()&&!s.huawei_project.is_empty(),s.huawei_project.clone(),s.huawei_region.clone(),!s.caiyun_token.is_empty(),!s.mymemory_email.is_empty(),!s.deepl_key.is_empty(),!s.admin_hash.is_empty()),s.fontsize,s.bottom,s.maxchars,s.res,s.idle,s.maxch,s.asrmax,s.log.join("\n"),
      s.states.iter().map(|(k,v)|(k.clone(),(v.running&&!v.dead,v.last_req.elapsed().as_secs()))).collect::<HashMap<_,_>>(),s.tokens.clone(),s.token_required,s.glossary.clone(),s.audio_pre,s.asr_model.clone())};
   let mut group_map:Vec<(String,String)>=vec![];
   for c in &chs{let (run,idle)=states.get(&c.id).cloned().unwrap_or((false,0));
     let status=if run{format!("翻译中（{}秒前有分片请求）",idle)}else{"待机".to_string()};
     let dot=if run{"#2ecc71"}else{"#888"};
     let tile=format!("<div class=tile><div class=tname>{}</div><div class=tsub>{} · {} · {}</div><div class=tstatus><span class=dot style=\"background:{} \"></span>{}</div><div class=btns><button class=bedit onclick=\"edit('{}')\">编辑</button><button class=bdel onclick=\"del('{}')\">删除</button></div></div>",
       c.name,match c.engine.as_str(){"qwen3"=>"Qwen3核显","sensevoice"=>"SenseVoice","whisper"=>"Whisper",_=>"识别自动"},c.lang,match c.tmode.as_str(){"local"=>"本地模型","google"=>"谷歌","azure"=>"微软","tencent"=>"腾讯","volc"=>"火山","niu"=>"小牛","aliyun"=>"阿里云","huawei"=>"华为云","caiyun"=>"彩云小译","mymemory"=>"MyMemory","deepl"=>"DeepL",_=>"在线自动"},dot,status,c.id,c.id); if let Some(e)=group_map.iter_mut().find(|e|e.0==c.group){e.1.push_str(&tile);}else{group_map.push((c.group.clone(),tile));}}
   let mut rows=String::new(); let mut gpages=String::new(); for (gi,(gname,tiles)) in group_map.iter().enumerate(){
     let count=chs.iter().filter(|c|&c.group==gname).count();
     rows.push_str(&format!("<div class=\"gcard\" onclick=\"openGroup({})\" oncontextmenu=\"return renameGroup(\'{}\')\" ontouchstart=\"lpStart(event,\'{}\')\" ontouchmove=\"lpMove(event)\" ontouchend=\"lpEnd()\" ontouchcancel=\"lpEnd()\"><div class=\"gname\">{}</div><div class=\"gcount\">{} 个频道 ›</div></div>",gi,gname,gname,gname,count));
     gpages.push_str(&format!("<div class=\"gpage\" id=\"grp{}\"><button class=\"bback\" onclick=\"closeGroup()\">‹ 返回分组</button><div class=\"sec\">{}</div><div class=\"grid\">{}</div></div>",gi,gname,tiles));}
   let group_opts:String=group_map.iter().map(|e|format!("<option value=\"{}\"></option>",e.0)).collect();
   let running_n=states.values().filter(|v|v.0).count();
   let (qmonth,qmap,qniu_today,qmm_today,qdeepl_total)=usage_current();
   let qu=|svc:&str|qmap.get(svc).cloned().unwrap_or(0);
   let eng_off={let s=g.lock().unwrap();s.engine_off.clone()};
   let qwrap=|svc:&str,card:String|if eng_off.iter().any(|x|x==svc){format!("<div style=\"opacity:.45;filter:grayscale(.8)\">{}</div>",card)}else{card};
   let mut qcards=String::new();
   if keys.0{qcards.push_str(&qwrap("azure",quota_card("微软翻译",qu("azure"),QUOTA_LIMIT,"本月","")));}
   if keys.3{qcards.push_str(&qwrap("volc",quota_card("火山翻译",qu("volc"),QUOTA_LIMIT,"本月","")));}
   if keys.5{qcards.push_str(&qwrap("aliyun",quota_card("阿里云翻译",qu("aliyun"),MILLION_LIMIT,"本月","")));}
   if keys.6{qcards.push_str(&qwrap("huawei",quota_card("华为云翻译",qu("huawei"),MILLION_LIMIT,"本月","；华为云 NLP 已公告下线，以官网为准")));}
   if keys.9{qcards.push_str(&qwrap("caiyun",quota_card("彩云小译",qu("caiyun"),MILLION_LIMIT,"本月","；新用户赠送 100 万字有效期 1 个月，以官网为准")));}
   if keys.11{qcards.push_str(&qwrap("deepl",quota_card("DeepL 翻译",qdeepl_total,MILLION_LIMIT,"累计","；新注册总量 100 万字不重置，上下文不计费")));}
   qcards.push_str(&qwrap("mymemory",quota_card("MyMemory",qmm_today,if keys.10{MYMEMORY_DAY_LIMIT}else{5_000},"今日",if keys.10{"；已填邮箱，每天 5 万字免费"}else{"；未填邮箱，每天 5 千字免费，密钥页填邮箱升到 5 万"})));
   if keys.2{qcards.push_str(&qwrap("tencent",tencent_card(qu("tencent"))));}
   if keys.4{qcards.push_str(&qwrap("niu",quota_card("小牛翻译",qniu_today,NIU_DAY_LIMIT,"今日",&format!("；本月累计 {} 字符",fmt_num(qu("niu"))))));}
   if !keys.0&&!keys.3&&!keys.5&&!keys.6&&!keys.9&&!keys.11&&!keys.2&&!keys.4{qcards.push_str("<div class=\"quota\"><div class=\"qsub\">密钥页填写密钥后，这里显示对应服务的额度计数（微软/火山每月 200 万字免费，阿里云/华为云/彩云每月 100 万字免费，DeepL 总量 100 万字，腾讯按量计费，小牛每天 20 万字免费）</div></div>");}
   let quota_html=format!("<div class=\"sec\">翻译额度（{}）</div><div class=\"quotas\">{}</div>",qmonth,qcards);
   let now=now_secs();
   let mut token_rows=String::new();
   for t in &tokens{
     let exp=if t.expires==0{"无限期".to_string()}
       else if t.expires<=now{"已过期".to_string()}
       else{format!("剩余约{}天",(t.expires-now+86399)/86400)};
     token_rows.push_str(&format!("<div class=\"row\"><div class=\"rmid\"><b>{}</b> <span class=\"rsub\">{}… · {} · {}</span></div><button class=\"bedit\" onclick=\"tokToggle('{}')\">{}</button><button class=\"bdel\" onclick=\"tokDel('{}')\">删除</button></div>",
       t.name,t.prefix,exp,if t.enabled{"启用中"}else{"已停用"},t.id,if t.enabled{"停用"}else{"启用"},t.id));
   }
   if token_rows.is_empty(){token_rows="<div class=\"status\">暂无 Token，先新建一个再开启校验。</div>".to_string();}
   let token_panel=format!("<div class=\"sec\">订阅 Token</div><div class=\"panel\"><label>Token 校验（开启后订阅/频道/分片链接必须带有效 token）</label><select id=\"tokreq\" onchange=\"tokRequired(this.value)\"><option value=\"0\"{}>关闭（现有链接不变）</option><option value=\"1\"{}>开启</option></select>{}<input type=\"text\" id=\"tokname\" placeholder=\"Token 名称（如：电视 / 手机 / 分享）\"><select id=\"tokdays\"><option value=\"1\">有效期 1 天</option><option value=\"7\">有效期 7 天</option><option value=\"30\" selected>有效期 30 天</option><option value=\"90\">有效期 90 天</option><option value=\"0\">无限期</option></select><button class=\"bmain\" onclick=\"tokAdd()\">新建 Token</button><div class=\"status\">新建后完整订阅链接只显示一次，请立即复制保存；列表里只显示前 6 位。开启校验后 Threadfin/播放器要换成带 token 的订阅链接。</div></div>",
     if token_required{""}else{" selected"},if token_required{" selected"}else{""},token_rows);
   let sel_res=|v:u32|if v==res{" selected"}else{""};
   let st=|b:bool|if b{"已设置"}else{"未设置"};
   let cls=|b:bool|if b{" on"}else{""};
   let (azst,tcst,vcst,nust,alst,hwst,cyst,dlst,adst)=(st(keys.0),st(keys.2),st(keys.3),st(keys.4),st(keys.5),st(keys.6),st(keys.9),st(keys.11),st(keys.12));
   let (azcls,tccls,vccls,nucls,alcls,hwcls,cycls,dlcls,adcls)=(cls(keys.0),cls(keys.2),cls(keys.3),cls(keys.4),cls(keys.5),cls(keys.6),cls(keys.9),cls(keys.11),cls(keys.12));
   let mmst=if keys.10{"已填写"}else{"未填写"}; let mmcls=cls(keys.10);
   let engine_rows={let (ord,off)={let s=g.lock().unwrap();(s.engine_order.clone(),s.engine_off.clone())};
    let configured=|svc:&str|match svc{"google"|"mymemory"=>true,"azure"=>keys.0,"tencent"=>keys.2,"volc"=>keys.3,"niu"=>keys.4,"aliyun"=>keys.5,"huawei"=>keys.6,"caiyun"=>keys.9,"deepl"=>keys.11,_=>false};
    let mut out=String::new();
    for svc in &ord{let (name,ico,color)=engine_meta(svc);let on=!off.contains(svc);let conf=configured(svc);
     let stat=if !on{"已关闭".to_string()}else if svc=="google"{"免密钥".to_string()}else if svc=="mymemory"{mmst.to_string()}else{st(conf).to_string()};
     out.push_str(&format!("<div class=\"krow{} engrow\" data-svc=\"{}\" style=\"--kc:{}\"><button class=\"kmain\" onclick=\"openKey('k-{}')\"><span class=\"kico\">{}</span><span class=\"kname\">{}<span class=\"kfree\">{}</span></span><span class=\"kstat{}\">{}</span></button><button class=\"kmove\" onclick=\"engMove(this,-1)\" title=\"上移\">↑</button><button class=\"kmove\" onclick=\"engMove(this,1)\" title=\"下移\">↓</button><label class=\"switch\"><input type=\"checkbox\"{} onchange=\"engToggle(this)\"><span></span></label></div>",
      if conf&&on{" on"}else{""},svc,color,svc,ico,name,engine_free_note(svc),if conf&&on{" on"}else{""},stat,if on{" checked"}else{""}));}
    out};
   let glossary_esc=glossary.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;");
   let audio_pre_sel=if audio_pre{" selected"}else{""};
   let audio_pre_off_sel=if audio_pre{""}else{" selected"};
   let asr_sv_sel=if asr_model=="qwen3"{""}else{" selected"};
   let asr_qw_sel=if asr_model=="qwen3"{" selected"}else{""};
   let html=format!(r#"<!DOCTYPE html><html lang="zh"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover"><title>实时翻译</title><link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 128 128'%3E%3Cdefs%3E%3ClinearGradient id='g' x1='0' y1='0' x2='1' y2='1'%3E%3Cstop offset='0' stop-color='%232563eb'/%3E%3Cstop offset='.55' stop-color='%234f46e5'/%3E%3Cstop offset='1' stop-color='%238b5cf6'/%3E%3C/linearGradient%3E%3C/defs%3E%3Crect x='4' y='4' width='120' height='120' rx='28' fill='url(%23g)'/%3E%3Cpath d='M30 24 h44 a14 14 0 0 1 14 14 v22 a14 14 0 0 1 -14 14 H48 l-16 14 v-14 h-2 a14 14 0 0 1 -14 -14 V38 a14 14 0 0 1 14 -14 Z' fill='%23fff'/%3E%3Ctext x='52' y='63' font-family='sans-serif' font-size='36' font-weight='700' fill='%232563eb' text-anchor='middle'%3E%E6%96%87%3C/text%3E%3Cpath d='M62 62 h36 a14 14 0 0 1 14 14 v16 a14 14 0 0 1 -14 14 h-4 v12 l-15 -12 H62 a14 14 0 0 1 -14 -14 V76 a14 14 0 0 1 14 -14 Z' fill='%23dbeafe'/%3E%3Ctext x='80' y='97' font-family='sans-serif' font-size='32' font-weight='700' fill='%237c3aed' text-anchor='middle'%3EA%3C/text%3E%3C/svg%3E"><style>
*{{box-sizing:border-box}}body{{font-family:-apple-system,sans-serif;margin:0;background:#0f1420;color:#eef2f7;padding:20px 16px 110px}}
.brand{{display:flex;align-items:center;gap:12px;margin:6px 0 4px}}.brand svg{{width:46px;height:46px;flex:none;border-radius:12px;box-shadow:0 6px 18px rgba(79,70,229,.45)}}
h1{{font-size:28px;margin:0}}.sub{{color:#93a7c9;font-size:13px;word-break:break-all}}.sub a{{color:#4da3ff}}
.sec{{font-size:17px;font-weight:700;margin:8px 0 12px}}
.page{{display:none}}.page.on{{display:block}}
.row{{display:flex;align-items:center;gap:12px;background:#182238;border-radius:16px;padding:14px;margin:10px 0}}
.avatar{{width:44px;height:44px;flex:none;border-radius:12px;background:linear-gradient(135deg,#3b82f6,#8b5cf6);display:flex;align-items:center;justify-content:center;font-weight:700;font-size:18px}}
.row:nth-child(even) .avatar{{background:linear-gradient(135deg,#10b981,#0ea5e9)}}
.rmid{{flex:1;min-width:0}}.rsub{{color:#93a7c9;font-size:12px;margin-top:2px}}
.dot{{width:11px;height:11px;flex:none;border-radius:50%}}
button{{padding:13px 16px;border:0;border-radius:13px;font-size:15px;font-weight:600;cursor:pointer}}
.bedit{{background:#2563eb;color:#fff}}.bdel{{background:rgba(255,90,120,.15);color:#ff9db1}}
.bmain{{background:#2563eb;color:#fff;width:100%;padding:16px;font-size:16px;margin-top:8px}}
.panel{{background:#182238;border-radius:18px;padding:18px;margin:10px 0}}
input[type=text],input[type=password],select,textarea{{width:100%;padding:15px;margin:6px 0;border-radius:12px;border:1px solid #2c3d5f;background:#0f1830;color:#eef2f7;font-size:16px}}textarea{{min-height:180px;font-size:14px;line-height:1.6}}
label{{display:block;margin:16px 0 4px;color:#c6d4ea}}label b{{float:right;color:#4da3ff}}
input[type=range]{{width:100%;height:36px;accent-color:#2563eb}}
.status{{color:#93a7c9;font-size:13px;margin:8px 0}}
pre{{background:#0a0f1c;color:#9fb4d0;border-radius:16px;padding:14px;white-space:pre-wrap;font-size:12px;max-height:60vh;overflow:auto}}
.stats{{display:grid;grid-template-columns:1fr 1fr 1fr;gap:10px;margin:16px 0}}
.stat{{background:#182238;border-radius:16px;padding:14px;text-align:center}}
.stat.dark{{background:#2563eb;color:#fff}}.stat .n{{font-size:24px;font-weight:700}}.stat .l{{font-size:12px;color:#93a7c9}}
.stat.dark .l{{color:#bfdbfe}}
.grid{{display:grid;grid-template-columns:1fr 1fr;gap:10px}}
.tile{{background:linear-gradient(160deg,#2563eb,#1e40af);color:#fff;border-radius:18px;padding:16px}}
.tile:nth-child(even){{background:linear-gradient(160deg,#059669,#065f46)}}
.tname{{font-size:17px;font-weight:700;word-break:break-all}}.tsub{{font-size:12px;opacity:.85;margin-top:6px}}
.tstatus{{font-size:13px;margin:14px 0 12px}}.btns{{display:flex;gap:8px}}
.tile .bedit{{background:rgba(255,255,255,.92);color:#1e40af;flex:1}}.tile .bdel{{background:rgba(0,0,0,.25);color:#fff;flex:1}}
.grow{{display:flex;gap:12px;overflow-x:auto;padding:4px 2px 12px}}
.gcard{{flex:0 0 42%;aspect-ratio:1;border-radius:24px;padding:18px;cursor:pointer;display:flex;flex-direction:column;justify-content:center;align-items:center;text-align:center;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none;touch-action:pan-x}}
.gcard:nth-child(4n+1){{background:linear-gradient(160deg,#1d4ed8,#172554)}}
.gcard:nth-child(4n+2){{background:linear-gradient(160deg,#0f766e,#042f2e)}}
.gcard:nth-child(4n+3){{background:linear-gradient(160deg,#7c3aed,#2e1065)}}
.gcard:nth-child(4n){{background:linear-gradient(160deg,#b45309,#451a03)}}
.gname{{font-size:20px;font-weight:700}}.gcount{{color:#93a7c9;font-size:13px;margin-top:6px}}
.quotas{{display:grid;grid-template-columns:1fr;gap:10px;margin:0 0 16px}}
.quota{{background:#182238;border-radius:16px;padding:14px 16px}}
.qhead{{display:flex;justify-content:space-between;align-items:baseline;font-weight:700;font-size:15px}}
.qnum{{font-size:13px;color:#93a7c9}}
.qbar{{height:10px;background:#0f1830;border-radius:6px;margin:10px 0 8px;overflow:hidden}}
.qfill{{height:100%;border-radius:6px}}
.qsub{{font-size:12px;color:#93a7c9}}
.gpage{{display:none}}.bback{{background:#182238;color:#4da3ff;margin:10px 0}}
.tabbar{{position:fixed;left:0;right:0;bottom:0;z-index:999;box-shadow:0 -2px 12px rgba(0,0,0,.4);background:#0a0f1c;display:flex;text-align:center;padding:10px 8px calc(10px + env(safe-area-inset-bottom));z-index:9}}
.tab{{flex:1;color:#93a7c9;font-size:12px;cursor:pointer}}.tab .ic{{font-size:21px;display:block}}.tab.on{{color:#4da3ff}}

.klist{{background:#182238;border-radius:18px;padding:6px 16px;margin:10px 0}}
.krow{{display:flex;align-items:center;gap:10px;width:100%;background:none;color:#eef2f7;padding:13px 2px;border-bottom:1px solid #243354;border-radius:0;text-align:left;font-size:16px}}
.krow:last-child{{border-bottom:0}}
.kname{{flex:1;font-weight:600}}
.kstat{{font-size:13px;color:#93a7c9;font-weight:400}}
.kstat.on{{color:#22c55e}}
.karr{{color:#5b729c;font-size:20px;line-height:1}}
.kmodal{{display:none;position:fixed;inset:0;z-index:1000;background:rgba(4,8,16,.72)}}
.kmodal.on{{display:flex;align-items:flex-end;justify-content:center}}
.ksheet{{background:#182238;width:100%;max-width:560px;max-height:88dvh;overflow-y:auto;-webkit-overflow-scrolling:touch;border-radius:22px 22px 0 0;padding:18px 18px calc(18px + env(safe-area-inset-bottom))}}
@media(min-width:640px){{.kmodal.on{{align-items:center}}.ksheet{{border-radius:22px;margin:16px}}}}
.khead{{display:flex;align-items:center;justify-content:space-between;font-size:18px;font-weight:700;margin-bottom:4px}}
.kx{{background:#243354;color:#c6d4ea;width:38px;height:38px;padding:0;border-radius:50%;font-size:20px;line-height:1}}
.ksheet label:first-of-type{{margin-top:8px}}
.kbtns{{display:flex;gap:10px;margin-top:16px}}
.bcancel{{flex:1;background:#243354;color:#c6d4ea;padding:16px;font-size:16px}}
.bsave{{flex:2;background:#2563eb;color:#fff;padding:16px;font-size:16px}}
.kico{{width:36px;height:36px;flex:none;border-radius:11px;background:var(--kc,#2563eb);color:#fff;display:flex;align-items:center;justify-content:center;font-size:16px;font-weight:700}}
.krow:not(.on) .kico{{filter:grayscale(.75);opacity:.45}}
.krow:not(.on) .kname{{color:#a9b8cf}}
.krow{{position:relative}}
.krow::before{{content:"";position:absolute;left:-16px;top:12px;bottom:12px;width:4px;border-radius:3px;background:var(--kc,#2563eb)}}
.krow:not(.on)::before{{opacity:.35}}
.ksheet{{border-top:4px solid var(--kc,#2563eb)}}
.kmain{{display:flex;align-items:center;gap:10px;flex:1;min-width:0;background:none;color:#eef2f7;padding:0;text-align:left;font-size:16px}}
.kfree{{display:block;font-size:12px;color:#93a7c9;font-weight:400;margin-top:2px}}
.kmove{{background:#243354;color:#c6d4ea;width:34px;height:34px;padding:0;border-radius:10px;font-size:16px;flex:none}}
.switch{{position:relative;width:48px;height:28px;flex:none;margin:0}}
.switch input{{opacity:0;width:0;height:0}}
.switch span{{position:absolute;inset:0;background:#243354;border-radius:999px;transition:.2s;cursor:pointer}}
.switch span::before{{content:"";position:absolute;left:3px;top:3px;width:22px;height:22px;border-radius:50%;background:#93a7c9;transition:.2s}}
.switch input:checked+span{{background:#2563eb}}
.switch input:checked+span::before{{transform:translateX(20px);background:#fff}}
.khead span{{color:color-mix(in srgb,var(--kc,#4da3ff) 62%,#fff)}}
.bsave{{background:var(--kc,#2563eb)}}

</style></head><body>
<div class="brand"><svg viewBox='0 0 128 128' role='img' aria-label='translate logo'><defs><linearGradient id='lg' x1='0' y1='0' x2='1' y2='1'><stop offset='0' stop-color='#2563eb'/><stop offset='.55' stop-color='#4f46e5'/><stop offset='1' stop-color='#8b5cf6'/></linearGradient></defs><rect x='4' y='4' width='120' height='120' rx='28' fill='url(#lg)'/><path d='M30 24 h44 a14 14 0 0 1 14 14 v22 a14 14 0 0 1 -14 14 H48 l-16 14 v-14 h-2 a14 14 0 0 1 -14 -14 V38 a14 14 0 0 1 14 -14 Z' fill='#fff'/><text x='52' y='63' font-family='sans-serif' font-size='36' font-weight='700' fill='#2563eb' text-anchor='middle'>文</text><path d='M62 62 h36 a14 14 0 0 1 14 14 v16 a14 14 0 0 1 -14 14 h-4 v12 l-15 -12 H62 a14 14 0 0 1 -14 -14 V76 a14 14 0 0 1 14 -14 Z' fill='#dbeafe'/><text x='80' y='97' font-family='sans-serif' font-size='32' font-weight='700' fill='#7c3aed' text-anchor='middle'>A</text></svg><h1>实时翻译</h1></div><div class="sub">订阅：<a href="/sub.m3u">{}/sub.m3u</a></div>
<div class="page on" id="pg-ch"><div class="stats"><div class="stat dark"><div class="n">{}</div><div class="l">频道</div></div><div class="stat"><div class="n" style="color:#22c55e">{}</div><div class="l">翻译中</div></div><div class="stat"><select id="res2" onchange="setRes(this.value)" style="background:transparent;border:none;color:#eef2f7;font-size:20px;font-weight:700;text-align:center;width:100%;padding:0"><option value="0"{}>自动</option><option value="360"{}>360p</option><option value="540"{}>540p</option><option value="720"{}>720p</option><option value="1080"{}>1080p</option></select><div class="l">输出分辨率</div></div></div>
{}
<div class="grow" id="grow">{}</div>{}
<div class="sec">添加 / 编辑频道</div><div class="panel">
<input type="hidden" id="cid"><input type="text" id="name" placeholder="频道名"><input type="text" id="logo" placeholder="频道图标链接（可空）"><label>tvg-id（节目单ID，可空：留空按频道名自动生成对齐统一EPG，填了用填的）</label><input type="text" id="tvgid" placeholder="tvg-id，如 频道A / NEWSCHANNEL"><input type="text" id="src" placeholder="HLS 链接 m3u8">
<select id="lang"><option value="auto">源语言：自动</option><option value="yue">粤语→普通话（微软）</option><option value="en">英语（谷歌）</option><option value="ja">日语</option><option value="ko">韩语</option><option value="fr">法语</option><option value="de">德语</option><option value="es">西班牙语</option></select>
<label>识别引擎<span class="kfree">单独控制本频道，优先于设置页统一控制</span></label><select id="engine"><option value="auto">识别：自动（跟随设置页默认）</option><option value="sensevoice">SenseVoice（中英日韩粤，CPU）</option><option value="qwen3">Qwen3-ASR 核显 GPU（更准，不可用自动回退 SenseVoice）</option><option value="whisper">Whisper（99语言）</option></select>
<select id="tmode"><option value="online">翻译方式：在线自动（微软→火山→阿里→华为→彩云→DeepL→MyMemory→谷歌→腾讯→小牛，粤语只走支持的）</option><option value="google">在线：谷歌（适合英/日/韩/法/德/西等外语，不支持粤语，免费）</option><option value="azure">在线：微软（适合粤语→普通话，也支持外语，200万字/月免费）</option><option value="tencent">在线：腾讯（适合粤语→普通话备用，外语也可）</option><option value="volc">在线：火山引擎（适合外语，200万字/月免费，需填AK/SK）</option><option value="niu">在线：小牛翻译（适合外语，20万字/天免费，需填APIKEY）</option><option value="aliyun">在线：阿里云（支持粤语→普通话和外语，100万字/月免费，需填AccessKey）</option><option value="huawei">在线：华为云（英译中，100万字/月免费，需填AK/SK/项目ID；NLP已公告下线）</option><option value="caiyun">在线：彩云小译（英/日译中，不支持粤语，需填Token）</option><option value="deepl">在线：DeepL（支持粤语和外语，上下文不计费，需填Auth Key）</option><option value="mymemory">在线：MyMemory（免密钥，填邮箱5万字/天，不支持粤语）</option><option value="local">翻译方式：本地模型（粤语词典转换，不联网；英文保留原文）</option></select>
<input type="text" id="group" list="grouplist" placeholder="分组（选已有或输入新分组名）"><datalist id="grouplist">{}</datalist>
<button class="bmain" onclick="add()">保存频道</button></div>
</div><div class="page" id="pg-sub"><div class="sec">字幕与播放设置</div><div class="panel">
<label>输出分辨率（自动=按实测网速升降档，所有频道统一规则）</label><select id="res"><option value="0"{}>自动（按网速）</option><option value="360"{}>360p 最流畅</option><option value="540"{}>540p 推荐</option><option value="720"{}>720p</option><option value="1080"{}>1080p 吃CPU</option></select>
<label>字幕大小（20–150） <b id="fsv">{}</b></label><input type="range" min="20" max="150" value="{}" id="fs">
<label>距底部 <b id="btv">{}</b></label><input type="range" min="10" max="300" value="{}" id="bt">
<label>字幕长度（字） <b id="mcv">{}</b></label><input type="range" min="10" max="60" value="{}" id="mc">
<label>无人观看停止（秒） <b id="idv">{}</b></label><input type="range" min="5" max="600" step="5" value="{}" id="idle">
<label>同时翻译频道数 <b id="mxv">{}</b></label><input type="range" min="1" max="4" value="{}" id="maxch">
<label>同时识别频道数 <b id="asv">{}</b></label><input type="range" min="1" max="4" value="{}" id="asrmax">
<label>识别前音频预处理（降噪+音量均衡，提升识别准确度）</label><select id="audiopre"><option value="1"{audio_pre_sel}>开启（推荐）</option><option value="0"{audio_pre_off_sel}>关闭</option></select>
<label>默认识别模型<span class="kfree">统一控制：频道选自动时跟随此设置</span></label><select id="asrmodel"><option value="sensevoice"{asr_sv_sel}>SenseVoice（CPU，默认）</option><option value="qwen3"{asr_qw_sel}>Qwen3-ASR 核显 GPU（更准）</option></select>
<button class="bmain" onclick="setStyle()">应用设置</button></div>
<div class="sec">专有名词表</div><div class="panel"><label>每行一条：原文或错误译法=固定译法，多个写法用 | 分隔。翻译后强制替换，如 Foo|Bar=示例译法。清空保存即停用。</label><textarea id="glossary">{glossary_esc}</textarea><button class="bmain" onclick="setGlossary()">保存词表</button><button class="bcancel" style="width:100%;margin-top:8px" onclick="resetGlossary()">恢复内置默认词表</button></div>{token_panel}
<div class="sec">EPG 节目单地址</div><div class="panel"><label>所有节目统一从这个地址拿节目单（订阅头部 x-tvg-url），支持 .xml 和 .xml.gz，留空不输出</label><input type="text" id="epgurl" value="{epg_url}" placeholder="https://…/epg.xml 或 https://…/epg.xml.gz"><button class="bmain" onclick="setEpg()">保存 EPG 地址</button></div>

</div><div class="page" id="pg-key"><div class="sec">翻译密钥</div><div class="klist">
{engine_rows}
<button class="krow{adcls}" style="--kc:#6b7686" onclick="openKey('k-admin')"><span class="kico">密</span><span class="kname">管理员密码</span><span class="kstat{adcls}">{adst}</span><span class="karr">›</span></button>
</div><div class="status">顺序就是故障切换顺序：排第一的优先，失败自动切下一个。用 ↑↓ 调整顺序，开关关闭的平台不参与翻译。点平台名填写密钥。密钥只存服务器本地，请用 https 打开本页。</div>
<div class="kmodal" id="k-azure" style="--kc:#1f9cf0" data-api="/api/style" onclick="if(event.target===this)closeKey(this)"><div class="ksheet"><div class="khead"><span>微软 Azure</span><button class="kx" onclick="closeKey(this.closest('.kmodal'))">×</button></div><label>Azure 密钥 <b>{azst}</b></label><input type="password" data-k="azure_key" placeholder="留空不改"><label>区域</label><input type="text" data-k="azure_region" value="{azrg}"><div class="status">微软翻译每月 200 万字免费，支持粤语→普通话和外语；超额后自动切备用服务。</div><div class="kbtns"><button class="bcancel" onclick="closeKey(this.closest('.kmodal'))">取消</button><button class="bsave" onclick="saveKey(this)">保存</button></div></div></div>
<div class="kmodal" id="k-tencent" style="--kc:#00a6a6" data-api="/api/style" onclick="if(event.target===this)closeKey(this)"><div class="ksheet"><div class="khead"><span>腾讯云</span><button class="kx" onclick="closeKey(this.closest('.kmodal'))">×</button></div><label>SecretId <b>{tcst}</b></label><input type="password" data-k="tencent_id" placeholder="留空不改"><label>SecretKey</label><input type="password" data-k="tencent_key" placeholder="留空不改"><div class="status">腾讯机器翻译，支持粤语→普通话；免费资源包已停发，按量计费。</div><div class="kbtns"><button class="bcancel" onclick="closeKey(this.closest('.kmodal'))">取消</button><button class="bsave" onclick="saveKey(this)">保存</button></div></div></div>
<div class="kmodal" id="k-volc" style="--kc:#f04e23" data-api="/api/style" onclick="if(event.target===this)closeKey(this)"><div class="ksheet"><div class="khead"><span>火山引擎</span><button class="kx" onclick="closeKey(this.closest('.kmodal'))">×</button></div><label>AK <b>{vcst}</b></label><input type="password" data-k="volc_ak" placeholder="留空不改"><label>SK</label><input type="password" data-k="volc_sk" placeholder="留空不改"><div class="status">火山引擎机器翻译，每月前 200 万字免费，超额后付费；适合外语。</div><div class="kbtns"><button class="bcancel" onclick="closeKey(this.closest('.kmodal'))">取消</button><button class="bsave" onclick="saveKey(this)">保存</button></div></div></div>
<div class="kmodal" id="k-niu" style="--kc:#2f9e44" data-api="/api/style" onclick="if(event.target===this)closeKey(this)"><div class="ksheet"><div class="khead"><span>小牛翻译</span><button class="kx" onclick="closeKey(this.closest('.kmodal'))">×</button></div><label>APIKEY <b>{nust}</b></label><input type="password" data-k="niu_key" placeholder="留空不改"><div class="status">小牛翻译每天 20 万字免费；适合外语。</div><div class="kbtns"><button class="bcancel" onclick="closeKey(this.closest('.kmodal'))">取消</button><button class="bsave" onclick="saveKey(this)">保存</button></div></div></div>
<div class="kmodal" id="k-aliyun" style="--kc:#e8590c" data-api="/api/style" onclick="if(event.target===this)closeKey(this)"><div class="ksheet"><div class="khead"><span>阿里云</span><button class="kx" onclick="closeKey(this.closest('.kmodal'))">×</button></div><label>AccessKeyId <b>{alst}</b></label><input type="password" data-k="aliyun_id" placeholder="留空不改"><label>AccessKeySecret</label><input type="password" data-k="aliyun_secret" placeholder="留空不改"><div class="status">阿里云机器翻译通用版，每月 100 万字免费，超额计费；支持粤语→普通话。</div><div class="kbtns"><button class="bcancel" onclick="closeKey(this.closest('.kmodal'))">取消</button><button class="bsave" onclick="saveKey(this)">保存</button></div></div></div>
<div class="kmodal" id="k-huawei" style="--kc:#d90429" data-api="/api/style" onclick="if(event.target===this)closeKey(this)"><div class="ksheet"><div class="khead"><span>华为云</span><button class="kx" onclick="closeKey(this.closest('.kmodal'))">×</button></div><label>AK <b>{hwst}</b></label><input type="password" data-k="huawei_ak" placeholder="留空不改"><label>SK</label><input type="password" data-k="huawei_sk" placeholder="留空不改"><label>项目ID</label><input type="text" data-k="huawei_project" value="{hwpj}"><label>区域</label><input type="text" data-k="huawei_region" value="{hwrg}"><div class="status">华为云机器翻译，每月 100 万字免费；只支持英译中。注意：华为云 NLP 服务已公告下线，可能无法开通。</div><div class="kbtns"><button class="bcancel" onclick="closeKey(this.closest('.kmodal'))">取消</button><button class="bsave" onclick="saveKey(this)">保存</button></div></div></div>
<div class="kmodal" id="k-caiyun" style="--kc:#9333ea" data-api="/api/style" onclick="if(event.target===this)closeKey(this)"><div class="ksheet"><div class="khead"><span>彩云小译</span><button class="kx" onclick="closeKey(this.closest('.kmodal'))">×</button></div><label>Token <b>{cyst}</b></label><input type="password" data-k="caiyun_token" placeholder="留空不改"><div class="status">彩云小译英/日译中，不支持粤语；新用户赠送 100 万字（有效期 1 个月），以官网为准。</div><div class="kbtns"><button class="bcancel" onclick="closeKey(this.closest('.kmodal'))">取消</button><button class="bsave" onclick="saveKey(this)">保存</button></div></div></div>
<div class="kmodal" id="k-deepl" style="--kc:#4c5fd5" data-api="/api/style" onclick="if(event.target===this)closeKey(this)"><div class="ksheet"><div class="khead"><span>DeepL</span><button class="kx" onclick="closeKey(this.closest('.kmodal'))">×</button></div><label>Auth Key <b>{dlst}</b></label><input type="password" data-k="deepl_key" placeholder="留空不改"><div class="status">DeepL 支持粤语和外语，上下文不计费；新注册总量 100 万字不重置，key 以 :fx 结尾自动走免费版接口。</div><div class="kbtns"><button class="bcancel" onclick="closeKey(this.closest('.kmodal'))">取消</button><button class="bsave" onclick="saveKey(this)">保存</button></div></div></div>
<div class="kmodal" id="k-mymemory" style="--kc:#0891b2" data-api="/api/style" onclick="if(event.target===this)closeKey(this)"><div class="ksheet"><div class="khead"><span>MyMemory</span><button class="kx" onclick="closeKey(this.closest('.kmodal'))">×</button></div><label>邮箱（可选） <b>{mmst}</b></label><input type="text" data-k="mymemory_email" placeholder="留空不改；填邮箱每天 5 万字，不填 5 千字"><div class="status">MyMemory 免密钥，不支持粤语；填邮箱每天 5 万字免费，不填 5 千字。</div><div class="kbtns"><button class="bcancel" onclick="closeKey(this.closest('.kmodal'))">取消</button><button class="bsave" onclick="saveKey(this)">保存</button></div></div></div>
<div class="kmodal" id="k-google" style="--kc:#4285f4" data-api="/api/style" onclick="if(event.target===this)closeKey(this)"><div class="ksheet"><div class="khead"><span>谷歌</span><button class="kx" onclick="closeKey(this.closest('.kmodal'))">×</button></div><div class="status">谷歌免费接口无需密钥，无额度保证，可能限流；不支持粤语。用开关控制是否参与翻译，↑↓ 调整顺序。</div><div class="kbtns"><button class="bsave" onclick="closeKey(this.closest('.kmodal'))">知道了</button></div></div></div>
<div class="kmodal" id="k-admin" style="--kc:#6b7686" data-api="/api/setpass" onclick="if(event.target===this)closeKey(this)"><div class="ksheet"><div class="khead"><span>管理员密码</span><button class="kx" onclick="closeKey(this.closest('.kmodal'))">×</button></div><label>设置 / 修改密码（至少4位） <b>{adst}</b></label><input type="password" data-k="pw" placeholder="新密码"><div class="status">设置后打开管理页需输密码（浏览器可记住）；订阅和播放不受影响。</div><div class="kbtns"><button class="bcancel" onclick="closeKey(this.closest('.kmodal'))">取消</button><button class="bsave" onclick="saveKey(this)">保存</button></div></div></div>
</div><div class="page" id="pg-log"><div class="sec">日志</div><pre>{}</pre>
<script>
function $(i){{return document.getElementById(i)}}
function edit(id){{fetch('/api/get?id='+id).then(r=>r.json()).then(c=>{{$('cid').value=c.id;$('name').value=c.name;$('logo').value=c.logo;$('tvgid').value=c.tvg_id||'';$('src').value=c.src;$('engine').value=c.engine;$('lang').value=c.lang||'auto';$('tmode').value=c.tmode||'online';$('group').value=c.group||'';tab('pg-ch',document.querySelector('.tab'));document.getElementById('name').scrollIntoView()}})}}
function add(){{let api=$('cid').value?'/api/edit?id='+$('cid').value+'&':'/api/add?';fetch(api+'name='+encodeURIComponent($('name').value)+'&logo='+encodeURIComponent($('logo').value)+'&tvg_id='+encodeURIComponent($('tvgid').value)+'&src='+encodeURIComponent($('src').value)+'&engine='+$('engine').value+'&lang='+$('lang').value+'&tmode='+$('tmode').value+'&group='+encodeURIComponent($('group').value)).then(()=>location.reload())}}
function del(id){{if(confirm('删除这个频道？'))fetch('/api/del?id='+id).then(()=>location.reload())}}
function openKey(id){{document.getElementById(id).classList.add('on')}}
function engSave(){{let rows=[...document.querySelectorAll('.engrow')];let order=rows.map(r=>r.dataset.svc).join(',');let off=rows.filter(r=>!r.querySelector('input[type=checkbox]').checked).map(r=>r.dataset.svc).join(',');fetch('/api/engines',{{method:'POST',headers:{{'Content-Type':'application/x-www-form-urlencoded'}},body:'order='+encodeURIComponent(order)+'&off='+encodeURIComponent(off)}}).then(r=>r.text()).then(t=>{{if(t!=='ok')alert(t);sessionStorage.setItem('tab','pg-key');location.reload()}})}}
function engMove(btn,dir){{let row=btn.closest('.engrow');let sib=dir<0?row.previousElementSibling:row.nextElementSibling;if(!sib||!sib.classList.contains('engrow'))return;if(dir<0)row.parentNode.insertBefore(row,sib);else row.parentNode.insertBefore(sib,row);engSave()}}
function engToggle(cb){{let rows=[...document.querySelectorAll('.engrow')];if(rows.filter(r=>r.querySelector('input[type=checkbox]').checked).length===0){{cb.checked=true;alert('至少保留一个翻译引擎开启');return}}engSave()}}
function closeKey(m){{m.classList.remove('on')}}
function saveKey(btn){{let m=btn.closest('.kmodal');let parts=[];m.querySelectorAll('input[data-k]').forEach(i=>parts.push(i.dataset.k+'='+encodeURIComponent(i.value)));fetch(m.dataset.api,{{method:'POST',headers:{{'Content-Type':'application/x-www-form-urlencoded'}},body:parts.join('&')}}).then(()=>{{closeKey(m);sessionStorage.setItem('tab','pg-key');location.reload()}})}}
function setStyle(){{fetch('/api/style?fontsize='+fs.value+'&bottom='+bt.value+'&maxchars='+mc.value+'&res='+res.value+'&idle='+idle.value+'&maxch='+maxch.value+'&asrmax='+asrmax.value+'&audio_pre='+document.getElementById('audiopre').value+'&asr_model='+document.getElementById('asrmodel').value).then(()=>location.reload())}}
function setGlossary(){{fetch('/api/glossary',{{method:'POST',headers:{{'Content-Type':'application/x-www-form-urlencoded'}},body:'glossary='+encodeURIComponent(document.getElementById('glossary').value)}}).then(()=>{{sessionStorage.setItem('tab','pg-sub');location.reload()}})}}
function resetGlossary(){{if(confirm('恢复内置默认词表？自定义内容将被覆盖'))fetch('/api/glossary',{{method:'POST',headers:{{'Content-Type':'application/x-www-form-urlencoded'}},body:'reset=1'}}).then(()=>{{sessionStorage.setItem('tab','pg-sub');location.reload()}})}}
fs.oninput=e=>fsv.textContent=e.target.value;bt.oninput=e=>btv.textContent=e.target.value;mc.oninput=e=>mcv.textContent=e.target.value;idle.oninput=e=>idv.textContent=e.target.value;maxch.oninput=e=>mxv.textContent=e.target.value;asrmax.oninput=e=>asv.textContent=e.target.value;
let lpTimer=null,lpX=0,lpY=0,lpFiredAt=0,renameAt=0;
function lpStart(e,name){{let t=e.touches[0];lpX=t.clientX;lpY=t.clientY;clearTimeout(lpTimer);lpTimer=setTimeout(()=>{{lpFiredAt=Date.now();renameGroup(name)}},600)}}
function lpMove(e){{let t=e.touches[0];if(Math.abs(t.clientX-lpX)>10||Math.abs(t.clientY-lpY)>10)clearTimeout(lpTimer)}}
function lpEnd(){{clearTimeout(lpTimer)}}
function renameGroup(old){{let now=Date.now();if(now-renameAt<1000)return false;renameAt=now;lpFiredAt=now;let n=prompt('更改分组名字',old);lpFiredAt=Date.now();if(n&&n!=old){{fetch('/api/renamegroup?old='+encodeURIComponent(old)+'&new='+encodeURIComponent(n)).then(()=>location.reload())}}return false}}
function openGroup(i){{if(Date.now()-lpFiredAt<800)return;document.getElementById('grow').style.display='none';document.getElementById('grp'+i).style.display='block';window.scrollTo(0,0)}}
function closeGroup(){{document.querySelectorAll('.gpage').forEach(e=>e.style.display='none');document.getElementById('grow').style.display='flex'}}
function tokAdd(){{fetch('/api/token_add?name='+encodeURIComponent($('tokname').value)+'&days='+$('tokdays').value).then(r=>r.json()).then(d=>{{let link=location.origin+'/sub.m3u?token='+d.token;prompt('Token 已创建（只显示这一次），复制订阅链接：',link);sessionStorage.setItem('tab','pg-sub');location.reload()}})}}
function tokDel(id){{if(confirm('删除这个 Token？用它的链接将立即失效'))fetch('/api/token_del?id='+id).then(()=>{{sessionStorage.setItem('tab','pg-sub');location.reload()}})}}
function tokToggle(id){{fetch('/api/token_toggle?id='+id).then(()=>{{sessionStorage.setItem('tab','pg-sub');location.reload()}})}}
function setEpg(){{let v=document.getElementById('epgurl').value.trim();let path=v.split(/[?#]/)[0].toLowerCase();if(v&&!(/^https?:\/\//.test(v)&&(path.endsWith('.xml')||path.endsWith('.xml.gz')))){{alert('EPG 地址必须是 http/https 开头，以 .xml 或 .xml.gz 结尾');return}}fetch('/api/style?epg_url='+encodeURIComponent(v)).then(()=>{{sessionStorage.setItem('tab','pg-sub');location.reload()}})}}
function tokRequired(v){{fetch('/api/token_required?on='+v).then(()=>{{sessionStorage.setItem('tab','pg-sub');location.reload()}})}}
function setRes(v){{document.getElementById('res').value=v;fetch('/api/style?fontsize='+fs.value+'&bottom='+bt.value+'&maxchars='+mc.value+'&res='+v+'&idle='+idle.value+'&maxch='+maxch.value+'&asrmax='+asrmax.value).then(()=>location.reload())}}
function tab(id,el){{document.querySelectorAll('.page').forEach(p=>p.classList.remove('on'));document.getElementById(id).classList.add('on');document.querySelectorAll('.tab').forEach(t=>t.classList.remove('on'));el.classList.add('on');window.scrollTo(0,0)}}
if(sessionStorage.getItem('tab')==='pg-key'){{sessionStorage.removeItem('tab');tab('pg-key',document.querySelectorAll('.tab')[2])}}
if(sessionStorage.getItem('tab')==='pg-sub'){{sessionStorage.removeItem('tab');tab('pg-sub',document.querySelectorAll('.tab')[1])}}
</script></div>
<div class="tabbar">
<div class="tab on" onclick="tab('pg-ch',this)"><span class="ic">▦</span>频道</div>
<div class="tab" onclick="tab('pg-sub',this)"><span class="ic">Aa</span>设置</div>
<div class="tab" onclick="tab('pg-key',this)"><span class="ic">⚿</span>密钥</div>
<div class="tab" onclick="tab('pg-log',this)"><span class="ic">☰</span>日志</div>
</div></body></html>"#,host,chs.len(),running_n,sel_res(0),sel_res(360),sel_res(540),sel_res(720),sel_res(1080),quota_html,rows,gpages,group_opts,sel_res(0),sel_res(360),sel_res(540),sel_res(720),sel_res(1080),fontsize,fontsize,bottom,bottom,maxchars,maxchars,idle,idle,maxch,maxch,asrmax,asrmax,logs,azst=azst,tcst=tcst,vcst=vcst,nust=nust,alst=alst,hwst=hwst,cyst=cyst,dlst=dlst,mmst=mmst,adst=adst,adcls=adcls,azrg=keys.1,hwpj=keys.7,hwrg=keys.8,token_panel=token_panel,epg_url=epg_url,engine_rows=engine_rows,glossary_esc=glossary_esc,audio_pre_sel=audio_pre_sel,audio_pre_off_sel=audio_pre_off_sel,asr_sv_sel=asr_sv_sel,asr_qw_sel=asr_qw_sel);
   let h=tiny_http::Header::from_bytes(&b"Content-Type"[..],&b"text/html; charset=utf-8"[..]).unwrap();
   req.respond(tiny_http::Response::from_string(html).with_header(h)).ok();
  } else if url=="/sub.m3u"{
   let (chs,epg_url)={let s=g.lock().unwrap();(s.channels.clone(),s.epg_url.clone())};
   let mut out=sub_header(&epg_url);
   let tok=if req_token.is_empty(){String::new()}else{format!("?token={}",req_token)};
   for c in &chs{out.push_str(&format!("{}\n{}/ch/{}/index.m3u8{}\n",extinf(c),host,c.id,tok));}
   let h=tiny_http::Header::from_bytes(&b"Content-Type"[..],&b"audio/x-mpegurl"[..]).unwrap();
   req.respond(tiny_http::Response::from_string(out).with_header(h)).ok();
  } else if url.starts_with("/api/"){
   let q=query.as_str(); let mut m:HashMap<String,String>=HashMap::new();
   for kv in q.split('&'){let mut p=kv.splitn(2,'=');m.insert(p.next().unwrap_or("").into(),urldecode(p.next().unwrap_or("")));}
   if req.method()==&tiny_http::Method::Post{let mut body=String::new();req.as_reader().read_to_string(&mut body).ok();
     for kv in body.split('&'){let mut p=kv.splitn(2,'=');m.insert(p.next().unwrap_or("").into(),urldecode(p.next().unwrap_or("")));}}
   if url.starts_with("/api/token_add"){
     let name=m.get("name").cloned().filter(|x|!x.is_empty()).unwrap_or("未命名".into());
     let days:u64=m.get("days").and_then(|x|x.parse().ok()).unwrap_or(0);
     let plain=gen_token();let now=now_secs();
     let t=SubToken{id:now_id(),name:name.clone(),hash:sha256_hex(plain.as_bytes()),prefix:plain[..6].to_string(),
       created:now,expires:if days==0{0}else{now+days*86400},enabled:true};
     {g.lock().unwrap().tokens.push(t);} save(&g);
     log(&g,format!("订阅Token已创建: {}（有效期{}）",name,if days==0{"无限".to_string()}else{format!("{}天",days)}));
     let body=serde_json::json!({"token":plain,"name":name}).to_string();
     let h=tiny_http::Header::from_bytes(&b"Content-Type"[..],&b"application/json"[..]).unwrap();
     req.respond(tiny_http::Response::from_string(body).with_header(h)).ok(); return;
   } else if url.starts_with("/api/token_del"){
     let id=m.get("id").cloned().unwrap_or_default();
     {g.lock().unwrap().tokens.retain(|t|t.id!=id);} save(&g);
     req.respond(tiny_http::Response::from_string("ok")).ok(); return;
   } else if url.starts_with("/api/token_toggle"){
     let id=m.get("id").cloned().unwrap_or_default();
     {let mut s=g.lock().unwrap();for t in s.tokens.iter_mut(){if t.id==id{t.enabled=!t.enabled;}}} save(&g);
     req.respond(tiny_http::Response::from_string("ok")).ok(); return;
   } else if url.starts_with("/api/token_required"){
     let on=m.get("on").map(|x|x=="1").unwrap_or(false);
     {g.lock().unwrap().token_required=on;} save(&g);
     log(&g,format!("订阅Token校验已{}",if on{"开启"}else{"关闭"}));
     req.respond(tiny_http::Response::from_string("ok")).ok(); return;
   } else if url.starts_with("/api/renamegroup"){
     let (old,new)=(m.get("old").cloned().unwrap_or_default(),m.get("new").cloned().unwrap_or_default());
     if !old.is_empty()&&!new.is_empty(){{let mut st=g.lock().unwrap();for c in st.channels.iter_mut(){if c.group==old{c.group=new.clone();}}}} save(&g);
     req.respond(tiny_http::Response::from_string("ok")).ok(); return;
   } else if url.starts_with("/api/setpass"){
     if let Some(pw)=m.get("pw"){if pw.len()>=4{use sha2::{Sha256,Digest};
       {let mut st=g.lock().unwrap();st.admin_hash=format!("{:x}",Sha256::digest(pw.as_bytes()));} save(&g);}}
     req.respond(tiny_http::Response::from_string("ok")).ok(); return;
   } else if url.starts_with("/api/get"){
     let id=m.get("id").cloned().unwrap_or_default();
     let ch={g.lock().unwrap().channels.iter().find(|c|c.id==id).cloned()};
     let body=match ch{Some(c)=>serde_json::json!({"id":c.id,"name":c.name,"logo":c.logo,"tvg_id":c.tvg_id,"src":c.src,"engine":c.engine,"lang":c.lang,"tmode":c.tmode,"group":c.group}).to_string(),None=>"{}".into()};
     let h=tiny_http::Header::from_bytes(&b"Content-Type"[..],&b"application/json"[..]).unwrap();
     req.respond(tiny_http::Response::from_string(body).with_header(h)).ok(); return;
   } else if url.starts_with("/api/edit"){
     let id=m.get("id").cloned().unwrap_or_default();
     {let mut s=g.lock().unwrap();for c in s.channels.iter_mut(){if c.id==id{
       c.name=m.get("name").cloned().unwrap_or(c.name.clone());
       c.logo=m.get("logo").cloned().unwrap_or_default();
       c.tvg_id=fill_tvg_id(&c.name.clone(),&m.get("tvg_id").cloned().unwrap_or_default());
       c.src=m.get("src").cloned().unwrap_or(c.src.clone());
       c.engine=sanitize_channel_engine(&m.get("engine").cloned().unwrap_or(c.engine.clone())).to_string();c.lang=m.get("lang").cloned().unwrap_or(c.lang.clone());c.tmode=m.get("tmode").cloned().unwrap_or(c.tmode.clone());c.group=m.get("group").cloned().filter(|x|!x.is_empty()).unwrap_or(c.group.clone());}}}
     save(&g);
   } else if url.starts_with("/api/add"){
     let src=m.get("src").cloned().unwrap_or_default();
     if !src.is_empty(){let mut s=g.lock().unwrap();
       let nm=m.get("name").cloned().unwrap_or("频道".into());let tid=fill_tvg_id(&nm,&m.get("tvg_id").cloned().unwrap_or_default());s.channels.push(Channel{id:now_id(),name:nm,logo:m.get("logo").cloned().unwrap_or_default(),tvg_id:tid,src,engine:sanitize_channel_engine(&m.get("engine").cloned().unwrap_or("auto".into())).to_string(),lang:m.get("lang").cloned().unwrap_or("auto".into()),tmode:m.get("tmode").cloned().unwrap_or("online".into()),group:m.get("group").cloned().filter(|x|!x.is_empty()).unwrap_or("英文频道".into())});}
     drop(m); save(&g);
   } else if url.starts_with("/api/del"){
     let id=m.get("id").cloned().unwrap_or_default();
     {let mut s=g.lock().unwrap();s.channels.retain(|c|c.id!=id);s.states.remove(&id);}
     save(&g);
   } else if url.starts_with("/api/glossary"){
     if m.get("reset").map(|x|x=="1").unwrap_or(false){
       {g.lock().unwrap().glossary=default_glossary().to_string();}
     }else if let Some(t)=m.get("glossary"){
       // cap size so a paste accident cannot bloat config
       let t:String=t.chars().take(20000).collect();
       {g.lock().unwrap().glossary=t;}
     }
     save(&g);
     log(&g,"专有名词表已更新".to_string());
   } else if url.starts_with("/api/engines"){
     let ord:Vec<String>=m.get("order").cloned().unwrap_or_default().split(',').filter(|x|!x.is_empty()).map(|x|x.to_string()).collect();
     let off:Vec<String>=m.get("off").cloned().unwrap_or_default().split(',').filter(|x|!x.is_empty()).map(|x|x.to_string()).collect();
     let (o,f)=sanitize_engines(ord,off);
     if o.iter().all(|x|f.contains(x)){
       req.respond(tiny_http::Response::from_string("至少保留一个翻译引擎开启").with_status_code(400)).ok(); return;
     }
     {let mut s=g.lock().unwrap();s.engine_order=o;s.engine_off=f;}
     save(&g);
   } else if url.starts_with("/api/style"){
     let mut new_asrmax:Option<usize>=None;
     {let mut s=g.lock().unwrap();
      for (k,f) in [("azure_key",0),("azure_region",1),("tencent_id",2),("tencent_key",3),("volc_ak",4),("volc_sk",5),("niu_key",6),("aliyun_id",7),("aliyun_secret",8),("huawei_ak",9),("huawei_sk",10),("huawei_project",11),("huawei_region",12),("caiyun_token",13),("deepl_key",14),("mymemory_email",15)]{
       if let Some(v)=m.get(k){if !v.is_empty(){match f{0=>s.azure_key=v.clone(),1=>s.azure_region=v.clone(),2=>s.tencent_id=v.clone(),3=>s.tencent_key=v.clone(),4=>s.volc_ak=v.clone(),5=>s.volc_sk=v.clone(),6=>s.niu_key=v.clone(),7=>s.aliyun_id=v.clone(),8=>s.aliyun_secret=v.clone(),9=>s.huawei_ak=v.clone(),10=>s.huawei_sk=v.clone(),11=>s.huawei_project=v.clone(),12=>s.huawei_region=v.clone(),13=>s.caiyun_token=v.clone(),14=>s.deepl_key=v.clone(),_=>s.mymemory_email=v.clone()}}}}
      if let Some(v)=m.get("epg_url"){if valid_epg_url(v){s.epg_url=v.trim().to_string();}}
      if let Some(v)=m.get("res").and_then(|x|x.parse::<u32>().ok()){if[0,360,540,720,1080].contains(&v){s.res=v;}}
      if let Some(v)=m.get("idle").and_then(|x|x.parse::<u64>().ok()){if(5..=600).contains(&v){s.idle=v;}}
      if let Some(v)=m.get("maxch").and_then(|x|x.parse::<usize>().ok()){if(1..=4).contains(&v){s.maxch=v;}}
      if let Some(v)=m.get("asrmax").and_then(|x|x.parse::<usize>().ok()){if(1..=4).contains(&v){s.asrmax=v;new_asrmax=Some(v);}}
      if let Some(v)=m.get("fontsize").and_then(|x|x.parse::<u32>().ok()){s.fontsize=clamp_fontsize(v);}
      if let Some(v)=m.get("maxchars").and_then(|x|x.parse::<u32>().ok()){if(10..=60).contains(&v){s.maxchars=v;}}
      if let Some(v)=m.get("bottom").and_then(|x|x.parse::<u32>().ok()){if(10..=300).contains(&v){s.bottom=v;}}
      if let Some(v)=m.get("audio_pre"){s.audio_pre=v=="1";}
      if let Some(v)=m.get("asr_model"){s.asr_model=sanitize_asr_model(v).to_string();}}
     if let Some(v)=new_asrmax{asr_semaphore().set_limit(v);log(&g,format!("同时识别频道数已改为 {}（立即生效）",v));}
     save(&g);
   }
   req.respond(tiny_http::Response::from_string("ok")).ok();
  } else if url.starts_with("/ch/"){
   let parts:Vec<&str>=url.trim_start_matches("/ch/").split('/').collect();
   if parts.len()>=2{
     let id=parts[0]; let file=parts[1].split('?').next().unwrap_or("");
     match ensure_running(&g,id,file.ends_with(".ts")){
       Ensure::Busy=>{
         let maxch={g.lock().unwrap().maxch};
         let ra=tiny_http::Header::from_bytes(&b"Retry-After"[..],&b"5"[..]).unwrap();
         req.respond(tiny_http::Response::from_string(format!("busy: max {} channels, try again shortly",maxch)).with_status_code(503).with_header(ra)).ok(); return;}
       Ensure::Missing=>{req.respond(tiny_http::Response::empty(404)).ok(); return;}
       _=>{}
     }
     let path=format!("{}/ch/{}/{}",data_dir(),id,file);
     // Cold start with no stale playlist to serve: wait for the first
     // playlist, but answer 503 + Retry-After after 20s instead of the
     // old 30s-then-404, so the player retries quickly while the
     // pipeline keeps warming up.
     if file=="index.m3u8"&&!std::path::Path::new(&path).exists(){
       for _ in 0..80{if std::path::Path::new(&path).exists(){break;}std::thread::sleep(std::time::Duration::from_millis(250));}
       if !std::path::Path::new(&path).exists(){
         let ra=tiny_http::Header::from_bytes(&b"Retry-After"[..],&b"2"[..]).unwrap();
         req.respond(tiny_http::Response::from_string("starting, retry shortly").with_status_code(503).with_header(ra)).ok(); return;
       }
     }
     match std::fs::File::open(&path){
       Ok(mut f)=>{let mut buf=vec![];f.read_to_end(&mut buf).ok();
         let ct=if file.ends_with(".m3u8"){"application/vnd.apple.mpegurl"}else{"video/mp2t"};
         let h=tiny_http::Header::from_bytes(&b"Content-Type"[..],ct.as_bytes()).unwrap();
         let cc=tiny_http::Header::from_bytes(&b"Cache-Control"[..],&b"no-cache"[..]).unwrap();
         if file.ends_with(".m3u8")&&!req_token.is_empty(){
           let text=String::from_utf8_lossy(&buf);
           let mut out=String::new();
           for line in text.lines(){
             if line.ends_with(".ts"){out.push_str(&format!("{}?token={}\n",line,req_token));}
             else{out.push_str(line);out.push('\n');}
           }
           req.respond(tiny_http::Response::from_string(out).with_header(h).with_header(cc)).ok();
         }else{
           req.respond(tiny_http::Response::from_data(buf).with_header(h).with_header(cc)).ok();
         }}
       Err(_)=>{req.respond(tiny_http::Response::empty(404)).ok();}
     }
   } else {req.respond(tiny_http::Response::empty(404)).ok();}
  } else {req.respond(tiny_http::Response::empty(404)).ok();}
 }

#[cfg(test)]
mod tests{
 use super::{base_url,build_encode_cmds,ensure_decision,parse_variants,pick_variant,parse_range_total,range_parts,assemble_parts,download_segment,download_single,AsrAcquire,AsrSemaphore,Ensure,UsageMap,usage_add_to,usage_load_from,usage_save_to,quota_card,tencent_card,fmt_num,QUOTA_LIMIT,NIU_DAY_LIMIT};
 fn joined(hw:&str)->Vec<String>{
  build_encode_cmds("/tmp/raw.ts","/tmp/out.ts","/tmp/sub.txt",36,80,540,24.028,hw)
   .into_iter().map(|(l,c)|format!("{} :: ffmpeg {}",l,c.join(" "))).collect()
 }
 #[test]
 fn vaapi_paths_order_and_filters(){
  let cmds=joined("vaapi");
  assert_eq!(cmds.len(),3);
  // Path 1: hw decode + scale_vaapi + hwdownload + drawtext + hwupload + hw encode
  assert!(cmds[0].contains("-hwaccel vaapi -hwaccel_device /dev/dri/renderD128 -hwaccel_output_format vaapi"));
  assert!(cmds[0].contains("scale_vaapi=w=960:h=540:format=nv12,hwdownload,format=nv12,fps=25,drawtext="));
  assert!(cmds[0].contains("format=nv12,hwupload"));
  assert!(cmds[0].contains("-c:v h264_vaapi"));
  // Path 2: previous CPU decode + VAAPI encode, no hwaccel input
  assert!(!cmds[1].contains("-hwaccel_output_format"));
  assert!(cmds[1].contains("fps=25,scale=960:540,drawtext="));
  assert!(cmds[1].contains("-c:v h264_vaapi"));
  // Path 3: software
  assert!(cmds[2].contains("-c:v libx264"));
  for c in &cmds{println!("{}",c);}
 }

 fn vars(spec:&[(u32,u32,u64)])->Vec<super::Variant>{
  spec.iter().enumerate().map(|(i,(w,h,bw))|super::Variant{url:format!("http://x/stream_{}.m3u8",i),w:*w,h:*h,bw:*bw}).collect()
 }
 #[test]
 fn variant_pick_by_output_res(){
  // low/high renditions: 576/1080
  let lowhi=vars(&[(1024,576,1_756_000),(1920,1080,5_256_000)]);
  assert_eq!(pick_variant(&lowhi,540).unwrap().h,576);
  assert_eq!(pick_variant(&lowhi,720).unwrap().h,576); // closest: |576-720|=144 < |1080-720|=360
  assert_eq!(pick_variant(&lowhi,360).unwrap().h,576);
  assert_eq!(pick_variant(&lowhi,1080).unwrap().h,1080);
  // exact 720 available
  let multi=vars(&[(640,360,800_000),(960,540,1_800_000),(1280,720,3_000_000),(1920,1080,5_500_000)]);
  assert_eq!(pick_variant(&multi,720).unwrap().h,720);
  assert_eq!(pick_variant(&multi,540).unwrap().h,540);
  assert_eq!(pick_variant(&multi,360).unwrap().h,360);
  // single high rendition: use it, encode scales down
  let single=vars(&[(1920,1080,5_256_000)]);
  assert_eq!(pick_variant(&single,540).unwrap().h,1080);
  // all below target: highest
  let low=vars(&[(640,360,800_000),(854,480,1_200_000)]);
  assert_eq!(pick_variant(&low,720).unwrap().h,480);
  // tie on height: lowest bandwidth that reaches target
  let tie=vars(&[(1280,720,4_500_000),(1280,720,2_800_000),(1920,1080,6_000_000)]);
  assert_eq!(pick_variant(&tie,720).unwrap().bw,2_800_000);
  for (t,v) in [(540,&lowhi),(720,&lowhi),(720,&multi)]{
   let p=pick_variant(v,t).unwrap();
   println!("target {}p -> {}x{} {:.2}Mbps {}",t,p.w,p.h,p.bw as f64/1e6,p.url);
  }
 }
 #[test]
 fn variant_pick_no_resolution_fallback(){
  // bandwidth-only: 540 target ~1.75M, 720 target ~3.1M
  let bw_only=vars(&[(0,0,800_000),(0,0,1_800_000),(0,0,3_200_000),(0,0,6_000_000)]);
  assert_eq!(pick_variant(&bw_only,540).unwrap().bw,1_800_000);
  assert_eq!(pick_variant(&bw_only,720).unwrap().bw,3_200_000);
  assert_eq!(pick_variant(&bw_only,1080).unwrap().bw,6_000_000);
  assert!(pick_variant(&[],540).is_none());
  // equidistant bandwidths around 720 target (3,110,400): higher wins
  let bw_tie=vars(&[(0,0,2_110_400),(0,0,4_110_400)]);
  assert_eq!(pick_variant(&bw_tie,720).unwrap().bw,4_110_400);
 }
 #[test]
 fn variant_pick_equidistant_height_prefers_higher(){
  // 576 and 864 are both 144 away from 720: higher rendition wins
  let eq=vars(&[(1024,576,1_756_000),(1536,864,3_400_000)]);
  assert_eq!(pick_variant(&eq,720).unwrap().h,864);
 }
 #[test]
 fn range_helpers(){
  assert_eq!(parse_range_total("bytes 0-0/2340000"),Some(2340000));
  assert_eq!(parse_range_total("bytes 0-0/*"),None);
  assert_eq!(parse_range_total("garbage"),None);
  let parts=range_parts(2340000,4);
  assert_eq!(parts.len(),4);
  assert_eq!(parts[0].0,0);assert_eq!(parts[3].1,2339999);
  for w in parts.windows(2){assert_eq!(w[1].0,w[0].1+1);} // contiguous
  assert_eq!(range_parts(10,4),vec![(0,2),(3,5),(6,8),(9,9)]);
  assert!(range_parts(0,4).is_empty());
  assert_eq!(assemble_parts(vec![vec![1,2],vec![3]],3),Some(vec![1,2,3]));
  assert_eq!(assemble_parts(vec![vec![1,2]],3),None);
 }
 #[test]
 fn parse_master_playlist(){
  let pl="#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1756000,RESOLUTION=1024x576,FRAME-RATE=50.00,CODECS=\"hvc1.1.6.L153.B0,mp4a.40.2\"\nstream_0.m3u8?tok=a\n#EXT-X-STREAM-INF:BANDWIDTH=5256000,RESOLUTION=1920x1080,CODECS=\"hvc1.1.6.L153.B0,mp4a.40.2\"\nstream_1.m3u8?tok=b\n#EXT-X-STREAM-INF:BANDWIDTH=128000,CODECS=\"mp4a.40.2\"\naudio.m3u8\n";
  let v=parse_variants(pl,"http://us.example:1236/stream/channel-a/master.m3u8?x=1");
  assert_eq!(v.len(),2); // audio-only dropped
  assert_eq!((v[0].w,v[0].h,v[0].bw),(1024,576,1_756_000));
  assert_eq!(v[0].url,"http://us.example:1236/stream/channel-a/stream_0.m3u8?tok=a");
  assert_eq!(pick_variant(&v,540).unwrap().h,576);
 }
 #[test]
 fn coldstart_decisions(){
  // already running: always serve
  assert_eq!(ensure_decision(true,false,false,None,false),Ensure::Running);
  assert_eq!(ensure_decision(true,true,true,Some(10),true),Ensure::Running);
  // slots full: playlist AND segment get fast Busy (503), even inside
  // the 90s stale window (previously stale playlist + segment 503 spin)
  assert_eq!(ensure_decision(false,true,false,Some(10),true),Ensure::Busy);
  assert_eq!(ensure_decision(false,true,true,Some(10),true),Ensure::Busy);
  assert_eq!(ensure_decision(false,true,false,None,false),Ensure::Busy);
  // stopped <90s with stale playlist: playlist poll serves stale
  // without resurrecting (Threadfin background refresh)
  assert_eq!(ensure_decision(false,false,false,Some(10),true),Ensure::Stale);
  assert_eq!(ensure_decision(false,false,false,Some(89),true),Ensure::Stale);
  // segment request inside the window: real viewer, restart now
  assert_eq!(ensure_decision(false,false,true,Some(10),true),Ensure::Running);
  // stopped >=90s: playlist request starts the channel
  assert_eq!(ensure_decision(false,false,false,Some(90),true),Ensure::Running);
  assert_eq!(ensure_decision(false,false,false,Some(3600),true),Ensure::Running);
  // no stale playlist on disk: never serve Stale, start instead
  assert_eq!(ensure_decision(false,false,false,Some(10),false),Ensure::Running);
  // never ran before
  assert_eq!(ensure_decision(false,false,false,None,false),Ensure::Running);
 }
 #[test]
 fn no_hwaccel_only_software(){
  let cmds=joined("");
  assert_eq!(cmds.len(),1);
  assert!(cmds[0].contains("libx264"));
  assert!(!cmds[0].contains("vaapi"));
 }
 #[test]
 fn asr_semaphore_limits_to_two(){
  use std::sync::atomic::{AtomicUsize,Ordering};
  let sem=AsrSemaphore::new(2);
  let cur=std::sync::Arc::new(AtomicUsize::new(0));
  let max=std::sync::Arc::new(AtomicUsize::new(0));
  let mut handles=vec![];
  for _ in 0..3{
   let (sem,cur,max)=(sem.clone(),cur.clone(),max.clone());
   handles.push(std::thread::spawn(move||{
    match sem.acquire(std::time::Duration::from_secs(5),&||false,&|_|{}){
     AsrAcquire::Granted(_p,_)=>{
      let n=cur.fetch_add(1,Ordering::SeqCst)+1;
      max.fetch_max(n,Ordering::SeqCst);
      std::thread::sleep(std::time::Duration::from_millis(400));
      cur.fetch_sub(1,Ordering::SeqCst);
      true}
     _=>false}
   }));
  }
  let granted:Vec<bool>=handles.into_iter().map(|h|h.join().unwrap()).collect();
  assert_eq!(granted,vec![true,true,true]); // third queued, then entered after a release
  assert_eq!(max.load(Ordering::SeqCst),2); // never more than 2 at once
 }
 #[test]
 fn asr_semaphore_queue_timeout_and_cancel(){
  let sem=AsrSemaphore::new(2);
  let p1=match sem.acquire(std::time::Duration::from_secs(1),&||false,&|_|{}){AsrAcquire::Granted(p,_)=>p,_=>panic!("p1")};
  let p2=match sem.acquire(std::time::Duration::from_secs(1),&||false,&|_|{}){AsrAcquire::Granted(p,_)=>p,_=>panic!("p2")};
  // both permits held: queue timeout -> skip (no subtitle), not a hang
  let t0=std::time::Instant::now();
  assert!(matches!(sem.acquire(std::time::Duration::from_millis(300),&||false,&|_|{}),AsrAcquire::QueueTimeout));
  assert!(t0.elapsed()>=std::time::Duration::from_millis(300));
  assert!(t0.elapsed()<std::time::Duration::from_secs(2));
  // cancelled while queueing (channel stopped): abandon promptly
  let t0=std::time::Instant::now();
  assert!(matches!(sem.acquire(std::time::Duration::from_secs(20),&||true,&|_|{}),AsrAcquire::Cancelled));
  assert!(t0.elapsed()<std::time::Duration::from_secs(2));
  // releasing one permit lets the next request in immediately (RAII)
  drop(p1);
  assert!(matches!(sem.acquire(std::time::Duration::from_millis(300),&||false,&|_|{}),AsrAcquire::Granted(..)));
  drop(p2);
 }
 #[test]
 fn asr_semaphore_dynamic_limit(){
  let sem=AsrSemaphore::new(2);
  assert_eq!(sem.limit(),2);
  let p1=match sem.acquire(std::time::Duration::from_secs(1),&||false,&|_|{}){AsrAcquire::Granted(p,_)=>p,_=>panic!("p1")};
  let p2=match sem.acquire(std::time::Duration::from_secs(1),&||false,&|_|{}){AsrAcquire::Granted(p,_)=>p,_=>panic!("p2")};
  // third queues at limit 2; raising to 3 (web UI) wakes it immediately
  let (tx,rx)=std::sync::mpsc::channel::<bool>();
  let sem2=sem.clone();
  std::thread::spawn(move||{
   let ok=matches!(sem2.acquire(std::time::Duration::from_secs(5),&||false,&|_|{}),AsrAcquire::Granted(..));
   tx.send(ok).ok();
   std::thread::sleep(std::time::Duration::from_millis(300));
  });
  std::thread::sleep(std::time::Duration::from_millis(300));
  assert!(rx.try_recv().is_err()); // still queued
  sem.set_limit(3);
  assert_eq!(sem.limit(),3);
  assert!(rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap()); // entered without restart
  // lowering to 1: running permits finish, new requests block until active<1
  sem.set_limit(1);
  assert!(matches!(sem.acquire(std::time::Duration::from_millis(300),&||false,&|_|{}),AsrAcquire::QueueTimeout));
  drop(p1);drop(p2);
  std::thread::sleep(std::time::Duration::from_millis(500)); // queued thread's permit released
  assert!(matches!(sem.acquire(std::time::Duration::from_millis(500),&||false,&|_|{}),AsrAcquire::Granted(..)));
  // clamp to 1..=4
  sem.set_limit(9);assert_eq!(sem.limit(),4);
  sem.set_limit(0);assert_eq!(sem.limit(),1);
 }


 #[test]
 fn usage_counting_months_and_prune(){
  let mut map=UsageMap::new();
  assert_eq!(usage_add_to(&mut map,"2026-12","azure",100),100);
  assert_eq!(usage_add_to(&mut map,"2026-12","azure",50),150);
  assert_eq!(usage_add_to(&mut map,"2026-12","volc",30),30);
  assert_eq!(usage_add_to(&mut map,"2027-01","azure",10),10);
  usage_add_to(&mut map,"2026-12","tencent",40);
  usage_add_to(&mut map,"2026-12","niu",50);
  usage_add_to(&mut map,"2026-12-17","niu",20);
  assert_eq!(map["2026-12"]["azure"],150);
  assert_eq!(map["2026-12"]["volc"],30);
  assert_eq!(map["2026-12"]["tencent"],40);
  assert_eq!(map["2026-12"]["niu"],50);
  assert_eq!(map["2026-12-17"]["niu"],20);
  // new services bucket the same way; deepl total never pruned
  usage_add_to(&mut map,"2026-12","aliyun",70);
  usage_add_to(&mut map,"2026-12-17","mymemory",33);
  usage_add_to(&mut map,"total","deepl",999);
  assert_eq!(map["2026-12"]["aliyun"],70);
  assert_eq!(map["2026-12-17"]["mymemory"],33);
  for m in ["2027-02","2027-03","2027-04","2027-05","2027-06"]{usage_add_to(&mut map,m,"volc",1);}
  assert_eq!(map.keys().filter(|k|k.len()==7).count(),6);
  assert!(!map.contains_key("2026-12"));
  assert_eq!(map["total"]["deepl"],999);
 }
 #[test]
 fn usage_persistence_roundtrip(){
  let path=std::env::temp_dir().join(format!("usage-test-{}.json",std::process::id()));
  let path=path.to_str().unwrap();
  let mut map=UsageMap::new();
  usage_add_to(&mut map,"2026-12","azure",12345);
  usage_add_to(&mut map,"2026-12","volc",678);
  usage_add_to(&mut map,"2026-12","tencent",90);
  usage_add_to(&mut map,"2026-12-17","niu",11);
  usage_add_to(&mut map,"total","deepl",4242);
  usage_save_to(path,&map);
  let loaded=usage_load_from(path);
  assert_eq!(loaded["2026-12"]["azure"],12345);
  assert_eq!(loaded["2026-12"]["volc"],678);
  assert_eq!(loaded["2026-12"]["tencent"],90);
  assert_eq!(loaded["2026-12-17"]["niu"],11);
  assert_eq!(loaded["total"]["deepl"],4242);
  // legacy usage.json (azure/volc only) still loads, counts preserved
  std::fs::write(path,r#"{"2026-12":{"azure":50992,"volc":78,"tencent":0,"niu":0}}"#).unwrap();
  let legacy=usage_load_from(path);
  assert_eq!(legacy["2026-12"]["azure"],50992);
  assert_eq!(legacy["2026-12"]["volc"],78);
  std::fs::remove_file(path).ok();
  assert!(usage_load_from(path).is_empty());
 }
 #[test]
 fn quota_card_display_and_colors(){
  let c=quota_card("微软翻译",100_000,QUOTA_LIMIT,"本月","");
  assert!(c.contains("微软翻译")&&c.contains("100,000 / 2,000,000"));
  assert!(quota_card("火山翻译",1_700_000,QUOTA_LIMIT,"本月","").contains("#f59e0b"));
  assert!(quota_card("火山翻译",1_950_000,QUOTA_LIMIT,"本月","").contains("#ef4444"));
  let n=quota_card("小牛翻译",50_000,NIU_DAY_LIMIT,"今日","；本月累计 80,000 字符");
  assert!(n.contains("今日50,000 / 200,000")&&n.contains("本月累计 80,000"));
  let t=tencent_card(500_000);
  assert!(t.contains("本月已用 500,000 字符")&&t.contains("¥29.00"));
  assert_eq!(fmt_num(2_000_000),"2,000,000");
 }

 // ---- context / merge / tail-display (2026-12-17) ----
 #[test]
 fn context_last_sentence_capped(){
  assert_eq!(super::context_of("First sentence here. Second one follows."),"Second one follows.");
  assert_eq!(super::context_of(""),"");
  assert_eq!(super::context_of("no punctuation at all"),"no punctuation at all");
  let long=format!("{} tail end.", "word ".repeat(30));
  let ctx=super::context_of(&long);
  assert!(ctx.chars().count()<=80,"ctx {} chars",ctx.chars().count());
  assert!(ctx.ends_with("tail end."));
  assert!(!ctx.starts_with("ord")); // partial first word dropped
 }
 #[test]
 fn continuation_detection(){
  // prev not sentence-terminated -> cut sentence
  assert!(super::is_continuation("The mayor said the new bridge will","open next spring."));
  assert!(super::is_continuation("佢話聽日會","去街市買餸。"));
  // current starts lowercase / continuation word
  assert!(super::is_continuation("It was raining.","and the match was cancelled."));
  assert!(super::is_continuation("落雨喇。","所以場波取消咗。"));
  // complete prev + fresh current -> not continuation
  assert!(!super::is_continuation("The mayor spoke today.","Markets rose in early trade."));
  assert!(!super::is_continuation("","Hello there."));
  assert!(!super::is_continuation("Hello there.",""));
 }
 #[test]
 fn merge_cut_sentence(){
  assert_eq!(super::merge_cut("The mayor said the new bridge will","open next spring."),
             "The mayor said the new bridge will open next spring.");
  assert_eq!(super::merge_cut("佢話聽日會","去街市買餸。"),"佢話聽日會去街市買餸。");
  // only the last (cut) sentence of prev is merged, earlier ones dropped
  assert_eq!(super::merge_cut("Earlier news. The bridge will","open soon."),
             "The bridge will open soon.");
 }
 #[test]
 fn hallucination_fragment_discarded(){
  // en-locked hallucination on music/non-English audio
  for t in ["The.","the"," The. ","THE!","Thanks","Thank you.","thank you very much",
            "Thanks for watching","Thank you for watching."]{
   assert!(super::is_hallucination_fragment(t),"should discard: {t:?}");
  }
  // zh/yue equivalents
  for t in ["谢谢观看。","多谢观看","感谢观看"]{
   assert!(super::is_hallucination_fragment(t),"should discard: {t:?}");
  }
 }
 #[test]
 fn hallucination_normal_speech_kept(){
  // real short sentences containing the fragment words are untouched
  for t in ["The meeting starts at nine.","Thank you for joining us today.",
            "Thanks for watching our report on the summit.","The mayor spoke.",
            "谢谢大家的支持。","多谢你嘅帮忙。","佢話聽日會去街市買餸。",
            "","   ","。"]{
   assert!(!super::is_hallucination_fragment(t),"should keep: {t:?}");
  }
 }
 #[test]
 fn hallucination_fragment_does_not_pollute_context(){
  // cut sentence, then a fragment segment, then the real continuation:
  // the fragment is discarded without touching prev_text, so the merge
  // still joins the two real halves and never contains the fragment
  let mut prev="The mayor said the new bridge will".to_string();
  let frag="The.";
  assert!(super::is_hallucination_fragment(frag));
  // stage-thread behaviour: fragment branch leaves prev_text unchanged
  if !super::is_hallucination_fragment(frag){prev=frag.to_string();}
  assert_eq!(prev,"The mayor said the new bridge will");
  let merged=super::merge_cut(&prev,"open next spring.");
  assert_eq!(merged,"The mayor said the new bridge will open next spring.");
  assert!(!merged.contains("The. open"));
  // context sent for a fresh sentence after a fragment is the last
  // real sentence, not the fragment
  assert_eq!(super::context_of(&prev),"The mayor said the new bridge will");
  println!("INTEGRATION hallucination fragment discarded prev-kept merge-clean");
 }

 #[test]
 fn asr_model_sanitize_and_timeouts(){
  assert_eq!(super::sanitize_asr_model("qwen3"),"qwen3");
  assert_eq!(super::sanitize_asr_model("sensevoice"),"sensevoice");
  assert_eq!(super::sanitize_asr_model(""),"sensevoice");
  assert_eq!(super::sanitize_asr_model("QWEN3"),"sensevoice");
  assert_eq!(super::sanitize_asr_model("whisper"),"sensevoice");
  // Qwen3 first call covers OpenVINO compile/cache load
  assert!(super::asr_timeout_secs("qwen3",true)>super::asr_timeout_secs("qwen3",false));
  assert!(super::asr_timeout_secs("qwen3",false)>super::asr_timeout_secs("sensevoice",false));
  assert_eq!(super::asr_timeout_secs("sensevoice",true),20);
  assert_eq!(super::asr_timeout_secs("sensevoice",false),12);
  // per-channel engine: auto follows global, explicit wins, legacy/invalid -> auto
  assert_eq!(super::resolve_channel_asr("auto","qwen3"),"qwen3");
  assert_eq!(super::resolve_channel_asr("auto","sensevoice"),"sensevoice");
  assert_eq!(super::resolve_channel_asr("qwen3","sensevoice"),"qwen3");
  assert_eq!(super::resolve_channel_asr("sensevoice","qwen3"),"sensevoice");
  assert_eq!(super::resolve_channel_asr("whisper","qwen3"),"whisper");
  assert_eq!(super::resolve_channel_asr("bogus","qwen3"),"qwen3");
  assert_eq!(super::sanitize_channel_engine(""),"auto");
 }
 #[test]
 fn glossary_force_replace_variants(){
  // only a generic example entry is shipped as the default
  assert_eq!(super::default_glossary(),"Foo|Bar=示例译法");
  assert_eq!(super::apply_glossary("Foo 与 Bar",super::default_glossary()),"示例译法 与 示例译法");
  let g="Foo|Foo Bar|福尔=福\nBar|巴尔=巴\nBaz=巴兹";
  // wrong Chinese rendering + untranslated English both fixed
  assert_eq!(super::apply_glossary("福尔表示将访问巴兹。",g),"福表示将访问巴兹。");
  assert_eq!(super::apply_glossary("Foo 说 Bar 已抵达 Baz。",g),"福 说 巴 已抵达 巴兹。");
  // longest variant first: no double replacement
  assert_eq!(super::apply_glossary("Foo Bar 发表讲话",g),"福 发表讲话");
  // case-insensitive, word boundary: Foobar untouched
  assert_eq!(super::apply_glossary("foo 与 Foobar",g),"福 与 Foobar");
  // already-correct text unchanged; empty glossary disables
  assert_eq!(super::apply_glossary("福访问巴兹。",g),"福访问巴兹。");
  assert_eq!(super::apply_glossary("福尔来了",""),"福尔来了");
  // custom entry + comments/blank lines ignored
  let custom="# 注释\n\nExample TV=示例电视台\n坏行没有等号\n=空左边\n";
  assert_eq!(super::apply_glossary("Example TV 播出中",custom),"示例电视台 播出中");
 }
 #[test]
 fn audio_extract_args_pre_toggle(){
  let on=super::audio_extract_args("raw.ts","a.wav",true);
  assert!(on.windows(2).any(|w|w[0]=="-af"&&w[1].contains("afftdn")&&w[1].contains("dynaudnorm")&&w[1].contains("highpass")));
  let off=super::audio_extract_args("raw.ts","a.wav",false);
  assert!(!off.iter().any(|x|x=="-af"));
  // both keep 16k mono wav for SenseVoice
  for a in [&on,&off]{assert!(a.windows(2).any(|w|w[0]=="-ar"&&w[1]=="16000"));assert!(a.windows(2).any(|w|w[0]=="-ac"&&w[1]=="1"));}
 }
 #[test]
 fn build_and_extract_context(){
  assert_eq!(super::build_send_text("","Hello."),"Hello.");
  assert_eq!(super::build_send_text("Prev sentence.","Current one."),"Prev sentence.\nCurrent one.");
  // normal two-line reply: take last line
  assert_eq!(super::extract_current("上一句译文。\n当前句译文。","Prev.").unwrap(),"当前句译文。");
  // extra blank lines tolerated
  assert_eq!(super::extract_current("上一句。\n\n当前句。\n","Prev.").unwrap(),"当前句。");
  // merged into one line -> None (caller retranslates current alone)
  assert!(super::extract_current("上一句和当前句合成一句。","Prev.").is_none());
  // empty reply -> None, never blank subtitle from extraction
  assert!(super::extract_current("","Prev.").is_none());
  assert!(super::extract_current("  \n ","Prev.").is_none());
  // no context: whole reply, newlines flattened
  assert_eq!(super::extract_current("第一行\n第二行","").unwrap(),"第一行 第二行");
 }
 #[test]
 fn tail_display_keeps_last_sentence(){
  // fits: unchanged
  assert_eq!(super::tail_display("短句。",30),"短句。");
  // over-long: last complete sentence wins over head truncation
  let s="这是第一句比较长的内容用来占满字数限制。这是第二句。";
  assert_eq!(super::tail_display(s,10),"这是第二句。");
  // short tail + previous fits -> both shown
  assert_eq!(super::tail_display("前面一句。好。",10),"前面一句。好。");
  // single over-long sentence: cut from tail at clause boundary
  let long="市长表示，新大桥将于明年春季正式通车，届时两岸通勤时间将大幅缩短";
  let out=super::tail_display(long,20);
  assert!(out.chars().count()<=20,"{} chars: {}",out.chars().count(),out);
  assert!(out.ends_with("大幅缩短"),"tail kept: {}",out);
  assert!(!out.starts_with("市长表示"),"head dropped: {}",out);
  // English original fallback: tail, no partial first word when avoidable
  let en="the committee announced on Tuesday that the budget has been approved";
  let out=super::tail_display(en,30);
  assert!(out.ends_with("approved"));
  assert!(out.chars().count()<=30);
 }
 #[test]
 fn clean_tail_strips_ascii_and_keeps_tail(){
  let s="Foo表示相关政策将继续推进，市場反應平靜，投資者保持觀望態度。";
  let out=super::clean_tail(s,15);
  assert!(!out.chars().any(|c|c.is_ascii_alphabetic()));
  assert!(out.chars().count()<=15);
  assert!(out.ends_with("。"));
 }
 // ---- new providers (2026-12-17): aliyun/huawei/caiyun/mymemory/deepl ----
 #[test]
 fn sha1_and_base64_vectors(){
  // RFC 3174 test vectors
  let hex=|b:&[u8]|b.iter().map(|x|format!("{:02x}",x)).collect::<String>();
  assert_eq!(hex(&super::sha1(b"abc")),"a9993e364706816aba3e25717850c26c9cd0d89d");
  assert_eq!(hex(&super::sha1(b"")),"da39a3ee5e6b4b0d3255bfef95601890afd80709");
  assert_eq!(hex(&super::sha1(&vec![b'a';1_000_000])),"34aa973cd4c4daa4f61eeb2bdbad27316534016f");
  // RFC 2202 HMAC-SHA1 case 1
  assert_eq!(hex(&super::hmac_sha1(&[0x0b;20],b"Hi There")),"b617318655057264e28bc0b6fb378c8ef146be00");
  assert_eq!(super::base64_encode(b"hello world"),"aGVsbG8gd29ybGQ=");
  assert_eq!(super::base64_encode(b"f"),"Zg==");
  assert_eq!(super::base64_encode(b"fo"),"Zm8=");
 }
 #[test]
 fn aliyun_official_signature_example(){
  // Official Aliyun RPC signing example (DescribeRegions, testid/
  // testsecret): expected Signature OLeaidS1JvxuMvnyHOwuJ+uX5qY=
  let params:Vec<(String,String)>=[
   ("AccessKeyId","testid"),("Action","DescribeRegions"),("Format","XML"),
   ("SignatureMethod","HMAC-SHA1"),("SignatureNonce","3ee8c1b8-83d3-44af-a94f-4e0ad82fd6cf"),
   ("SignatureVersion","1.0"),("Timestamp","2016-02-23T12:46:24Z"),("Version","2014-05-26"),
  ].iter().map(|(k,v)|(k.to_string(),v.to_string())).collect();
  assert_eq!(super::aliyun_signature("GET",&params,"testsecret"),"OLeaidS1JvxuMvnyHOwuJ+uX5qY=");
  assert_eq!(super::aliyun_percent_encode("a b*c~d/e"),"a%20b%2Ac~d%2Fe");
 }
 #[test]
 fn huawei_signature_structure(){
  let auth=super::huawei_authorization("AKID","secret","POST",
   "/v1/proj123/machine-translation/text-translation",
   "nlp-ext.cn-north-4.myhuaweicloud.com",
   r#"{"text":"hello","from":"en","to":"zh","scene":"common"}"#,"20261217T123456Z");
  assert!(auth.starts_with("SDK-HMAC-SHA256 Access=AKID, SignedHeaders=content-type;host;x-sdk-date, Signature="));
  let sig=auth.rsplit("Signature=").next().unwrap();
  assert_eq!(sig.len(),64);
  assert!(sig.chars().all(|c|c.is_ascii_hexdigit()&&!c.is_ascii_uppercase()));
  // deterministic + sensitive to body/secret
  let again=super::huawei_authorization("AKID","secret","POST",
   "/v1/proj123/machine-translation/text-translation",
   "nlp-ext.cn-north-4.myhuaweicloud.com",
   r#"{"text":"hello","from":"en","to":"zh","scene":"common"}"#,"20261217T123456Z");
  assert_eq!(auth,again);
  let other=super::huawei_authorization("AKID","secret2","POST",
   "/v1/proj123/machine-translation/text-translation",
   "nlp-ext.cn-north-4.myhuaweicloud.com",
   r#"{"text":"hello","from":"en","to":"zh","scene":"common"}"#,"20261217T123456Z");
  assert_ne!(auth,other);
 }
 #[test]
 fn chain_order_and_yue_skip(){
  // auto: saved order IS the failover order (default azure first)
  assert_eq!(super::chain_order("online",false),
   vec!["azure","volc","aliyun","huawei","caiyun","deepl","mymemory","google","tencent","niu"]);
  // explicit primary moves to front, rest keep the saved order
  assert_eq!(super::chain_order("aliyun",false),
   vec!["aliyun","azure","volc","huawei","caiyun","deepl","mymemory","google","tencent","niu"]);
  assert_eq!(super::chain_order("deepl",false)[0],"deepl");
  // cantonese: only azure/aliyun/deepl/tencent survive
  assert_eq!(super::chain_order("online",true),vec!["azure","aliyun","deepl","tencent"]);
  assert_eq!(super::chain_order("deepl",true),vec!["deepl","azure","aliyun","tencent"]);
  // unsupported primary for cantonese is skipped, not stuck
  assert_eq!(super::chain_order("caiyun",true),vec!["azure","aliyun","deepl","tencent"]);
  assert_eq!(super::chain_order("mymemory",true),vec!["azure","aliyun","deepl","tencent"]);
  assert!(super::svc_supports_yue("aliyun")&&super::svc_supports_yue("deepl"));
  assert!(!super::svc_supports_yue("huawei")&&!super::svc_supports_yue("caiyun")&&!super::svc_supports_yue("mymemory"));
 }

 #[test]
 fn engine_switch_and_custom_order(){
  let ord:Vec<String>=vec!["volc","azure","google"].iter().map(|x|x.to_string()).collect();
  let (o,f)=super::sanitize_engines(ord,vec!["azure".into(),"bogus".into(),"azure".into()]);
  // custom head kept, missing appended in default order, off deduped
  assert_eq!(&o[..3],&["volc","azure","google"]);
  assert_eq!(o.len(),10); assert_eq!(f,vec!["azure"]);
  // old config (empty fields) = all on, default order
  let (o2,f2)=super::sanitize_engines(vec![],vec![]);
  assert_eq!(o2,super::default_engine_order()); assert!(f2.is_empty());
  // switched-off engine never runs; custom order respected
  assert_eq!(super::chain_order_cfg("online",false,&o,&f)[0],"volc");
  assert!(!super::chain_order_cfg("online",false,&o,&f).contains(&"azure".to_string()));
  // pinned platform first, then custom chain skipping off
  let c=super::chain_order_cfg("google",false,&o,&f);
  assert_eq!(c[0],"google"); assert_eq!(c[1],"volc");
  // pinned but switched off: skipped, chain continues
  assert_eq!(super::chain_order_cfg("azure",false,&o,&f)[0],"volc");
  // cantonese filtering still applies on custom order
  assert_eq!(super::chain_order_cfg("online",true,&o,&f),vec!["aliyun","deepl","tencent"]);
  // free quota notes present for every platform
  for svc in super::CHAIN_ORDER{assert!(!super::engine_free_note(svc).is_empty());}
 }
 #[test]
 fn deepl_endpoint_and_languages(){
  assert_eq!(super::deepl_endpoint("abc:fx"),"https://api-free.deepl.com/v2/translate");
  assert_eq!(super::deepl_endpoint("abc"),"https://api.deepl.com/v2/translate");
  assert_eq!(super::deepl_source_lang("yue"),Some("YUE"));
  assert_eq!(super::deepl_source_lang("en"),Some("EN"));
  assert_eq!(super::deepl_source_lang("auto"),None);
 }
 #[test]
 fn mymemory_500_byte_fit(){
  // short: context kept
  let (send,ctx)=super::mymemory_fit("Prev sentence.","Current one.");
  assert_eq!(send,"Prev sentence.\nCurrent one.");assert_eq!(ctx,"Prev sentence.");
  // context+current over 500 bytes: drop context, send current only
  let long_ctx="word ".repeat(120);
  let (send,ctx)=super::mymemory_fit(&long_ctx,"Current one.");
  assert_eq!(send,"Current one.");assert_eq!(ctx,"");
  // current alone over 500 bytes (CJK 3 bytes/char): truncate safely
  let long_cur="字".repeat(300);
  let (send,ctx)=super::mymemory_fit("",&long_cur);
  assert!(send.len()<=500);assert_eq!(ctx,"");
  assert!(send.chars().all(|c|c=='字'));
 }
 #[test]
 fn caiyun_directions(){
  assert_eq!(super::caiyun_trans_type("en"),Some("en2zh"));
  assert_eq!(super::caiyun_trans_type("ja"),Some("ja2zh"));
  assert_eq!(super::caiyun_trans_type("yue"),None);
  assert_eq!(super::caiyun_trans_type("auto"),None);
 }
 #[test]
 fn new_quota_cards(){
  let c=quota_card("阿里云翻译",500_000,super::MILLION_LIMIT,"本月","");
  assert!(c.contains("阿里云翻译")&&c.contains("本月500,000 / 1,000,000"));
  let d=quota_card("DeepL 翻译",123_456,super::MILLION_LIMIT,"累计","；新注册总量 100 万字不重置，上下文不计费");
  assert!(d.contains("累计123,456 / 1,000,000")&&d.contains("不重置"));
  let m=quota_card("MyMemory",40_000,super::MYMEMORY_DAY_LIMIT,"今日","");
  assert!(m.contains("今日40,000 / 50,000"));
 }
 // Mock-server integration: request formats for the 5 new providers,
 // cantonese skip, fallback order, and usage counting (incl. DeepL
 // context not billed, MyMemory daily bucket).
 #[test]
 fn mock_new_providers_and_fallback(){
  use std::sync::{Arc,Mutex};
  type Rec=Arc<Mutex<Vec<(String,String,String)>>>;
  let rec:Rec=Arc::new(Mutex::new(vec![]));
  let fail:Arc<Mutex<Vec<String>>>=Arc::new(Mutex::new(vec![]));
  let server=tiny_http::Server::http("127.0.0.1:0").unwrap();
  let port=server.server_addr().to_ip().unwrap().port();
  let (rec2,fail2)=(rec.clone(),fail.clone());
  std::thread::spawn(move||{
   for mut req in server.incoming_requests(){
    let url=req.url().to_string();
    let mut body=String::new();req.as_reader().read_to_string(&mut body).ok();
    let headers=req.headers().iter().map(|h|format!("{}:{}",h.field.as_str().to_ascii_lowercase(),h.value.as_str())).collect::<Vec<_>>().join("\n");
    rec2.lock().unwrap().push((url.clone(),headers,body));
    let failing=fail2.lock().unwrap().iter().any(|f|url.starts_with(f.as_str()));
    let resp=if failing{"{}".to_string()}
     else if url.starts_with("/aliyun"){r#"{"Code":"200","Data":{"Translated":"上文译文。\n阿里当前译文。"}}"#.into()}
     else if url.contains("machine-translation"){r#"{"translated_text":"上文译文。\n华为当前译文。","from":"en","to":"zh"}"#.into()}
     else if url.starts_with("/caiyun"){r#"{"target":"上文译文。\n彩云当前译文。","rc":0}"#.into()}
     else if url.starts_with("/deepl"){r#"{"translations":[{"detected_source_language":"EN","text":"DeepL当前译文。"}]}"#.into()}
     else if url.starts_with("/mymemory"){r#"{"responseData":{"translatedText":"上文译文。\n记忆当前译文。"},"responseStatus":200}"#.into()}
     else if url.starts_with("/azure"){r#"[{"translations":[{"text":"上文译文。\n微软当前译文。"}]}]"#.into()}
     else{"{}".into()};
    let h=tiny_http::Header::from_bytes(&b"Content-Type"[..],&b"application/json"[..]).unwrap();
    req.respond(tiny_http::Response::from_string(resp).with_header(h)).ok();
   }});
  let dir=std::env::temp_dir().join(format!("translate-keys-mock-{}",std::process::id()));
  std::fs::create_dir_all(&dir).unwrap();
  std::env::set_var("DATA_DIR",dir.to_str().unwrap());
  std::env::set_var("ALIYUN_TRANSLATE_URL",format!("http://127.0.0.1:{}/aliyun",port));
  std::env::set_var("HUAWEI_TRANSLATE_URL",format!("http://127.0.0.1:{}",port));
  std::env::set_var("CAIYUN_TRANSLATE_URL",format!("http://127.0.0.1:{}/caiyun",port));
  std::env::set_var("DEEPL_TRANSLATE_URL",format!("http://127.0.0.1:{}/deepl",port));
  std::env::set_var("MYMEMORY_TRANSLATE_URL",format!("http://127.0.0.1:{}/mymemory",port));
  std::env::set_var("AZURE_TRANSLATE_URL",format!("http://127.0.0.1:{}/azure",port));
  std::env::set_var("GOOGLE_TRANSLATE_URL",format!("http://127.0.0.1:{}/google",port));
  let mk_global=|f:&dyn Fn(&mut super::Global)|{
   let mut g=super::Global{channels:vec![],tokens:vec![],token_required:false,epg_url:super::DEFAULT_EPG_URL.into(),states:std::collections::HashMap::new(),fontsize:36,bottom:70,maxchars:30,res:540,idle:90,maxch:2,asrmax:2,glossary:super::default_glossary().to_string(),audio_pre:true,asr_model:"sensevoice".into(),
    azure_key:String::new(),azure_region:"westus2".into(),tencent_id:String::new(),tencent_key:String::new(),admin_hash:String::new(),
    volc_ak:String::new(),volc_sk:String::new(),niu_key:String::new(),aliyun_id:String::new(),aliyun_secret:String::new(),
    huawei_ak:String::new(),huawei_sk:String::new(),huawei_project:String::new(),huawei_region:"cn-north-4".into(),
    caiyun_token:String::new(),mymemory_email:String::new(),deepl_key:String::new(),engine_order:super::default_engine_order(),engine_off:vec![],log:vec![]};
   f(&mut g);Arc::new(Mutex::new(g))};
  let chan=|tmode:&str,lang:&str|super::Channel{id:"t".into(),name:"测试台".into(),logo:String::new(),tvg_id:String::new(),src:String::new(),
   engine:"auto".into(),lang:lang.into(),tmode:tmode.into(),group:"g".into()};
  let ctx="The mayor spoke today.";
  // 1. aliyun: signed RPC form, context sent, last line shown
  let g=mk_global(&|g|{g.aliyun_id="testid".into();g.aliyun_secret="testsecret".into();});
  let (out,orig)=super::translate_chain(&g,&chan("aliyun","en"),"Markets rose sharply.","en",ctx);
  assert_eq!(out,"阿里当前译文。");assert!(!orig);
  {let r=rec.lock().unwrap();let (url,_,body)=r.last().unwrap();
   assert!(url.starts_with("/aliyun"));
   assert!(body.contains("Action=TranslateGeneral")&&body.contains("Signature=")&&body.contains("SignatureMethod=HMAC-SHA1"));
   assert!(body.contains("SourceLanguage=en")&&body.contains("TargetLanguage=zh"));
   assert!(body.contains("%0A"),"context newline in SourceText: {}",body);}
  // 2. huawei: SDK-HMAC-SHA256 auth + X-Sdk-Date, en->zh body
  let g=mk_global(&|g|{g.huawei_ak="AK".into();g.huawei_sk="SK".into();g.huawei_project="proj1".into();});
  let (out,_)=super::translate_chain(&g,&chan("huawei","en"),"Stocks fell today.","en",ctx);
  assert_eq!(out,"华为当前译文。");
  {let r=rec.lock().unwrap();let (url,headers,body)=r.last().unwrap();
   assert!(url.contains("/v1/proj1/machine-translation/text-translation"));
   assert!(headers.contains("authorization:SDK-HMAC-SHA256 Access=AK"));
   assert!(headers.contains("x-sdk-date:"));
   assert!(body.contains(r#""from":"en""#)&&body.contains(r#""to":"zh""#));}
  // 3. caiyun: token header + en2zh
  let g=mk_global(&|g|{g.caiyun_token="tok123".into();});
  let (out,_)=super::translate_chain(&g,&chan("caiyun","en"),"Rain is expected.","en",ctx);
  assert_eq!(out,"彩云当前译文。");
  {let r=rec.lock().unwrap();let (_,headers,body)=r.last().unwrap();
   assert!(headers.contains("x-authorization:token tok123"));
   assert!(body.contains(r#""trans_type":"en2zh""#));}
  // 4. deepl: native context param, text is current sentence only
  let g=mk_global(&|g|{g.deepl_key="key123:fx".into();});
  let (out,_)=super::translate_chain(&g,&chan("deepl","en"),"The bridge opens soon.","en",ctx);
  assert_eq!(out,"DeepL当前译文。");
  {let r=rec.lock().unwrap();let (_,headers,body)=r.last().unwrap();
   assert!(headers.contains("authorization:DeepL-Auth-Key key123:fx"));
   let v:serde_json::Value=serde_json::from_str(body).unwrap();
   assert_eq!(v["text"][0],"The bridge opens soon.");
   assert_eq!(v["context"],ctx);
   assert_eq!(v["source_lang"],"EN");assert_eq!(v["target_lang"],"ZH-HANS");}
  // 5. mymemory: langpair + de email in query
  let g=mk_global(&|g|{g.mymemory_email="a@b.com".into();});
  let (out,_)=super::translate_chain(&g,&chan("mymemory","en"),"Traffic is heavy.","en",ctx);
  assert_eq!(out,"记忆当前译文。");
  {let r=rec.lock().unwrap();let (url,_,_)=r.last().unwrap();
   assert!(url.contains("langpair=en%7Czh-CN"),"{}",url);
   assert!(url.contains("de=a%40b.com"),"{}",url);}
  // 6. cantonese + caiyun primary: caiyun skipped, azure used
  let before=rec.lock().unwrap().len();
  let g=mk_global(&|g|{g.caiyun_token="tok123".into();g.azure_key="az".into();});
  let (out,_)=super::translate_chain(&g,&chan("caiyun","yue"),"佢話聽日會落雨。","yue","");
  assert_eq!(out,"上文译文。 微软当前译文。"); // no ctx: whole reply flattened
  {let r=rec.lock().unwrap();
   assert!(r[before..].iter().all(|(u,_,_)|!u.starts_with("/caiyun")),"caiyun must be skipped for yue");
   assert!(r[before..].iter().any(|(u,_,_)|u.starts_with("/azure")));}
  // 7. fallback: aliyun fails -> huawei succeeds (unconfigured skipped)
  fail.lock().unwrap().push("/aliyun".into());
  let before=rec.lock().unwrap().len();
  let g=mk_global(&|g|{g.aliyun_id="i".into();g.aliyun_secret="s".into();
   g.huawei_ak="AK".into();g.huawei_sk="SK".into();g.huawei_project="proj1".into();});
  let (out,_)=super::translate_chain(&g,&chan("aliyun","en"),"A new record was set.","en",ctx);
  assert_eq!(out,"华为当前译文。");
  {let r=rec.lock().unwrap();let urls:Vec<&str>=r[before..].iter().map(|(u,_,_)|u.as_str()).collect();
   assert!(urls[0].starts_with("/aliyun")&&urls[1].contains("machine-translation"),"{:?}",urls);}
  // usage counting: aliyun month = ctx+current chars of case 1 only
  // (failed call in case 7 not counted); deepl total = current only
  // (context not billed); mymemory in day bucket.
  let usage=super::usage_load_from(&format!("{}/usage.json",dir.to_str().unwrap()));
  let month=&usage[&super::bj_month()];
  assert_eq!(month["aliyun"],(ctx.chars().count()+1+"Markets rose sharply.".chars().count()) as u64);
  assert_eq!(month["huawei"],2*(ctx.chars().count()+1) as u64+"Stocks fell today.".chars().count() as u64+"A new record was set.".chars().count() as u64);
  assert_eq!(usage["total"]["deepl"],"The bridge opens soon.".chars().count() as u64);
  let today=&usage[&super::bj_time()[..10]];
  assert_eq!(today["mymemory"],(ctx.chars().count()+1+"Traffic is heavy.".chars().count()) as u64);
 }

 // Mock HLS segment server: per-connection rate limit simulates the
 // NAS->VPS single-connection throttle (~120KB/s = 0.95Mbps).
 struct Throttled{data:std::io::Cursor<Vec<u8>>,rate:f64,start:std::time::Instant,sent:usize}
 impl std::io::Read for Throttled{
  fn read(&mut self,buf:&mut [u8])->std::io::Result<usize>{
   let cap=buf.len().min(8192);
   let n=std::io::Read::read(&mut self.data,&mut buf[..cap])?;
   self.sent+=n;
   let want=std::time::Duration::from_secs_f64(self.sent as f64/self.rate);
   let elapsed=self.start.elapsed();
   if want>elapsed{std::thread::sleep(want-elapsed);}
   Ok(n)
  }
 }
 fn mock_segment_server(data:Vec<u8>,rate:f64,support_range:bool)->String{
  let server=std::sync::Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
  let addr=server.server_addr().to_ip().unwrap();
  let srv=server.clone();
  std::thread::spawn(move||{
   for req in srv.incoming_requests(){
    let data=data.clone();
    std::thread::spawn(move||{
     let range=req.headers().iter()
      .find(|h|h.field.as_str().to_ascii_lowercase()=="range")
      .map(|h|h.value.as_str().to_string());
     let (status,body,cr)=match (support_range,range){
      (true,Some(r))=>{
       let spec=r.trim_start_matches("bytes=");
       let (a,b)=spec.split_once('-').unwrap();
       let start:usize=a.parse().unwrap();
       let end:usize=if b.is_empty(){data.len()-1}else{b.parse().unwrap()};
       let end=end.min(data.len()-1);
       (206,data[start..=end].to_vec(),
        Some(format!("bytes {}-{}/{}",start,end,data.len())))
      }
      _=>(200,data.clone(),None),
     };
     let len=body.len();
     let reader=Throttled{data:std::io::Cursor::new(body),rate,
      start:std::time::Instant::now(),sent:0};
     let mut resp=tiny_http::Response::new(
      tiny_http::StatusCode(status),vec![],reader,Some(len),None);
     if let Some(cr)=cr{
      resp=resp.with_header(tiny_http::Header::from_bytes(
       &b"Content-Range"[..],cr.as_bytes()).unwrap());
     }
     req.respond(resp).ok();
    });
   }
  });
  format!("http://{}/seg.ts",addr)
 }
 fn fake_ts(len:usize)->Vec<u8>{
  let mut d:Vec<u8>=(0..len).map(|i|(i%251)as u8).collect();
  d[0]=0x47;d[188]=0x47;d
 }
 #[test]
 fn parallel_range_download_beats_throttled_single(){
  let data=fake_ts(2_340_000); // 576p segment size
  let url=mock_segment_server(data.clone(),120_000.0,true);
  let t0=std::time::Instant::now();
  let single=download_single(&url).expect("single download");
  let single_t=t0.elapsed().as_secs_f64();
  assert_eq!(single,data);
  let path=format!("{}/parallel-test-seg.ts",std::env::temp_dir().display());
  let t0=std::time::Instant::now();
  assert!(download_segment(&url,&path),"parallel download");
  let par_t=t0.elapsed().as_secs_f64();
  assert_eq!(std::fs::read(&path).unwrap(),data); // assembled == original
  println!("MOCK single={:.2}s parallel4={:.2}s speedup={:.2}x",
   single_t,par_t,single_t/par_t);
  assert!(par_t<single_t/2.0,"parallel {:.2}s not < half of single {:.2}s",par_t,single_t);
 }
 #[test]
 fn download_falls_back_when_range_unsupported(){
  let data=fake_ts(300_000);
  let url=mock_segment_server(data.clone(),5_000_000.0,false);
  let path=format!("{}/parallel-test-norange.ts",std::env::temp_dir().display());
  assert!(download_segment(&url,&path));
  assert_eq!(std::fs::read(&path).unwrap(),data);
 }

 #[test]
 fn base_url_https_proxy_with_port(){
  assert_eq!(base_url("tra.example.com:1243",Some("https"),"1239"),"https://tra.example.com:1243");
  // forwarded chain: first proto/host wins, case-insensitive
  assert_eq!(base_url("tra.example.com:1243, other",Some("HTTPS, http"),"1239"),"https://tra.example.com:1243");
 }
 #[test]
 fn base_url_https_proxy_no_port(){
  assert_eq!(base_url("tra.example.com",Some("https"),"1239"),"https://tra.example.com");
 }
 #[test]
 fn base_url_http_direct_keeps_sub_port(){
  assert_eq!(base_url("192.168.1.10:1239",None,"1239"),"http://192.168.1.10:1239");
  assert_eq!(base_url("nas.local",Some("http"),"1239"),"http://nas.local:1239");
  // bogus proto falls back to http direct form
  assert_eq!(base_url("nas.local:1239",Some("ftp"),"1239"),"http://nas.local:1239");
 }
 #[test]
 fn base_url_no_host_fallback(){
  assert_eq!(base_url("",None,"1239"),"http://127.0.0.1:1239");
  assert_eq!(base_url("",Some("https"),"1239"),"http://127.0.0.1:1239");
 }

 #[test]
 fn prefetch_scheduler_order_window_gap_skip(){
  let mut pf=super::Prefetch::default();
  pf.init(100,5); // cold start: deliver from 103 (second-to-last)
  assert_eq!(pf.deliver,Some(103));
  for seq in 100..=104{pf.offer(seq,format!("http://x/{}.ts",seq));}
  pf.offer(120,"http://x/120.ts".into()); // beyond window: ignored
  let started=pf.startable(4);
  assert_eq!(started.iter().map(|(s,_)|*s).collect::<Vec<_>>(),vec![103,104]);
  // out-of-order completion: 104 done first, nothing deliverable yet
  pf.complete(104,Some("/tmp/104.ts".into()));
  assert!(pf.deliverable().is_empty());
  // 103 fails: delivered as skip, then 104 in order
  pf.complete(103,None);
  let d=pf.deliverable();
  assert_eq!(d,vec![(103,None),(104,Some("/tmp/104.ts".to_string()))]);
  assert_eq!(pf.deliver,Some(105));
  // gap: playlist jumped past delivery seq never started
  pf.gap_jump(110);
  assert_eq!(pf.deliver,Some(110));
  // window cap: only seqs < deliver+8 accepted
  for seq in 110..=125{pf.offer(seq,format!("http://x/{}.ts",seq));}
  assert_eq!(pf.queue.len(),8);
  // parallelism cap
  let started=pf.startable(4);
  assert_eq!(started.len(),4);
  assert!(pf.startable(4).is_empty());
 }
 #[test]
 fn prefetch_parallel_segments_beat_sequential_no_range(){
  // throttled-like: Range unsupported, per-connection throttle 120KB/s.
  // 5 segments x 468KB (1/5 of a 576p segment, same ratio).
  let data=fake_ts(468_000);
  let url=mock_segment_server(data.clone(),120_000.0,false);
  let dir=std::env::temp_dir();
  // sequential (old capture behaviour)
  let t0=std::time::Instant::now();
  for i in 0..5{
   let path=format!("{}/prefetch-seq-{}.ts",dir.display(),i);
   assert!(download_segment(&url,&path));
   assert_eq!(std::fs::read(&path).unwrap(),data);
  }
  let seq_t=t0.elapsed().as_secs_f64();
  // 4-parallel prefetch via scheduler, deliver in order
  let mut pf=super::Prefetch::default();
  pf.init(0,2); // deliver from 0 for the test
  pf.deliver=Some(0);
  for seq in 0..5{pf.offer(seq,url.clone());}
  let (rtx,rrx)=std::sync::mpsc::channel::<(u64,Option<String>)>();
  let t0=std::time::Instant::now();
  let mut first_t=None;let mut delivered=vec![];
  while delivered.len()<5{
   for (seq,u) in pf.startable(4){
    let path=format!("{}/prefetch-par-{}.ts",dir.display(),seq);
    let rtx2=rtx.clone();
    std::thread::spawn(move||{
     let ok=download_segment(&u,&path);
     let _=rtx2.send((seq,if ok{Some(path)}else{None}));
    });
   }
   let (seq,path)=rrx.recv().unwrap();
   pf.complete(seq,path);
   for (d,p) in pf.deliverable(){
    if first_t.is_none(){first_t=Some(t0.elapsed().as_secs_f64());}
    assert_eq!(std::fs::read(p.unwrap()).unwrap(),data);
    delivered.push(d);
   }
  }
  let par_t=t0.elapsed().as_secs_f64();
  assert_eq!(delivered,vec![0,1,2,3,4]);
  println!("PREFETCH sequential={:.2}s parallel4={:.2}s first={:.2}s speedup={:.2}x",
   seq_t,par_t,first_t.unwrap(),seq_t/par_t);
  assert!(par_t<seq_t/1.8,"parallel {:.2}s not much faster than sequential {:.2}s",par_t,seq_t);
 }
 #[test]
 fn download_segment_404_or_dead_server_fails(){
  // dead server: connection refused -> false (capture then skips/counts)
  let path=format!("{}/prefetch-dead.ts",std::env::temp_dir().display());
  assert!(!download_segment("http://127.0.0.1:1/seg.ts",&path));
 }

 #[test]
 fn auto_decide_up_down_debounce_caps(){
  use super::{auto_decide,AutoAction};
  // Low-rendition-like: cur 576p 1.76M, higher 1080p 5.26M
  // fast network 10M: streak builds, 3rd upgrades
  let (a,st)=auto_decide(1_760_000,true,Some(5_260_000),10e6,2.0,10.0,0,60.0);
  assert_eq!((a,st),(AutoAction::Stay,1));
  let (a,st)=auto_decide(1_760_000,true,Some(5_260_000),10e6,2.0,10.0,st,60.0);
  assert_eq!((a,st),(AutoAction::Stay,2));
  let (a,_)=auto_decide(1_760_000,true,Some(5_260_000),10e6,2.0,10.0,st,60.0);
  assert_eq!(a,AutoAction::Up);
  // debounce: within 30s of last switch, never switches
  let (a,_)=auto_decide(5_260_000,true,None,0.5e6,20.0,10.0,0,10.0);
  assert_eq!(a,AutoAction::Stay);
  // slow network downgrades immediately after debounce
  let (a,_)=auto_decide(5_260_000,true,Some(8_000_000),0.5e6,5.0,10.0,0,60.0);
  assert_eq!(a,AutoAction::Down);
  // download slower than segment duration downgrades even if ewma ok
  let (a,_)=auto_decide(5_260_000,true,None,9e6,12.0,10.0,0,60.0);
  assert_eq!(a,AutoAction::Down);
  // lowest rung cannot downgrade; highest cannot upgrade
  let (a,_)=auto_decide(1_760_000,false,Some(5_260_000),0.5e6,20.0,10.0,0,60.0);
  assert_eq!(a,AutoAction::Stay);
  let (a,_)=auto_decide(5_260_000,true,None,50e6,1.0,10.0,2,60.0);
  assert_eq!(a,AutoAction::Stay);
  // mid speed: no flap (above cur*1.1, below higher*1.5)
  let (a,st)=auto_decide(1_760_000,true,Some(5_260_000),4e6,4.0,10.0,2,60.0);
  assert_eq!((a,st),(AutoAction::Stay,0));
  // no bitrate info: stay
  let (a,_)=auto_decide(0,true,Some(0),10e6,1.0,10.0,2,60.0);
  assert_eq!(a,AutoAction::Stay);
  // ewma smoothing
  assert!((super::ewma_update(None,10.0)-10.0).abs()<1e-9);
  assert!((super::ewma_update(Some(10.0),0.0)-6.0).abs()<1e-9);
 }
 #[test]
 fn fontsize_clamp_20_to_150(){
  assert_eq!(super::clamp_fontsize(0),20);
  assert_eq!(super::clamp_fontsize(19),20);
  assert_eq!(super::clamp_fontsize(20),20);
  assert_eq!(super::clamp_fontsize(72),72);
  assert_eq!(super::clamp_fontsize(150),150);
  assert_eq!(super::clamp_fontsize(151),150);
  assert_eq!(super::clamp_fontsize(9999),150);
 }
 #[test]
 fn token_gen_hash_expiry_toggle(){
  use super::{gen_token,sha256_hex,token_valid,SubToken,ct_eq};
  // sha256 standard vector
  assert_eq!(sha256_hex(b"abc"),"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
  let plain=gen_token();
  assert!(plain.len()>=24&&plain.chars().all(|c|c.is_ascii_hexdigit()));
  assert_ne!(plain,gen_token());
  let now=1_800_000_000u64;
  let mk=|exp:u64,en:bool|SubToken{id:"1".into(),name:"tv".into(),hash:sha256_hex(plain.as_bytes()),
    prefix:plain[..6].to_string(),created:now,expires:exp,enabled:en};
  assert!(token_valid(&[mk(0,true)],&plain,now+999_999_999)); // never expires
  assert!(token_valid(&[mk(now+86400,true)],&plain,now));
  assert!(!token_valid(&[mk(now-1,true)],&plain,now)); // expired
  assert!(!token_valid(&[mk(0,false)],&plain,now)); // disabled
  assert!(!token_valid(&[mk(0,true)],"wrong",now));
  assert!(!token_valid(&[mk(0,true)],"",now));
  assert!(!token_valid(&[mk(0,true)],&plain.to_uppercase(),now)); // case sensitive
  assert!(ct_eq("abc","abc")&&!ct_eq("abc","abd")&&!ct_eq("abc","ab"));
 }

 #[test]
 fn epg_preset_header_extinf(){
  use super::{fill_tvg_id,migrate_epg_url,sub_header,extinf,Channel,DEFAULT_EPG_URL};
  // generic rule: empty tvg-id generates from name, hand-filled kept
  assert_eq!(fill_tvg_id("频道A",""),"频道A");
  assert_eq!(fill_tvg_id("频道A-翻译",""),"频道A");
  assert_eq!(fill_tvg_id("News Channel",""),"NEWSCHANNEL");
  assert_eq!(fill_tvg_id("Sports 3",""),"SPORTS3");
  assert_eq!(fill_tvg_id("Movie-Asia_HD",""),"MOVIEASIAHD");
  assert_eq!(fill_tvg_id("频道A","custom/id"),"custom/id");
  assert_eq!(fill_tvg_id("未知台","MYID"),"MYID");
  assert_eq!(DEFAULT_EPG_URL,"");
  assert_eq!(migrate_epg_url("https://example.com/my.xml"),"https://example.com/my.xml");
  assert_eq!(migrate_epg_url(""),"");
  assert_eq!(sub_header(DEFAULT_EPG_URL),"#EXTM3U\n");
  assert_eq!(sub_header("https://example.com/epg.xml.gz"),
   "#EXTM3U x-tvg-url=\"https://example.com/epg.xml.gz\"\n");
  assert_eq!(sub_header(""),"#EXTM3U\n");
  use super::valid_epg_url;
  assert!(valid_epg_url(""));assert!(valid_epg_url("https://x/epg.xml"));
  assert!(valid_epg_url("https://x/epg.xml.gz"));assert!(valid_epg_url("http://x/EPG.XML.GZ?t=1"));
  assert!(!valid_epg_url("https://x/epg.json"));assert!(!valid_epg_url("ftp://x/epg.xml"));
  assert!(!valid_epg_url("epg.xml"));
  let c=Channel{id:"1".into(),name:"频道A".into(),logo:"http://x/l.png".into(),
   tvg_id:"频道A".into(),src:String::new(),engine:"auto".into(),
   lang:"yue".into(),tmode:"azure".into(),group:"粤语频道".into()};
  assert_eq!(extinf(&c),
   "#EXTINF:-1 tvg-id=\"频道A\" tvg-logo=\"http://x/l.png\" group-title=\"粤语频道\",频道A");
  let mut c2=c.clone();c2.tvg_id=String::new();
  assert!(!extinf(&c2).contains("tvg-id"));
 }

 // ---- Pipeline fixes: live jump / poll cadence / tail parse /
 // slow-host downgrade / 404 restart (DVR + slow source) ----
 fn make_playlist(media_seq:u64,total:usize,dur:f64,target:u64)->String{
  let mut pl=format!("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:{}\n#EXT-X-MEDIA-SEQUENCE:{}\n",target,media_seq);
  for i in 0..total{pl.push_str(&format!("#EXTINF:{:.3},\nseg{}.ts\n",dur,media_seq+i as u64));}
  pl
 }
 #[test]
 fn live_jump_large_dvr_thresholds_small_lists_unchanged(){
  use super::live_jump_target;
  // DVR: media 1000, 1875 segs, edge 2874, deliver 2860 (lag 14)
  assert_eq!(live_jump_target(2860,1000,1875,3.84),Some((2873,13,14.0*3.84)));
  // normal: lag 6 x 3.84s = 23s -> no jump; lag 7 -> jump 6
  assert_eq!(live_jump_target(2868,1000,1875,3.84),None);
  assert_eq!(live_jump_target(2867,1000,1875,3.84).map(|x|x.1),Some(6));
  // at/near edge: no jump
  assert_eq!(live_jump_target(2873,1000,1875,3.84),None);
  assert_eq!(live_jump_target(2874,1000,1875,3.84),None);
  assert_eq!(live_jump_target(2875,1000,1875,3.84),None);
  // >30s arm on long segments: lag 4 x 10s = 40s -> jump 3
  assert_eq!(live_jump_target(196,100,101,10.0),Some((199,3,40.0)));
  // one/two long segments cannot trip the time arm (jitter guard)
  assert_eq!(live_jump_target(198,100,101,20.0),None);
  assert_eq!(live_jump_target(197,100,101,11.0).map(|x|x.1),Some(2));
  // small lists keep old behaviour even when far behind:
  // 20 segs lag 14, 6 segs lag 5 -> never jump here
  assert_eq!(live_jump_target(505,500,20,6.0),None);
  assert_eq!(live_jump_target(500,500,6,10.0),None);
  // unknown durations: segment-count arm still works
  assert_eq!(live_jump_target(2860,1000,1875,0.0).map(|x|x.0),Some(2873));
 }
 #[test]
 fn poll_interval_from_target_duration(){
  use super::poll_interval_ms;
  assert_eq!(poll_interval_ms(4.0,3.84),2000); // short seg: 700ms -> 2s floor
  assert_eq!(poll_interval_ms(2.0,2.0),2000);  // floor
  assert_eq!(poll_interval_ms(6.0,6.0),3000);  // normal-like
  assert_eq!(poll_interval_ms(10.0,10.0),5000);
  assert_eq!(poll_interval_ms(20.0,20.0),5000); // cap
  assert_eq!(poll_interval_ms(0.0,3.84),2000);  // avg fallback
  assert_eq!(poll_interval_ms(0.0,0.0),2000);   // unknown -> floor
 }
 #[test]
 fn playlist_tail_parse_1875_exact_seq(){
  use super::{parse_playlist_tail,PLAYLIST_TAIL};
  let pl=make_playlist(1000,1875,3.84,4);
  let parsed=parse_playlist_tail(&pl,"https://cdn.example/live/index.m3u8",PLAYLIST_TAIL);
  assert_eq!(parsed.media_seq,1000);
  assert_eq!(parsed.total,1875);
  assert_eq!(parsed.target_dur,4.0);
  assert!((parsed.avg_dur-3.84).abs()<1e-9);
  assert!(!parsed.unsupported);
  assert_eq!(parsed.segs.len(),64);
  // tail seqs are exact: 1000+1875-64 ..= 2874, urls resolved
  assert_eq!(parsed.segs.first().unwrap().0,2811);
  assert_eq!(parsed.segs.last().unwrap().0,2874);
  assert_eq!(parsed.segs.last().unwrap().1,"https://cdn.example/live/seg2874.ts");
  assert!((parsed.segs.last().unwrap().2-3.84).abs()<1e-9);
  // cold-start init from (media_seq,total) lands second-to-last
  let mut pf=super::Prefetch::default();
  pf.init(parsed.media_seq,parsed.total);
  assert_eq!(pf.deliver,Some(2873));
 }
 #[test]
 fn playlist_tail_parse_small_and_unsupported(){
  use super::{parse_playlist_tail,PLAYLIST_TAIL};
  // Short-playlist 6 segments: tail parse returns all, seqs intact
  let pl=make_playlist(42,6,10.0,10);
  let parsed=parse_playlist_tail(&pl,"http://x/a.m3u8",PLAYLIST_TAIL);
  assert_eq!(parsed.total,6);
  assert_eq!(parsed.segs.len(),6);
  assert_eq!(parsed.segs.first().unwrap().0,42);
  assert_eq!(parsed.segs.last().unwrap().0,47);
  // fMP4/encrypted markers still detected
  let pl2="#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXT-X-MEDIA-SEQUENCE:7\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:4.0,\ns7.m4s\n";
  assert!(parse_playlist_tail(pl2,"http://x/a.m3u8",64).unsupported);
  let pl3="#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n#EXTINF:4.0,\ns0.ts\n";
  assert!(parse_playlist_tail(pl3,"http://x/a.m3u8",64).unsupported);
  // no EXTINF/target: avg 0, still counts
  let parsed=parse_playlist_tail("#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:9\na.ts\nb.ts\n","http://x/",64);
  assert_eq!((parsed.total,parsed.avg_dur),(2,0.0));
 }
 #[test]
 fn prefetch_jump_discards_backlog_keeps_edge(){
  let mut pf=super::Prefetch::default();
  pf.deliver=Some(2860);
  for seq in 2860..=2867{pf.offer(seq,format!("http://x/{}.ts",seq));}
  let started=pf.startable(2);
  assert_eq!(started.iter().map(|(s,_)|*s).collect::<Vec<_>>(),vec![2860,2861]);
  pf.complete(2862,Some("/tmp/old.ts".into())); // done backlog (not started: direct)
  // jump to second-to-last of edge 2874
  assert_eq!(pf.jump_to(2873),13);
  assert_eq!(pf.deliver,Some(2873));
  assert!(pf.queue.is_empty()&&pf.inflight.is_empty()&&pf.done.is_empty());
  // late completion of a skipped segment is dropped, not parked
  pf.complete(2860,Some("/tmp/late.ts".into()));
  assert!(pf.done.is_empty());
  // already-fetched edge segments survive a jump
  pf.offer(2873,"http://x/2873.ts".into());
  pf.offer(2874,"http://x/2874.ts".into());
  pf.complete(2874,Some("/tmp/2874.ts".into()));
  assert_eq!(pf.jump_to(2873),0); // no-op at target
  assert_eq!(pf.done.len(),1);
  // abandon removes queue+inflight (gone segment path)
  pf.abandon(2873);
  assert_eq!(pf.queue.keys().cloned().collect::<Vec<_>>(),vec![2874]);
  pf.abandon(2874);
  assert!(pf.queue.is_empty());
 }
 #[test]
 fn slow_host_memory_and_concurrency_policy(){
  use super::{host_key,probe_is_slow,range_parts_for,prefetch_parallel_for,
   HostMemory,HostMode,PROBE_SLOW_SECS};
  assert_eq!(host_key("https://cdn.example:8443/a/b.ts?x=1"),"https://cdn.example:8443");
  assert_eq!(host_key("http://127.0.0.1:1234/seg.ts"),"http://127.0.0.1:1234");
  assert!(probe_is_slow(3.0,PROBE_SLOW_SECS));
  assert!(!probe_is_slow(0.5,PROBE_SLOW_SECS));
  let mut mem=HostMemory::default();
  let url="https://slow.example/seg1.ts";
  assert_eq!(mem.mode(url,1000),HostMode::Normal);
  mem.mark(url,HostMode::SingleSlow,1000);
  // same host, different path: remembered slow; other host unaffected
  assert!(mem.is_slow("https://slow.example/seg2.ts",1100));
  assert!(!mem.is_slow("https://fast.example/seg2.ts",1100));
  // memory expires after TTL -> probe again
  assert_eq!(mem.mode(url,1000+901),HostMode::Normal);
  // no-range is single-connection but NOT slow (prefetch stays 4)
  mem.mark("http://slow.example/s.ts",HostMode::SingleNoRange,2000);
  assert_eq!(mem.mode("http://slow.example/s.ts",2100),HostMode::SingleNoRange);
  assert!(!mem.is_slow("http://slow.example/s.ts",2100));
  // concurrency policy: short seg / slow host downgrade, normal kept
  assert_eq!(prefetch_parallel_for(3.84,false),2);
  assert_eq!(prefetch_parallel_for(10.0,true),2);
  assert_eq!(prefetch_parallel_for(6.0,false),4);
  assert_eq!(prefetch_parallel_for(10.0,false),4);
  assert_eq!(prefetch_parallel_for(0.0,false),4);
  assert_eq!(range_parts_for(3.84,false),2);
  assert_eq!(range_parts_for(3.84,true),1);
  assert_eq!(range_parts_for(10.0,false),4);
 }
 #[test]
 fn gone_404_restart_decision_and_cap(){
  use super::{is_gone_status,should_restart_on_gone,gone_restart_next};
  assert!(is_gone_status(404)&&is_gone_status(410));
  assert!(!is_gone_status(200)&&!is_gone_status(503)&&!is_gone_status(429));
  // blocking delivery -> restart; already jumped past -> ignore
  assert!(should_restart_on_gone(100,Some(100)));
  assert!(should_restart_on_gone(105,Some(100)));
  assert!(!should_restart_on_gone(99,Some(100)));
  assert!(should_restart_on_gone(100,None));
  // cap: 3 consecutive restarts without delivery, then fallback;
  // a delivered segment resets the counter
  assert_eq!(gone_restart_next(0,false),Some(1));
  assert_eq!(gone_restart_next(1,false),Some(2));
  assert_eq!(gone_restart_next(2,false),Some(3));
  assert_eq!(gone_restart_next(3,false),None);
  assert_eq!(gone_restart_next(3,true),Some(1));
 }
 #[test]
 fn download_slow_probe_remembered_single_and_gone_404(){
  use super::{download_segment_inner,HostMemory,HostMode,SegDl};
  // Mock CDN: Range probe (bytes=0-0) answers after 600ms; segment
  // itself is fast. Counts total/range requests.
  let data=fake_ts(300_000);
  let counts=std::sync::Arc::new(std::sync::Mutex::new((0usize,0usize)));
  let server=std::sync::Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
  let addr=server.server_addr().to_ip().unwrap();
  let srv=server.clone();let counts2=counts.clone();let data2=data.clone();
  std::thread::spawn(move||{
   for req in srv.incoming_requests(){
    let counts=counts2.clone();let data=data2.clone();
    std::thread::spawn(move||{
     let is_range=req.headers().iter()
      .any(|h|h.field.as_str().to_ascii_lowercase()=="range");
     {let mut c=counts.lock().unwrap();c.0+=1;if is_range{c.1+=1;}}
     if req.url().contains("gone"){
      req.respond(tiny_http::Response::empty(404)).ok();return;
     }
     if is_range{
      // slow 206 probe answer (1 byte + total), like a struggling CDN
      std::thread::sleep(std::time::Duration::from_millis(600));
      let cr=format!("bytes 0-0/{}",data.len());
      let resp=tiny_http::Response::from_data(data[..1].to_vec())
       .with_status_code(206)
       .with_header(tiny_http::Header::from_bytes(
        &b"Content-Range"[..],cr.as_bytes()).unwrap());
      req.respond(resp).ok();return;
     }
     req.respond(tiny_http::Response::from_data(data)).ok();
    });
   }
  });
  let dir=std::env::temp_dir();
  let path=format!("{}/pipeline-slow-probe.ts",dir.display());
  let url=format!("http://{}/seg.ts",addr);
  let memory=std::sync::Mutex::new(HostMemory::default());
  // 1st: slow probe (600ms > 200ms test threshold) -> single download
  assert_eq!(download_segment_inner(&url,&path,3.84,&memory,0.2),SegDl::Ok);
  assert_eq!(std::fs::read(&path).unwrap(),data);
  assert_eq!(*counts.lock().unwrap(),(2,1)); // probe + single
  assert_eq!(memory.lock().unwrap().mode(&url,super::now_secs()),HostMode::SingleSlow);
  // 2nd: remembered -> straight single, no new probe
  assert_eq!(download_segment_inner(&url,&path,3.84,&memory,0.2),SegDl::Ok);
  assert_eq!(*counts.lock().unwrap(),(3,1));
  // gone segment on a fresh memory: one probe, Gone, host not branded
  let gone_url=format!("http://{}/gone.ts",addr);
  let fresh=std::sync::Mutex::new(HostMemory::default());
  assert_eq!(download_segment_inner(&gone_url,&path,10.0,&fresh,0.2),SegDl::Gone);
  assert_eq!(*counts.lock().unwrap(),(4,2)); // exactly one more request
  assert_eq!(fresh.lock().unwrap().mode(&gone_url,super::now_secs()),HostMode::Normal);
  println!("SLOW-PROBE counts(total,range)={:?} second-download-probes=0 gone-requests=1",
   *counts.lock().unwrap());
 }
 #[test]
 fn integration_large_playlist_slow_source_jumps_normal_no_regression(){
  use super::{parse_playlist_tail,live_jump_target,poll_interval_ms,
   prefetch_parallel_for,PLAYLIST_TAIL};
  // --- 1875-seg DVR, 3.84s segs, slow pipeline ---
  let pl=make_playlist(1000,1875,3.84,4);
  let parsed=parse_playlist_tail(&pl,"https://cdn.example/dvr/index.m3u8",PLAYLIST_TAIL);
  let mut pf=super::Prefetch::default();
  pf.init(parsed.media_seq,parsed.total); // deliver 2873 (second-to-last)
  for (seq,u,_) in &parsed.segs{pf.offer(*seq,u.clone());}
  // short segments: only 2 concurrent downloads start
  assert_eq!(prefetch_parallel_for(parsed.avg_dur,false),2);
  let started=pf.startable(prefetch_parallel_for(parsed.avg_dur,false));
  assert_eq!(started.iter().map(|(s,_)|*s).collect::<Vec<_>>(),vec![2873,2874]);
  assert_eq!(poll_interval_ms(parsed.target_dur,parsed.avg_dur),2000);
  // pipeline stalls (slow download/encode): live window slides 12
  // segments while deliver is stuck at 2873. Old code would chase
  // the backlog forever (segments live 2h in the DVR list).
  let pl2=make_playlist(1012,1875,3.84,4);
  let parsed2=parse_playlist_tail(&pl2,"https://cdn.example/dvr/index.m3u8",PLAYLIST_TAIL);
  let deliver=pf.deliver.unwrap();
  let (target,skipped,lag_secs)=live_jump_target(
   deliver,parsed2.media_seq,parsed2.total,parsed2.avg_dur)
   .expect("large DVR lag must jump to live edge");
  assert_eq!((target,skipped),(2885,12));
  assert!(lag_secs>30.0);
  assert_eq!(pf.jump_to(target),12);
  for (seq,u,_) in &parsed2.segs{pf.offer(*seq,u.clone());}
  assert!(pf.queue.keys().all(|s|*s>=2885));
  let started=pf.startable(2);
  assert_eq!(started.iter().map(|(s,_)|*s).collect::<Vec<_>>(),vec![2885,2886]);
  println!("INTEGRATION dvr1875 lag={:.1}s skipped={} target={} poll={}ms prefetch=2",
   lag_secs,skipped,target,poll_interval_ms(parsed2.target_dur,parsed2.avg_dur));
  // --- Normal channels: no regression, no jump ---
  // normal-like 20 segs x 6s: deliver near edge, window slides 1
  let norm=parse_playlist_tail(&make_playlist(500,20,6.0,6),"http://x/norm.m3u8",PLAYLIST_TAIL);
  let mut pf=super::Prefetch::default();
  pf.init(norm.media_seq,norm.total);
  assert_eq!(pf.deliver,Some(518));
  assert_eq!(prefetch_parallel_for(norm.avg_dur,false),4);
  assert_eq!(poll_interval_ms(norm.target_dur,norm.avg_dur),3000);
  assert_eq!(live_jump_target(518,501,20,6.0),None);
  // Short 6 segs x 10s: same, old behaviour preserved
  let aj=parse_playlist_tail(&make_playlist(42,6,10.0,10),"http://x/aj.m3u8",PLAYLIST_TAIL);
  let mut pf=super::Prefetch::default();
  pf.init(aj.media_seq,aj.total);
  assert_eq!(pf.deliver,Some(46));
  assert_eq!(prefetch_parallel_for(aj.avg_dur,false),4);
  assert_eq!(live_jump_target(46,43,6,10.0),None);
  println!("INTEGRATION normal 20/6 no-jump prefetch=4 poll-norm=3000ms");
 }
}

use std::io::Read as _;
use std::collections::HashMap;
use std::io::{BufRead,BufReader,Read,Write};
use std::process::{Command,Stdio};
use std::sync::{Arc,Condvar,Mutex};
use std::time::{Instant,SystemTime,UNIX_EPOCH};
#[derive(Clone)]
struct Channel{id:String,name:String,logo:String,src:String,engine:String,lang:String,tmode:String,group:String}
struct ChanState{last_req:Instant,running:bool,seq:u64,dead:bool,gen:u64,last_stop:Option<Instant>,ready:bool,started:Instant}
struct Global{channels:Vec<Channel>,states:HashMap<String,ChanState>,fontsize:u32,bottom:u32,maxchars:u32,res:u32,idle:u64,maxch:usize,asrmax:usize,azure_key:String,azure_region:String,tencent_id:String,tencent_key:String,admin_hash:String,volc_ak:String,volc_sk:String,niu_key:String,log:Vec<String>}
type G=Arc<Mutex<Global>>;
fn now_id()->String{format!("{}",SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis())}
fn save(g:&G){let s=g.lock().unwrap();let mut arr=vec![];for c in &s.channels{arr.push(serde_json::json!({"id":c.id,"name":c.name,"logo":c.logo,"src":c.src,"engine":c.engine,"lang":c.lang,"tmode":c.tmode,"group":c.group}));}
 let v=serde_json::json!({"channels":arr,"fontsize":s.fontsize,"bottom":s.bottom,"maxchars":s.maxchars,"res":s.res,"idle":s.idle,"maxch":s.maxch,"asrmax":s.asrmax,"azure_key":s.azure_key,"azure_region":s.azure_region,"tencent_id":s.tencent_id,"tencent_key":s.tencent_key,"admin_hash":s.admin_hash,"volc_ak":s.volc_ak,"volc_sk":s.volc_sk,"niu_key":s.niu_key});
 std::fs::write(&format!("{}/config.json",data_dir()),v.to_string()).ok();}
fn load()->Global{
 let mut g=Global{channels:vec![],states:HashMap::new(),fontsize:36,bottom:70,maxchars:30,res:540,idle:90,maxch:2,asrmax:2,azure_key:String::new(),azure_region:"westus2".into(),tencent_id:String::new(),tencent_key:String::new(),admin_hash:String::new(),volc_ak:String::new(),volc_sk:String::new(),niu_key:String::new(),log:vec![]};
 if let Ok(t)=std::fs::read_to_string(&format!("{}/config.json",data_dir())){if let Ok(v)=serde_json::from_str::<serde_json::Value>(&t){
  g.fontsize=v["fontsize"].as_u64().unwrap_or(36)as u32; g.bottom=v["bottom"].as_u64().unwrap_or(70)as u32; g.maxchars=v["maxchars"].as_u64().unwrap_or(30)as u32; g.res=v["res"].as_u64().unwrap_or(540)as u32; g.idle=v["idle"].as_u64().unwrap_or(90); g.maxch=v["maxch"].as_u64().unwrap_or(2)as usize; g.asrmax=(v["asrmax"].as_u64().unwrap_or(2)as usize).clamp(1,4);
  g.azure_key=v["azure_key"].as_str().unwrap_or("").into(); g.azure_region=v["azure_region"].as_str().unwrap_or("westus2").into();
  g.tencent_id=v["tencent_id"].as_str().unwrap_or("").into(); g.tencent_key=v["tencent_key"].as_str().unwrap_or("").into(); g.admin_hash=v["admin_hash"].as_str().unwrap_or("").into(); g.volc_ak=v["volc_ak"].as_str().unwrap_or("").into(); g.volc_sk=v["volc_sk"].as_str().unwrap_or("").into(); g.niu_key=v["niu_key"].as_str().unwrap_or("").into();
  if g.azure_key.is_empty(){g.azure_key=std::env::var("AZURE_TRANSLATOR_KEY").unwrap_or_default();}
  if g.tencent_id.is_empty(){g.tencent_id=std::env::var("TENCENT_SECRET_ID").unwrap_or_default();}
  if g.tencent_key.is_empty(){g.tencent_key=std::env::var("TENCENT_SECRET_KEY").unwrap_or_default();}
  if g.volc_ak.is_empty(){g.volc_ak=std::env::var("VOLC_AK").unwrap_or_default();}
  if g.volc_sk.is_empty(){g.volc_sk=std::env::var("VOLC_SK").unwrap_or_default();}
  if g.niu_key.is_empty(){g.niu_key=std::env::var("NIU_APIKEY").unwrap_or_default();}
  if let Some(a)=v["channels"].as_array(){for c in a{g.channels.push(Channel{id:c["id"].as_str().unwrap_or("").into(),name:c["name"].as_str().unwrap_or("").into(),logo:c["logo"].as_str().unwrap_or("").into(),src:c["src"].as_str().unwrap_or("").into(),engine:c["engine"].as_str().unwrap_or("auto").into(),lang:c["lang"].as_str().unwrap_or("auto").into(),tmode:c["tmode"].as_str().unwrap_or("online").into(),group:c["group"].as_str().unwrap_or(if c["lang"].as_str()==Some("yue"){"粤语台"}else{"英文频道"}).into()});}}}}
 // No bundled default channel (Miller, 2026-12-17): a fresh install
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
// Translation quota counting (Miller, 2026-12-17): Azure Translator F0 and
// Volcengine machine translation both give 2,000,000 free source characters
// per month; Volcengine has no per-character usage alert, so the container
// counts itself. Successful Azure/Volc calls add the source text's Unicode
// character count (same basis as both providers' billing). Cache hits and
// failed calls are not counted. Persisted to /data/usage.json bucketed by
// Beijing calendar month, last 6 months kept; a new month starts at 0.
// Counting starts at deployment: earlier same-month usage is unknown here,
// the provider bill remains authoritative.
const QUOTA_LIMIT:u64=2_000_000; // azure + volc free chars/month
const NIU_DAY_LIMIT:u64=200_000; // niu free chars/day
// month "YYYY-MM" -> (azure, volc, tencent, niu); niu also keeps day
// buckets "YYYY-MM-DD" -> (0,0,0,niu_today). Homepage shows a quota card
// for every service whose key is filled on the keys page (Miller,
// 2026-12-17): azure/volc monthly free quota, tencent monthly usage with
// estimated cost (no free quota, 58 CNY per 1M chars), niu daily free
// quota plus monthly total. Google needs no key and is not counted.
type UsageMap=std::collections::BTreeMap<String,(u64,u64,u64,u64)>;
static USAGE:Mutex<Option<UsageMap>>=Mutex::new(None);
fn bj_month()->String{bj_time()[..7].to_string()}
fn usage_path()->String{format!("{}/usage.json",data_dir())}
fn usage_load_from(path:&str)->UsageMap{
 let mut map=UsageMap::new();
 if let Ok(t)=std::fs::read_to_string(path){
  if let Ok(v)=serde_json::from_str::<serde_json::Value>(&t){
   if let Some(obj)=v.as_object(){
    for (m,e) in obj{map.insert(m.clone(),(e["azure"].as_u64().unwrap_or(0),e["volc"].as_u64().unwrap_or(0),e["tencent"].as_u64().unwrap_or(0),e["niu"].as_u64().unwrap_or(0)));}}}}
 map}
fn usage_save_to(path:&str,map:&UsageMap){
 let mut obj=serde_json::Map::new();
 for (m,(a,v,t,n)) in map{obj.insert(m.clone(),serde_json::json!({"azure":a,"volc":v,"tencent":t,"niu":n}));}
 std::fs::write(path,serde_json::Value::Object(obj).to_string()).ok();}
fn usage_add_to(map:&mut UsageMap,bucket:&str,svc:&str,chars:u64)->u64{
 let e=map.entry(bucket.to_string()).or_insert((0,0,0,0));
 match svc{"azure"=>e.0+=chars,"volc"=>e.1+=chars,"tencent"=>e.2+=chars,"niu"=>e.3+=chars,_=>{}}
 let total=match svc{"azure"=>e.0,"volc"=>e.1,"tencent"=>e.2,_=>e.3};
 // keep only the most recent 6 month buckets and 8 day buckets
 for (len,keep) in [(7usize,6usize),(10,8)]{
  loop{let keys:Vec<String>=map.keys().filter(|k|k.len()==len).cloned().collect();
   if keys.len()<=keep{break;}map.remove(&keys[0]);}}
 total}
// Returns the new month total for svc; caller logs threshold crossings.
// Returns (month_total, day_total); day_total only meaningful for niu.
fn usage_add(svc:&str,chars:u64)->(u64,u64){
 let mut guard=USAGE.lock().unwrap();
 let map=guard.get_or_insert_with(||usage_load_from(&usage_path()));
 let month_total=usage_add_to(map,&bj_month(),svc,chars);
 let day_total=if svc=="niu"{usage_add_to(map,&bj_time()[..10],svc,chars)}else{0};
 usage_save_to(&usage_path(),map);
 (month_total,day_total)}
fn usage_current()->(String,u64,u64,u64,u64,u64){
 let month=bj_month();
 let mut guard=USAGE.lock().unwrap();
 let map=guard.get_or_insert_with(||usage_load_from(&usage_path()));
 let (a,v,t,n)=map.get(&month).cloned().unwrap_or((0,0,0,0));
 let niu_today=map.get(&bj_time()[..10]).map(|e|e.3).unwrap_or(0);
 (month,a,v,t,n,niu_today)}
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
// 2026-12-17 NAS log: CNN/Jade/NBC recognised simultaneously, the N100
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
// P0: fallback chain. Primary service first, then the other configured
// services; only services with keys filled are tried. Cantonese keeps
// Azure -> Tencent -> local dictionary. Returns (text, is_original):
// when everything fails the original text is shown instead of a blank.
fn translate_chain(g:&G,ch:&Channel,text:&str,sl:&str)->(String,bool){
 if ch.tmode=="local"{
  return if ch.lang=="yue"{(yue_to_mandarin(text),false)}else{(text.to_string(),true)};
 }
 let (azure_key,azure_region,tencent_id,tencent_key,volc_ak,volc_sk,niu_key)={
  let s=g.lock().unwrap();
  (s.azure_key.clone(),s.azure_region.clone(),s.tencent_id.clone(),s.tencent_key.clone(),s.volc_ak.clone(),s.volc_sk.clone(),s.niu_key.clone())};
 let cache_key=format!("{}|{}",sl,text);
 if let Some(hit)=cache_get(&cache_key){
  log(g,format!("[{}] 翻译缓存命中",ch.name));
  return (hit,false);
 }
 let yue=ch.lang=="yue"||sl=="yue";
 let mut order:Vec<&str>=vec![];
 let primary=if ["google","azure","tencent","volc","niu"].contains(&ch.tmode.as_str()){ch.tmode.as_str()}else if yue{"azure"}else{"google"};
 order.push(primary);
 for svc in ["azure","volc","google","tencent","niu"]{if svc!=primary{order.push(svc);}}
 if yue{order.retain(|s|*s=="azure"||*s=="tencent");}
 for svc in order{
  let r=match svc{
   "google"=>google_translate(g,text,sl),
   "azure"=>if azure_key.is_empty(){None}else{azure_translate(text,sl,&azure_key,&azure_region)},
   "tencent"=>if tencent_id.is_empty()||tencent_key.is_empty(){None}else{tencent_translate(text,sl,&tencent_id,&tencent_key)},
   "volc"=>if volc_ak.is_empty()||volc_sk.is_empty(){None}else{volc_translate(text,sl,&volc_ak,&volc_sk)},
   "niu"=>if niu_key.is_empty(){None}else{niu_translate(text,sl,&niu_key)},
   _=>None,
  };
  if ["azure","volc","tencent","niu"].contains(&svc)&&matches!(&r,Some(zh) if !zh.trim().is_empty()){
   let chars=text.chars().count() as u64;
   let (month_total,day_total)=usage_add(svc,chars);
   let (total,limit,period,name)=match svc{
    "azure"=>(month_total,QUOTA_LIMIT,"本月","微软"),
    "volc"=>(month_total,QUOTA_LIMIT,"本月","火山"),
    "niu"=>(day_total,NIU_DAY_LIMIT,"今日","小牛"),
    _=>(0,1,"","")};
   if limit>1{
    let pct=total as f64*100.0/limit as f64;
    let before=(total-chars) as f64*100.0/limit as f64;
    for th in [80.0,95.0,100.0]{
     if before<th&&pct>=th{
      log(g,format!("[额度] {}{}已用 {} / {} 字符（{:.1}%）{}",name,period,fmt_num(total),fmt_num(limit),pct,
       if th>=100.0{"，免费额度已用完，超出开始计费"}else{"，接近免费额度上限"}));
     }}}}
  match r{
   Some(zh) if !zh.trim().is_empty()&&zh.trim()!=text.trim()=>{
    if svc!=primary{log(g,format!("[{}] {}翻译失败，已切换{}成功",ch.name,primary,svc));}
    cache_put(cache_key,zh.clone());
    return (zh,false);
   }
   _=>{log(g,format!("[{}] {}翻译失败，尝试下一个",ch.name,svc));}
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
// renditions, pull the one matching the chosen output resolution instead
// of always pulling the biggest and downscaling. Rule: smallest height
// >= target output height (540 out -> 576 Jade rendition; 720 out with
// only 576/1080 -> 1080, then scale to 720; exact 720 rendition -> 720).
// All renditions below target -> highest. No RESOLUTION anywhere ->
// approximate by BANDWIDTH (target ~6 bit/px: 540->1.75M, 720->3.1M),
// smallest bandwidth >= target, else highest. Audio-only variants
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
  // smallest height >= target; tie-break lowest bandwidth
  let mut cands:Vec<&Variant>=with_h.iter().filter(|v|v.h>=target_h).cloned().collect();
  if !cands.is_empty(){
   cands.sort_by(|a,b|a.h.cmp(&b.h).then(a.bw.cmp(&b.bw)));
   return Some(cands[0].clone());
  }
  // all below target: highest height, tie-break highest bandwidth
  let mut all=with_h.clone();
  all.sort_by(|a,b|b.h.cmp(&a.h).then(b.bw.cmp(&a.bw)));
  return Some(all[0].clone());
 }
 // No RESOLUTION info: approximate by bandwidth.
 let target_bw=(target_h as u64)*(target_h as u64)*6;
 let mut cands:Vec<&Variant>=vars.iter().filter(|v|v.bw>=target_bw).collect();
 if !cands.is_empty(){
  cands.sort_by(|a,b|a.bw.cmp(&b.bw));
  return Some(cands[0].clone());
 }
 vars.iter().max_by_key(|v|v.bw).cloned()
}
// Resolve a channel source to the rendition matching the output res.
// Non-master sources and fetch failures return the original URL (the
// ffmpeg capture fallback then handles it as before).
fn resolve_source(g:&G,ch:&Channel)->String{
 let target={let s=g.lock().unwrap();s.res};
 if let Some(pl)=fetch_text(&ch.src){
  if pl.contains("#EXT-X-STREAM-INF"){
   let vars=parse_variants(&pl,&ch.src);
   if let Some(v)=pick_variant(&vars,target){
    let desc=if v.h>0{format!("{}x{}",v.w,v.h)}else{"无分辨率信息".to_string()};
    log(g,format!("[{}] 源站选档: {} {:.2}Mbps（共{}档，目标输出{}p）",ch.name,desc,v.bw as f64/1e6,vars.len(),target));
    return v.url;
   }
  }
 }
 ch.src.clone()
}
// Direct HLS segment capture: poll the source playlist and download each
// new segment as it appears. Steady source cadence (e.g. BBC 3.84s),
// unlike ffmpeg segment-muxer capture which bursts/gaps on keyframes.
fn capture_hls(g:&G,ch:&Channel,gen:u64,url:&str,tx:&std::sync::mpsc::SyncSender<(u64,String)>)->bool{
 let url=url.to_string();
 if fetch_text(&url).is_none(){return false;}
 let capdir=format!("/tmp/{}_cap",ch.id);
 std::fs::remove_dir_all(&capdir).ok(); std::fs::create_dir_all(&capdir).ok();
 let mut next_seq:Option<u64>=None;
 let mut n:u64=0;
 let mut fail_count:u32=0;
 loop{
   {let s=g.lock().unwrap(); if let Some(st)=s.states.get(&ch.id){if st.gen!=gen||st.dead{return true;}}else{return true;}}
   let pl=match fetch_text(&url){Some(v)=>v,None=>{std::thread::sleep(std::time::Duration::from_millis(800));continue;}};
   // fMP4 (EXT-X-MAP init segment) or encrypted (EXT-X-KEY) sources cannot
   // be fed segment-by-segment; hand back to the ffmpeg capture fallback.
   if pl.contains("#EXT-X-MAP")||pl.contains("#EXT-X-KEY"){return false;}
   let mut media_seq:u64=0; let mut segs:Vec<String>=vec![];
   for line in pl.lines(){
     let line=line.trim();
     if let Some(v)=line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:"){media_seq=v.trim().parse().unwrap_or(0);}
     else if !line.is_empty()&&!line.starts_with('#'){segs.push(resolve_url(&url,line));}
   }
   if segs.is_empty(){return false;}
   let start=match next_seq{None=>{let s=media_seq+segs.len().saturating_sub(2) as u64;next_seq=Some(s);s},Some(s)=>s};
   let mut progressed=false;
   for (i,seg_url) in segs.iter().enumerate(){
     let seq_no=media_seq+i as u64;
     if seq_no<start{continue;}
     if seq_no>start{next_seq=Some(seq_no);} // gap: jump to available
     let path=format!("{}/raw{:05}.ts",capdir,n);
     // P1: 6s timeout (was 10s) + one fast retry; fail_count still counts
     // one failure per segment after both attempts.
     let mut ok=false;
     for attempt in 0..2{
      ok=agent().get(seg_url).set("User-Agent","Mozilla/5.0").timeout(std::time::Duration::from_secs(6)).call()
       .map(|r|{let mut buf=vec![];use std::io::Read;let mut rd=r.into_reader();rd.read_to_end(&mut buf).map(|_|buf.len()>10000&&buf[0]==0x47&&(buf.len()<=188||buf[188]==0x47)&&std::fs::write(&path,&buf).is_ok()).unwrap_or(false)}).unwrap_or(false);
      if ok{break;}
      if attempt==0{std::thread::sleep(std::time::Duration::from_millis(300));}
     }
     if !ok{fail_count+=1;if fail_count>=5{return false;}std::thread::sleep(std::time::Duration::from_millis(800));break;}
     fail_count=0;
     n+=1; next_seq=Some(seq_no+1); progressed=true;
     let seq={let mut s=g.lock().unwrap();let st=s.states.get_mut(&ch.id).unwrap();st.seq+=1;st.seq};
     if tx.send((seq,path)).is_err(){return true;}
   }
   if !progressed{std::thread::sleep(std::time::Duration::from_millis(700));}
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
     let src_url=resolve_source(&g2,&ch2);
     if capture_hls(&g2,&ch2,gen,&src_url,&tx){return;}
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
     let mut first_seg=true; let mut first_asr=true;
     // P1: SenseVoice daemon reader thread so reads can time out
     // (12s; first recognition after spawn 20s for model load). Queue
     // wait for the ASR permit happens before this and is not counted.
     // On timeout/EOF the daemon is killed+waited (no zombie) and respawned
     // for the next segment; this segment simply gets no subtitle rather
     // than stalling the pipeline or cold-starting Whisper (~9.6s).
     let spawn_sv=|g:&G,name:&str|->Option<(std::process::Child,std::process::ChildStdin,std::sync::mpsc::Receiver<String>)>{
       let mut child=Command::new("python3").arg(format!("{}/sensevoice.py",app_dir())).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
       let stdin=child.stdin.take()?;
       let stdout=child.stdout.take()?;
       let (ltx,lrx)=std::sync::mpsc::channel::<String>();
       std::thread::spawn(move||{
         let mut rd=BufReader::new(stdout);
         loop{let mut line=String::new();
          match rd.read_line(&mut line){Ok(0)|Err(_)=>break,Ok(_)=>{if ltx.send(line).is_err(){break;}}}}});
       log(g,format!("[{}] SenseVoice 已启动",name));
       Some((child,stdin,lrx))};
     loop{
      {let s=g2.lock().unwrap(); if let Some(st)=s.states.get(&ch2.id){if st.gen!=gen||st.dead{break;}}else{break;}}
      let (seq,raw)=match rx.recv_timeout(std::time::Duration::from_millis(500)){Ok(v)=>v,Err(std::sync::mpsc::RecvTimeoutError::Timeout)=>continue,Err(_)=>break};
      let wav=format!("/tmp/{}_a{}.wav",ch2.id,seq);
      let dur=probe_dur(&raw);
      // Cold-start fast path: the first segment of a run is published
      // without subtitles instead of waiting for SenseVoice model load +
      // ASR + translation. The daemon is spawned now so it warms up in
      // parallel; subtitles start from the second segment. No timestamp
      // shift: segment order/durations are unchanged, only the first
      // segment's burned text is blank.
      if first_seg{
        first_seg=false;
        if ch2.engine!="whisper"&&sv.is_none(){sv=spawn_sv(&g2,&ch2.name);}
        log(&g2,format!("[{}] 冷启动首分片快速通道（无字幕，字幕自第二分片起）",ch2.name));
        if tx2.send((seq,raw,dur,String::new(),false,wav)).is_err(){break;}
        continue;
      }
      if std::fs::metadata(&raw).map(|m|m.len()).unwrap_or(0)<10000{log(&g2,format!("[{}] capture fail",ch2.name));let _=tx2.send((seq,raw,dur,String::new(),false,wav));continue;}
      run("ffmpeg",&["-y","-i",&raw,"-vn","-ar","16000","-ac","1",&wav]);
      let mut text=String::new();
      // ASR permit: max 2 channels recognising at once (SenseVoice and
      // Whisper share it). Queue wait (<=20s) is separate from the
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
      if permit.is_some()&&ch2.engine!="whisper"{
        if sv.is_none(){sv=spawn_sv(&g2,&ch2.name);}
        let mut sv_dead=false;
        if let Some((_,stdin,lrx))=&mut sv{
          if writeln!(stdin,"{}",wav).is_err()||stdin.flush().is_err(){sv_dead=true;}
          else{match lrx.recv_timeout(std::time::Duration::from_secs(if first_asr{20}else{12})){
            Ok(line)=>{text=line.trim().to_string();}
            Err(_)=>{sv_dead=true;log(&g2,format!("[{}] SenseVoice 超时/无响应，重启 daemon，本分片无字幕",ch2.name));}
          }}
        }
        first_asr=false;
        if sv_dead{
          if let Some((mut child,_,_))=sv.take(){child.kill().ok();child.wait().ok();}
        }
      }
      if permit.is_some()&&ch2.engine=="whisper"{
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
      let (zh,is_orig)=if text.is_empty()||text.to_lowercase().contains("music"){(String::new(),false)}
        else if is_cjk(&text)&&ch2.lang=="auto"&&ch2.tmode!="local"{(text.clone(),false)}
        else{translate_chain(&g2,&ch2,&text,sl)};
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
    else if is_orig{truncate_words(&zh,(maxchars*2)as usize)}
    else{let c=clean(&zh,maxchars);if c.is_empty(){truncate_words(&zh,(maxchars*2)as usize)}else{c}};
  std::fs::write(&sub,sub_text).ok();
  // Never upscale: if the pulled rendition is below the chosen output
  // height, output at source height (even) instead of stretching.
  if src_h==0{src_h=probe_height(&raw);}
  let (fontsize,bottom,res)={let s=g.lock().unwrap();
   let eff=if src_h>0&&src_h<s.res{src_h&!1}else{s.res};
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
fn handle(mut req:tiny_http::Request,g:G){
  let url=req.url().to_string();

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
  let raw_host=req.headers().iter().find(|h|["x-forwarded-host","host"].contains(&h.field.as_str().to_ascii_lowercase().as_str())).map(|h|h.value.as_str().to_string()).unwrap_or_default();
  let hostname=raw_host.split(':').next().unwrap_or("").trim().to_string();
  let sub_port=std::env::var("SUB_PORT").unwrap_or("1239".into());
  let host=if hostname.is_empty()||hostname=="localhost"||hostname=="127.0.0.1"{format!("{}:{}",hostname,sub_port)}else{format!("{}:{}",hostname,sub_port)};
  if url=="/"||url=="/index.html"{
   let (chs,keys,fontsize,bottom,maxchars,res,idle,maxch,asrmax,logs,states)={let s=g.lock().unwrap();
     (s.channels.clone(),(!s.azure_key.is_empty(),s.azure_region.clone(),!s.tencent_id.is_empty()&&!s.tencent_key.is_empty(),!s.volc_ak.is_empty()&&!s.volc_sk.is_empty(),!s.niu_key.is_empty()),s.fontsize,s.bottom,s.maxchars,s.res,s.idle,s.maxch,s.asrmax,s.log.join("\n"),
      s.states.iter().map(|(k,v)|(k.clone(),(v.running&&!v.dead,v.last_req.elapsed().as_secs()))).collect::<HashMap<_,_>>())};
   let mut group_map:Vec<(String,String)>=vec![];
   for c in &chs{let (run,idle)=states.get(&c.id).cloned().unwrap_or((false,0));
     let status=if run{format!("翻译中（{}秒前有分片请求）",idle)}else{"待机".to_string()};
     let dot=if run{"#2ecc71"}else{"#888"};
     let tile=format!("<div class=tile><div class=tname>{}</div><div class=tsub>{} · {} · {}</div><div class=tstatus><span class=dot style=\"background:{} \"></span>{}</div><div class=btns><button class=bedit onclick=\"edit('{}')\">编辑</button><button class=bdel onclick=\"del('{}')\">删除</button></div></div>",
       c.name,c.engine,c.lang,match c.tmode.as_str(){"local"=>"本地模型","google"=>"谷歌","azure"=>"微软","tencent"=>"腾讯","volc"=>"火山","niu"=>"小牛",_=>"在线自动"},dot,status,c.id,c.id); if let Some(e)=group_map.iter_mut().find(|e|e.0==c.group){e.1.push_str(&tile);}else{group_map.push((c.group.clone(),tile));}}
   let mut rows=String::new(); let mut gpages=String::new(); for (gi,(gname,tiles)) in group_map.iter().enumerate(){
     let count=chs.iter().filter(|c|&c.group==gname).count();
     rows.push_str(&format!("<div class=\"gcard\" onclick=\"openGroup({})\" oncontextmenu=\"return renameGroup(\'{}\')\" ontouchstart=\"lpStart(event,\'{}\')\" ontouchmove=\"lpMove(event)\" ontouchend=\"lpEnd()\" ontouchcancel=\"lpEnd()\"><div class=\"gname\">{}</div><div class=\"gcount\">{} 个频道 ›</div></div>",gi,gname,gname,gname,count));
     gpages.push_str(&format!("<div class=\"gpage\" id=\"grp{}\"><button class=\"bback\" onclick=\"closeGroup()\">‹ 返回分组</button><div class=\"sec\">{}</div><div class=\"grid\">{}</div></div>",gi,gname,tiles));}
   let group_opts:String=group_map.iter().map(|e|format!("<option value=\"{}\"></option>",e.0)).collect();
   let running_n=states.values().filter(|v|v.0).count();
   let (qmonth,qazure,qvolc,qtencent,qniu_month,qniu_today)=usage_current();
   let mut qcards=String::new();
   if keys.0{qcards.push_str(&quota_card("微软翻译",qazure,QUOTA_LIMIT,"本月",""));}
   if keys.3{qcards.push_str(&quota_card("火山翻译",qvolc,QUOTA_LIMIT,"本月",""));}
   if keys.2{qcards.push_str(&tencent_card(qtencent));}
   if keys.4{qcards.push_str(&quota_card("小牛翻译",qniu_today,NIU_DAY_LIMIT,"今日",&format!("；本月累计 {} 字符",fmt_num(qniu_month))));}
   if qcards.is_empty(){qcards.push_str("<div class=\"quota\"><div class=\"qsub\">密钥页填写密钥后，这里显示对应服务的额度计数（微软/火山每月 200 万字免费，腾讯按量计费，小牛每天 20 万字免费）</div></div>");}
   let quota_html=format!("<div class=\"sec\">翻译额度（{}）</div><div class=\"quotas\">{}</div>",qmonth,qcards);
   let sel_res=|v:u32|if v==res{" selected"}else{""};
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
input[type=text],input[type=password],select{{width:100%;padding:15px;margin:6px 0;border-radius:12px;border:1px solid #2c3d5f;background:#0f1830;color:#eef2f7;font-size:16px}}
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
</style></head><body>
<div class="brand"><svg viewBox='0 0 128 128' role='img' aria-label='translate logo'><defs><linearGradient id='lg' x1='0' y1='0' x2='1' y2='1'><stop offset='0' stop-color='#2563eb'/><stop offset='.55' stop-color='#4f46e5'/><stop offset='1' stop-color='#8b5cf6'/></linearGradient></defs><rect x='4' y='4' width='120' height='120' rx='28' fill='url(#lg)'/><path d='M30 24 h44 a14 14 0 0 1 14 14 v22 a14 14 0 0 1 -14 14 H48 l-16 14 v-14 h-2 a14 14 0 0 1 -14 -14 V38 a14 14 0 0 1 14 -14 Z' fill='#fff'/><text x='52' y='63' font-family='sans-serif' font-size='36' font-weight='700' fill='#2563eb' text-anchor='middle'>文</text><path d='M62 62 h36 a14 14 0 0 1 14 14 v16 a14 14 0 0 1 -14 14 h-4 v12 l-15 -12 H62 a14 14 0 0 1 -14 -14 V76 a14 14 0 0 1 14 -14 Z' fill='#dbeafe'/><text x='80' y='97' font-family='sans-serif' font-size='32' font-weight='700' fill='#7c3aed' text-anchor='middle'>A</text></svg><h1>实时翻译</h1></div><div class="sub">订阅：<a href="/sub.m3u">http://{}/sub.m3u</a></div>
<div class="page on" id="pg-ch"><div class="stats"><div class="stat dark"><div class="n">{}</div><div class="l">频道</div></div><div class="stat"><div class="n" style="color:#22c55e">{}</div><div class="l">翻译中</div></div><div class="stat"><select id="res2" onchange="setRes(this.value)" style="background:transparent;border:none;color:#eef2f7;font-size:20px;font-weight:700;text-align:center;width:100%;padding:0"><option value="360"{}>360p</option><option value="540"{}>540p</option><option value="720"{}>720p</option><option value="1080"{}>1080p</option></select><div class="l">输出分辨率</div></div></div>
{}
<div class="grow" id="grow">{}</div>{}
<div class="sec">添加 / 编辑频道</div><div class="panel">
<input type="hidden" id="cid"><input type="text" id="name" placeholder="频道名"><input type="text" id="logo" placeholder="频道图标链接（可空）"><input type="text" id="src" placeholder="HLS 链接 m3u8">
<select id="lang"><option value="auto">源语言：自动</option><option value="yue">粤语→普通话（微软）</option><option value="en">英语（谷歌）</option><option value="ja">日语</option><option value="ko">韩语</option><option value="fr">法语</option><option value="de">德语</option><option value="es">西班牙语</option></select>
<select id="engine"><option value="auto">识别：自动（SenseVoice优先）</option><option value="sensevoice">SenseVoice（中英日韩粤）</option><option value="whisper">Whisper（99语言）</option></select>
<select id="tmode"><option value="online">翻译方式：在线自动（粤语微软→腾讯，英文谷歌）</option><option value="google">在线：谷歌（适合英/日/韩/法/德/西等外语，不支持粤语，免费）</option><option value="azure">在线：微软（适合粤语→普通话，也支持外语，200万字/月免费）</option><option value="tencent">在线：腾讯（适合粤语→普通话备用，外语也可）</option><option value="volc">在线：火山引擎（适合外语，200万字/月免费，需填AK/SK）</option><option value="niu">在线：小牛翻译（适合外语，20万字/天免费，需填APIKEY）</option><option value="local">翻译方式：本地模型（粤语词典转换，不联网；英文保留原文）</option></select>
<input type="text" id="group" list="grouplist" placeholder="分组（选已有或输入新分组名）"><datalist id="grouplist">{}</datalist>
<button class="bmain" onclick="add()">保存频道</button></div>
</div><div class="page" id="pg-sub"><div class="sec">字幕与播放设置</div><div class="panel">
<label>输出分辨率</label><select id="res"><option value="360"{}>360p 最流畅</option><option value="540"{}>540p 推荐</option><option value="720"{}>720p</option><option value="1080"{}>1080p 吃CPU</option></select>
<label>字幕大小 <b id="fsv">{}</b></label><input type="range" min="20" max="72" value="{}" id="fs">
<label>距底部 <b id="btv">{}</b></label><input type="range" min="10" max="300" value="{}" id="bt">
<label>字幕长度（字） <b id="mcv">{}</b></label><input type="range" min="10" max="60" value="{}" id="mc">
<label>无人观看停止（秒） <b id="idv">{}</b></label><input type="range" min="5" max="600" step="5" value="{}" id="idle">
<label>同时翻译频道数 <b id="mxv">{}</b></label><input type="range" min="1" max="4" value="{}" id="maxch">
<label>同时识别频道数 <b id="asv">{}</b></label><input type="range" min="1" max="4" value="{}" id="asrmax">
<button class="bmain" onclick="setStyle()">应用设置</button></div>

</div><div class="page" id="pg-key"><div class="sec">翻译密钥</div><div class="panel">
<label>微软 Azure 密钥 <b>{}</b></label><input type="password" id="azk" placeholder="留空不改">
<label>微软区域</label><input type="text" id="azr" value="{}">
<label>腾讯 SecretId <b>{}</b></label><input type="password" id="tci" placeholder="留空不改">
<label>腾讯 SecretKey</label><input type="password" id="tck" placeholder="留空不改">
<label>火山引擎 AK <b>{}</b></label><input type="password" id="vak" placeholder="留空不改">
<label>火山引擎 SK</label><input type="password" id="vsk" placeholder="留空不改">
<label>小牛翻译 APIKEY <b>{}</b></label><input type="password" id="nuk" placeholder="留空不改">
<div class="status">谷歌免费接口无需密钥。密钥只存服务器本地，请用 https 打开本页。</div>
<button class="bmain" onclick="setKeys()">保存密钥</button></div>
<div class="sec">管理员密码</div><div class="panel">
<label>设置 / 修改密码（至少4位）</label><input type="password" id="adpw" placeholder="新密码">
<div class="status">设置后打开管理页需输密码（浏览器可记住）；订阅和播放不受影响。</div>
<button class="bmain" onclick="setPass()">保存密码</button></div>
</div><div class="page" id="pg-log"><div class="sec">日志</div><pre>{}</pre>
<script>
function $(i){{return document.getElementById(i)}}
function edit(id){{fetch('/api/get?id='+id).then(r=>r.json()).then(c=>{{$('cid').value=c.id;$('name').value=c.name;$('logo').value=c.logo;$('src').value=c.src;$('engine').value=c.engine;$('lang').value=c.lang||'auto';$('tmode').value=c.tmode||'online';$('group').value=c.group||'';tab('pg-ch',document.querySelector('.tab'));document.getElementById('name').scrollIntoView()}})}}
function add(){{let api=$('cid').value?'/api/edit?id='+$('cid').value+'&':'/api/add?';fetch(api+'name='+encodeURIComponent($('name').value)+'&logo='+encodeURIComponent($('logo').value)+'&src='+encodeURIComponent($('src').value)+'&engine='+$('engine').value+'&lang='+$('lang').value+'&tmode='+$('tmode').value+'&group='+encodeURIComponent($('group').value)).then(()=>location.reload())}}
function del(id){{if(confirm('删除这个频道？'))fetch('/api/del?id='+id).then(()=>location.reload())}}
function setKeys(){{fetch('/api/style',{{method:'POST',headers:{{'Content-Type':'application/x-www-form-urlencoded'}},body:'azure_key='+encodeURIComponent(azk.value)+'&azure_region='+encodeURIComponent(azr.value)+'&tencent_id='+encodeURIComponent(tci.value)+'&tencent_key='+encodeURIComponent(tck.value)+'&volc_ak='+encodeURIComponent(vak.value)+'&volc_sk='+encodeURIComponent(vsk.value)+'&niu_key='+encodeURIComponent(nuk.value)}}).then(()=>location.reload())}}
function setPass(){{fetch('/api/setpass',{{method:'POST',headers:{{'Content-Type':'application/x-www-form-urlencoded'}},body:'pw='+encodeURIComponent(adpw.value)}}).then(()=>{{alert('密码已保存，刷新后需登录');location.reload()}})}}
function setStyle(){{fetch('/api/style?fontsize='+fs.value+'&bottom='+bt.value+'&maxchars='+mc.value+'&res='+res.value+'&idle='+idle.value+'&maxch='+maxch.value+'&asrmax='+asrmax.value).then(()=>location.reload())}}
fs.oninput=e=>fsv.textContent=e.target.value;bt.oninput=e=>btv.textContent=e.target.value;mc.oninput=e=>mcv.textContent=e.target.value;idle.oninput=e=>idv.textContent=e.target.value;maxch.oninput=e=>mxv.textContent=e.target.value;asrmax.oninput=e=>asv.textContent=e.target.value;
let lpTimer=null,lpX=0,lpY=0,lpFiredAt=0,renameAt=0;
function lpStart(e,name){{let t=e.touches[0];lpX=t.clientX;lpY=t.clientY;clearTimeout(lpTimer);lpTimer=setTimeout(()=>{{lpFiredAt=Date.now();renameGroup(name)}},600)}}
function lpMove(e){{let t=e.touches[0];if(Math.abs(t.clientX-lpX)>10||Math.abs(t.clientY-lpY)>10)clearTimeout(lpTimer)}}
function lpEnd(){{clearTimeout(lpTimer)}}
function renameGroup(old){{let now=Date.now();if(now-renameAt<1000)return false;renameAt=now;lpFiredAt=now;let n=prompt('更改分组名字',old);lpFiredAt=Date.now();if(n&&n!=old){{fetch('/api/renamegroup?old='+encodeURIComponent(old)+'&new='+encodeURIComponent(n)).then(()=>location.reload())}}return false}}
function openGroup(i){{if(Date.now()-lpFiredAt<800)return;document.getElementById('grow').style.display='none';document.getElementById('grp'+i).style.display='block';window.scrollTo(0,0)}}
function closeGroup(){{document.querySelectorAll('.gpage').forEach(e=>e.style.display='none');document.getElementById('grow').style.display='flex'}}
function setRes(v){{document.getElementById('res').value=v;fetch('/api/style?fontsize='+fs.value+'&bottom='+bt.value+'&maxchars='+mc.value+'&res='+v+'&idle='+idle.value+'&maxch='+maxch.value+'&asrmax='+asrmax.value).then(()=>location.reload())}}
function tab(id,el){{document.querySelectorAll('.page').forEach(p=>p.classList.remove('on'));document.getElementById(id).classList.add('on');document.querySelectorAll('.tab').forEach(t=>t.classList.remove('on'));el.classList.add('on');window.scrollTo(0,0)}}
</script></div>
<div class="tabbar">
<div class="tab on" onclick="tab('pg-ch',this)"><span class="ic">▦</span>频道</div>
<div class="tab" onclick="tab('pg-sub',this)"><span class="ic">Aa</span>字幕</div>
<div class="tab" onclick="tab('pg-key',this)"><span class="ic">⚿</span>密钥</div>
<div class="tab" onclick="tab('pg-log',this)"><span class="ic">☰</span>日志</div>
</div></body></html>"#,host,chs.len(),running_n,sel_res(360),sel_res(540),sel_res(720),sel_res(1080),quota_html,rows,gpages,group_opts,sel_res(360),sel_res(540),sel_res(720),sel_res(1080),fontsize,fontsize,bottom,bottom,maxchars,maxchars,idle,idle,maxch,maxch,asrmax,asrmax,if keys.0{"已设置"}else{"未设置"},keys.1,if keys.2{"已设置"}else{"未设置"},if keys.3{"已设置"}else{"未设置"},if keys.4{"已设置"}else{"未设置"},logs);
   let h=tiny_http::Header::from_bytes(&b"Content-Type"[..],&b"text/html; charset=utf-8"[..]).unwrap();
   req.respond(tiny_http::Response::from_string(html).with_header(h)).ok();
  } else if url=="/sub.m3u"{
   let chs={g.lock().unwrap().channels.clone()};
   let mut out="#EXTM3U\n".to_string();
   for c in &chs{out.push_str(&format!("#EXTINF:-1 tvg-logo=\"{}\" group-title=\"{}\",{}\nhttp://{}/ch/{}/index.m3u8\n",c.logo,c.group,c.name,host,c.id));}
   let h=tiny_http::Header::from_bytes(&b"Content-Type"[..],&b"audio/x-mpegurl"[..]).unwrap();
   req.respond(tiny_http::Response::from_string(out).with_header(h)).ok();
  } else if url.starts_with("/api/"){
   let q=url.split('?').nth(1).unwrap_or(""); let mut m:HashMap<String,String>=HashMap::new();
   for kv in q.split('&'){let mut p=kv.splitn(2,'=');m.insert(p.next().unwrap_or("").into(),urldecode(p.next().unwrap_or("")));}
   if req.method()==&tiny_http::Method::Post{let mut body=String::new();req.as_reader().read_to_string(&mut body).ok();
     for kv in body.split('&'){let mut p=kv.splitn(2,'=');m.insert(p.next().unwrap_or("").into(),urldecode(p.next().unwrap_or("")));}}
   if url.starts_with("/api/renamegroup"){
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
     let body=match ch{Some(c)=>serde_json::json!({"id":c.id,"name":c.name,"logo":c.logo,"src":c.src,"engine":c.engine,"lang":c.lang,"tmode":c.tmode,"group":c.group}).to_string(),None=>"{}".into()};
     let h=tiny_http::Header::from_bytes(&b"Content-Type"[..],&b"application/json"[..]).unwrap();
     req.respond(tiny_http::Response::from_string(body).with_header(h)).ok(); return;
   } else if url.starts_with("/api/edit"){
     let id=m.get("id").cloned().unwrap_or_default();
     {let mut s=g.lock().unwrap();for c in s.channels.iter_mut(){if c.id==id{
       c.name=m.get("name").cloned().unwrap_or(c.name.clone());
       c.logo=m.get("logo").cloned().unwrap_or_default();
       c.src=m.get("src").cloned().unwrap_or(c.src.clone());
       c.engine=m.get("engine").cloned().unwrap_or(c.engine.clone());c.lang=m.get("lang").cloned().unwrap_or(c.lang.clone());c.tmode=m.get("tmode").cloned().unwrap_or(c.tmode.clone());c.group=m.get("group").cloned().filter(|x|!x.is_empty()).unwrap_or(c.group.clone());}}}
     save(&g);
   } else if url.starts_with("/api/add"){
     let src=m.get("src").cloned().unwrap_or_default();
     if !src.is_empty(){let mut s=g.lock().unwrap();
       s.channels.push(Channel{id:now_id(),name:m.get("name").cloned().unwrap_or("频道".into()),logo:m.get("logo").cloned().unwrap_or_default(),src,engine:m.get("engine").cloned().unwrap_or("auto".into()),lang:m.get("lang").cloned().unwrap_or("auto".into()),tmode:m.get("tmode").cloned().unwrap_or("online".into()),group:m.get("group").cloned().filter(|x|!x.is_empty()).unwrap_or("英文频道".into())});}
     drop(m); save(&g);
   } else if url.starts_with("/api/del"){
     let id=m.get("id").cloned().unwrap_or_default();
     {let mut s=g.lock().unwrap();s.channels.retain(|c|c.id!=id);s.states.remove(&id);}
     save(&g);
   } else if url.starts_with("/api/style"){
     let mut new_asrmax:Option<usize>=None;
     {let mut s=g.lock().unwrap();
      for (k,f) in [("azure_key",0),("azure_region",1),("tencent_id",2),("tencent_key",3),("volc_ak",4),("volc_sk",5),("niu_key",6)]{
       if let Some(v)=m.get(k){if !v.is_empty(){match f{0=>s.azure_key=v.clone(),1=>s.azure_region=v.clone(),2=>s.tencent_id=v.clone(),3=>s.tencent_key=v.clone(),4=>s.volc_ak=v.clone(),5=>s.volc_sk=v.clone(),_=>s.niu_key=v.clone()}}}}
      if let Some(v)=m.get("res").and_then(|x|x.parse::<u32>().ok()){if[360,540,720,1080].contains(&v){s.res=v;}}
      if let Some(v)=m.get("idle").and_then(|x|x.parse::<u64>().ok()){if(5..=600).contains(&v){s.idle=v;}}
      if let Some(v)=m.get("maxch").and_then(|x|x.parse::<usize>().ok()){if(1..=4).contains(&v){s.maxch=v;}}
      if let Some(v)=m.get("asrmax").and_then(|x|x.parse::<usize>().ok()){if(1..=4).contains(&v){s.asrmax=v;new_asrmax=Some(v);}}
      if let Some(v)=m.get("fontsize").and_then(|x|x.parse::<u32>().ok()){if(20..=72).contains(&v){s.fontsize=v;}}
      if let Some(v)=m.get("maxchars").and_then(|x|x.parse::<u32>().ok()){if(10..=60).contains(&v){s.maxchars=v;}}
      if let Some(v)=m.get("bottom").and_then(|x|x.parse::<u32>().ok()){if(10..=300).contains(&v){s.bottom=v;}}}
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
         req.respond(tiny_http::Response::from_data(buf).with_header(h).with_header(cc)).ok();}
       Err(_)=>{req.respond(tiny_http::Response::empty(404)).ok();}
     }
   } else {req.respond(tiny_http::Response::empty(404)).ok();}
  } else {req.respond(tiny_http::Response::empty(404)).ok();}
 }

#[cfg(test)]
mod tests{
 use super::{build_encode_cmds,ensure_decision,parse_variants,pick_variant,AsrAcquire,AsrSemaphore,Ensure,UsageMap,usage_add_to,usage_load_from,usage_save_to,quota_card,tencent_card,fmt_num,QUOTA_LIMIT,NIU_DAY_LIMIT};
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
  // Jade: 576/1080
  let jade=vars(&[(1024,576,1_756_000),(1920,1080,5_256_000)]);
  assert_eq!(pick_variant(&jade,540).unwrap().h,576);
  assert_eq!(pick_variant(&jade,720).unwrap().h,1080);
  assert_eq!(pick_variant(&jade,360).unwrap().h,576);
  assert_eq!(pick_variant(&jade,1080).unwrap().h,1080);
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
  for (t,v) in [(540,&jade),(720,&jade),(720,&multi)]{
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
 }
 #[test]
 fn parse_master_playlist(){
  let pl="#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1756000,RESOLUTION=1024x576,FRAME-RATE=50.00,CODECS=\"hvc1.1.6.L153.B0,mp4a.40.2\"\nstream_0.m3u8?tok=a\n#EXT-X-STREAM-INF:BANDWIDTH=5256000,RESOLUTION=1920x1080,CODECS=\"hvc1.1.6.L153.B0,mp4a.40.2\"\nstream_1.m3u8?tok=b\n#EXT-X-STREAM-INF:BANDWIDTH=128000,CODECS=\"mp4a.40.2\"\naudio.m3u8\n";
  let v=parse_variants(pl,"http://us.example:1236/stream/example/null/master.m3u8?x=1");
  assert_eq!(v.len(),2); // audio-only dropped
  assert_eq!((v[0].w,v[0].h,v[0].bw),(1024,576,1_756_000));
  assert_eq!(v[0].url,"http://us.example:1236/stream/example/null/stream_0.m3u8?tok=a");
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
  assert_eq!(map["2026-12"],(150,30,40,50));
  assert_eq!(map["2026-12-17"],(0,0,0,20));
  for m in ["2027-02","2027-03","2027-04","2027-05","2027-06"]{usage_add_to(&mut map,m,"volc",1);}
  assert_eq!(map.keys().filter(|k|k.len()==7).count(),6);
  assert!(!map.contains_key("2026-12"));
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
  usage_save_to(path,&map);
  assert_eq!(usage_load_from(path)["2026-12"],(12345,678,90,0));
  assert_eq!(usage_load_from(path)["2026-12-17"],(0,0,0,11));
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
}

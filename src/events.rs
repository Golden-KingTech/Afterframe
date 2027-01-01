use super::*;
use std::sync::atomic::AtomicU32;
use std::time::{Instant,Duration};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use serde_json::Value;
use std::hash::{BuildHasher,RandomState};

pub static FRAMES:AtomicU32=AtomicU32::new(0);
static PING:AtomicU32=AtomicU32::new(0);
static ENABLED:AtomicBool=AtomicBool::new(false);
static PROBE:AtomicBool=AtomicBool::new(false);
static PENDING:AtomicU32=AtomicU32::new(0);
static LIVE:AtomicBool=AtomicBool::new(false);
static LISTENING:AtomicBool=AtomicBool::new(false);
thread_local!{
 pub static COUNT:Cell<u32>=Cell::new(0);
 pub static FPS:Cell<u32>=Cell::new(0);
 pub static GAME:RefCell<String>=RefCell::new(String::new());
 static RECENT:Cell<Option<Game>>=Cell::new(None);
 static LAST:Cell<Instant>=Cell::new(Instant::now());
 static BUTTONS:RefCell<Vec<(usize,u32,u32)>>=RefCell::new(vec![]);
 static HELD:Cell<(u32,u32)>=Cell::new((0,0));
}
pub fn unbind(w:HWND){
 unsafe{let _=KillTimer(Some(w),71);}
 BUTTONS.with_borrow_mut(Vec::clear);
 HELD.set((0,0));
}
pub fn bind(w:HWND,keys:&[(usize,&config::Hotkey)]){
 let list:Vec<_>=keys.iter().filter(|(_,k)|k.vk>255).map(|(id,k)|(*id,k.vk&31,k.modifiers)).collect();
 if !list.is_empty(){BUTTONS.set(list); unsafe{SetTimer(Some(w),71,16,None);}}
}
// Dispatch the largest chord once on release. Never swallow the game's clicks.
pub fn poll(w:HWND){
 let mask=|keys:&[i32]|keys.iter().enumerate().fold(0u32,|m,(i,k)|m|(((unsafe{GetAsyncKeyState(*k)}<0) as u32)<<i));
 let buttons=mask(&[1,2,4,5,6]);
 let (old,mods)=HELD.get();
 if buttons!=0 {
   if buttons.count_ones()>old.count_ones(){HELD.set((buttons,mask(&[18,17,16])));}
 }else if old!=0{
   HELD.set((0,0));
   if let Some(id)=BUTTONS.with_borrow(|a|a.iter().find(|x|x.1==old&&x.2==mods).map(|x|x.0))
     && game::current().is_some(){command(w,id)}
 }
}
pub fn reset(){COUNT.set(0);overlay::refresh();}
pub fn mark(n:u32){
 COUNT.set(COUNT.get().saturating_add(n));
 overlay::refresh();
 if APP.with_borrow(|a|a.as_ref().is_some_and(|a|a.on&&a.config.auto_clip)){
   unsafe{SetTimer(Some(WINDOW.get()),73,2000,None);}
 }
}
pub fn clip(w:HWND){
 unsafe{let _=KillTimer(Some(w),73);}
 command(w,SAVE);
}
pub fn latency()->String{
 match PING.load(Ordering::Relaxed){0=>"—".into(),n=>format!("{n} ms")}
}
pub fn tick(_:HWND){
 let elapsed=LAST.replace(Instant::now()).elapsed().as_secs_f64();
 FPS.set((FRAMES.swap(0,Ordering::Relaxed) as f64/elapsed.max(0.01)).round() as u32);
 if let Some(g)=game::current(){
   RECENT.set(Some(g));
   GAME.set(g.name().unwrap_or_default());
 }else if GAME.with_borrow(|s|!s.is_empty()) && !RECENT.get().is_some_and(|g|g.is_running()){
   RECENT.set(None);
   GAME.set(String::new());
 }
 let n=PENDING.swap(0,Ordering::Relaxed);
 if n>0 && ENABLED.load(Ordering::Relaxed){mark(n)}
}
pub fn status()->&'static str{
 if !LISTENING.load(Ordering::Relaxed){"Offline"}else if LIVE.load(Ordering::Relaxed){"Connected"}else{"Waiting for CS2"}
}
fn token()->String{
 let path=app_folder().join("afterframe-gsi.token");
 if let Ok(t)=std::fs::read_to_string(&path) && t.len()==32 && t.bytes().all(|b|b.is_ascii_hexdigit()){return t}
 let t=format!("{:016x}{:016x}",RandomState::new().hash_one(0),RandomState::new().hash_one(1));
 if std::fs::write(path,&t).is_err(){return String::new()}
 t
}
pub fn export()->std::io::Result<()>{
 let t=token();
 if t.is_empty(){return Err(std::io::Error::other("Cannot save token"))}
 let dir=app_folder().join("CS2");
 std::fs::create_dir_all(&dir)?;
 std::fs::write(dir.join("gamestate_integration_afterframe.cfg"),format!(r#""Afterframe"
{{
 "uri" "http://127.0.0.1:37941/"
 "timeout" "3.0"
 "buffer" "0.1"
 "throttle" "0.2"
 "heartbeat" "5.0"
 "auth" {{ "token" "{t}" }}
 "data" {{ "provider" "1" "player_id" "1" "player_match_stats" "1" }}
}}"#))?;
 open(&dir); Ok(())
}
fn delta(last:&mut Option<(String,u32)>,data:&Value)->u32{
 let p=&data["player"];
 let Some(id)=p["steamid"].as_str() else{return 0};
 if data["provider"]["steamid"].as_str()!=Some(id){return 0}
 let Some(k)=p["match_stats"]["kills"].as_u64().filter(|&n|n<100000) else{return 0};
 let k=k as u32;
 last.replace((id.into(),k)).filter(|(who,_)|who==id).map_or(0,|(_,a)|k.saturating_sub(a))
}
fn listen(){
 let mut previous=None;
 let mut seen=Instant::now();
 loop{
  if !ENABLED.load(Ordering::Relaxed){std::thread::sleep(Duration::from_secs(1));continue}
  let token=token();
  let Ok(server)=tiny_http::Server::http("127.0.0.1:37941") else{std::thread::sleep(Duration::from_secs(3));continue};
  if token.is_empty(){return}
  LISTENING.store(true,Ordering::Relaxed);
  while ENABLED.load(Ordering::Relaxed){
   if seen.elapsed().as_secs()>15{previous=None;LIVE.store(false,Ordering::Relaxed);}
   let Ok(Some(mut req))=server.recv_timeout(Duration::from_secs(1)) else{continue};
   let mut body=String::new();
   let mut code=403;
   if req.method()==&tiny_http::Method::Post && req.body_length().is_some_and(|n|n<=65536)
    && req.as_reader().read_to_string(&mut body).is_ok()
    && let Ok(data)=serde_json::from_str::<Value>(&body)
    && data["auth"]["token"].as_str()==Some(token.as_str()){
      seen=Instant::now();
      LIVE.store(true,Ordering::Relaxed);
      PENDING.fetch_add(delta(&mut previous,&data),Ordering::Relaxed);
      code=200;
   }
   let _=req.respond(tiny_http::Response::empty(code));
  }
  previous=None;
  LISTENING.store(false,Ordering::Relaxed);
  LIVE.store(false,Ordering::Relaxed);
 }
}
pub fn start(w:HWND,c:&Config){
 ENABLED.store(c.gsi,Ordering::Relaxed);
 PROBE.store(c.ping,Ordering::Relaxed);
 if !c.ping{PING.store(0,Ordering::Relaxed)}
 unsafe{SetTimer(Some(w),72,1000,None);}
 static INIT:std::sync::Once=std::sync::Once::new();
 INIT.call_once(||{
   std::thread::spawn(listen);
   std::thread::spawn(||loop{
     if PROBE.load(Ordering::Relaxed){
       let start=Instant::now();
       let ok=std::net::TcpStream::connect_timeout(&"1.1.1.1:443".parse().unwrap(),Duration::from_secs(2)).is_ok();
       if PROBE.load(Ordering::Relaxed){PING.store(if ok{start.elapsed().as_millis().max(1) as u32}else{0},Ordering::Relaxed);}
     }
     std::thread::sleep(Duration::from_secs(5));
   });
 });
}
#[test]
fn liquid_events(){
 let mut prev=None;
 for (id,k,want) in [("a",5,0),("a",5,0),("b",12,0),("a",7,2),("a",0,0),("a",1,1)]{
  assert_eq!(delta(&mut prev,&serde_json::json!({"provider":{"steamid":"a"},"player":{"steamid":id,"match_stats":{"kills":k}}})),want);
 }
}

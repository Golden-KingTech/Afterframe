use super::*;
use raw_window_handle::{HasWindowHandle,WindowHandle,RawWindowHandle,Win32WindowHandle,HandleError};
use serde_json::{Value,json};
use std::os::windows::process::CommandExt;
use std::process::{Command,Stdio};
type Outcome<T>=std::result::Result<T,String>;
struct Host(HWND);
impl HasWindowHandle for Host{
 fn window_handle(&self)->std::result::Result<WindowHandle<'_>,HandleError>{
  let h=std::num::NonZeroIsize::new(self.0.0 as isize).ok_or(HandleError::Unavailable)?;
  Ok(unsafe{WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(h)))})
 }
}
thread_local!{
 static PICK:RefCell<Option<PathBuf>>=RefCell::new(None);
 static UPDATES:Cell<bool>=Cell::new(false);
 static HOST:Cell<Option<HWND>>=Cell::new(None);
 static VIEW:RefCell<Option<wry::WebView>>=RefCell::new(None);
 static QUEUE:RefCell<Vec<String>>=RefCell::new(vec![]);

 static INTRO:Cell<bool>=Cell::new(true);
 static LISTEN:Cell<bool>=Cell::new(false);
}
static LINK:Mutex<Option<String>>=Mutex::new(None);
static BUSY:AtomicBool=AtomicBool::new(false);
fn send(v:Value){
 VIEW.with_borrow(|view|if let Some(vw)=view{let _=vw.evaluate_script(&format!("window.receive?.({v})"));});
}
fn keys(c:&Config)->[&config::Hotkey;12]{
 [&c.save_key,&c.record_key,&c.mark_key,&c.reset_key,&c.overlay_key,&c.corner_key,&c.detail_key,&c.mic_key,&c.on_off_key,&c.discord_key,&c.folder_key,&c.settings_key]
}
fn preferences()->Value{
 std::fs::read(app_folder().join("player.json")).ok().and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}
fn state(full:bool){
 let Some(mut data)=APP.with_borrow(|a|{
 let a=a.as_ref()?;let c=&a.config;
 let mut data=json!({"on":a.on,"recording":a.recording,"muted":c.mic_muted,"kills":events::COUNT.get(),"fps":events::FPS.get(),"latency":events::latency(),"game":events::GAME.with_borrow(Clone::clone),"connection":events::status(),"busy":BUSY.load(Ordering::Relaxed)});
 {
  let b=a.shared.lock().unwrap();
  data["residentBytes"]=json!(b.resident);
  data["diskProblem"]=json!(b.disk_failed);
  data["buffered"]=json!(b.available()/buffer::SECOND);
  data["remaining"]=json!(b.remaining().map(|n|(n+buffer::SECOND-1)/buffer::SECOND));
  data["target"]=json!(c.replay_seconds);
 }
 if full{data["config"]=json!({"keys":keys(c).map(|k|k.text.clone()),"seconds":c.replay_seconds,"rate":c.fps,"mbps":c.bitrate_mbps,"mic":c.mic,"pc":c.pc_sound,"auto":c.auto_on_off,"gsi":c.gsi,"ping":c.ping,"clip":c.auto_clip,"size":c.video_size.map_or(0,|x|x.1),"cursor":c.mouse,"codec":c.hevc,"gameAudio":c.game_only,"startup":c.autostart,
 "monitor":c.monitor,"device":c.mic_device,"volume":c.mic_volume,"sound":c.pc_volume,"alerts":c.own_volume,
 "split":c.mic_file,"drive":c.drive,"desktop":c.desktop_folder,"stretch":c.stretch,"power":c.autostart_on,
 "output":c.output.to_string_lossy()});}
 data["updater"]=update::status();
 data["hudOn"]=json!(overlay::enabled());
 if full && UPDATES.replace(false){data["showUpdates"]=json!(true);}
 Some(data)
 })else{return};
 if full{
   data["hud"]=overlay::prefs();data["prefs"]=preferences();
   PICK.set(None);
   data["config"]["devices"]=json!(audio::microphones().unwrap_or_default());
   data["config"]["screens"]=json!(screens::all().into_iter().map(|x|(x.id,x.name)).collect::<Vec<_>>());
 }
 if let Some(update)=crate::edit::poll(){if update.get("exported").is_some(){library()}send(update)}
 if let Some(link)=LINK.lock().unwrap().take(){data["link"]=json!(link)}
 send(data)
}
fn library(){send(crate::library::scan())}
fn upload(p:PathBuf)->Outcome<String>{
 let f=std::fs::File::open(p).map_err(|e|e.to_string())?;
 if f.metadata().map_err(|e|e.to_string())?.len()>1_000_000_000{return Err("Make a smaller copy first (1 GB limit).".into())}
 let curl=PathBuf::from(std::env::var_os("SystemRoot").ok_or("Missing Windows directory")?).join("System32/curl.exe");
 let out=Command::new(curl).creation_flags(0x08000000).args(["-q","-fsS","--max-time","600","-F","reqtype=fileupload","-F","time=24h","-F","fileToUpload=@-;filename=Afterframe.mp4;type=video/mp4","https://litterbox.catbox.moe/resources/internals/api.php"]).stdin(Stdio::from(f)).output().map_err(|e|e.to_string())?;
 let link=String::from_utf8_lossy(&out.stdout).trim().to_string();
 if out.status.success()&&link.strip_prefix("https://litter.catbox.moe/").is_some_and(|s|s.ends_with(".mp4")&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'.')){Ok(link)}else{Err("Upload failed. Check your connection or try a smaller clip.".into())}
}
fn resize(seconds:u32)->Outcome<()>{
 if !config::SECONDS.contains(&seconds){return Err("Choose 5 seconds through 20 minutes".into())}
 APP.with_borrow_mut(|a|->Outcome<()>{
  let app=a.as_mut().ok_or("Recorder unavailable")?;
  let mut next=app.config.clone();
  next.replay_seconds=seconds;
  config::save(&config::file(&app_folder()),&next)?;
  app.shared.lock().unwrap().resize(seconds);
  app.config=next;
  Ok(())
 })?;
 send(json!({"lengthSaved":seconds,"notice":"Replay length saved. Existing footage kept up to the new limit."}));
 state(false);
 Ok(())
}
fn save(v:&Value)->Outcome<()>{
 let mut c=APP.with_borrow(|a|a.as_ref().unwrap().config.clone());
 let mut updated=vec![];
 for (i,k) in keys(&c).iter().enumerate(){
   let value=v["keys"][i].as_str().ok_or("Missing shortcut")?;
   let next=if k.text==value{(*k).clone()}else{config::parse_hotkey(value)?};
   if updated.contains(&next){return Err(format!("{} already assigned",next.text))}
   updated.push(next);
 }
 for (key,val) in [&mut c.save_key,&mut c.record_key,&mut c.mark_key,&mut c.reset_key,&mut c.overlay_key,&mut c.corner_key,&mut c.detail_key,&mut c.mic_key,&mut c.on_off_key,&mut c.discord_key,&mut c.folder_key,&mut c.settings_key].into_iter().zip(updated){*key=val;}
 for (field,id) in [(&mut c.mic,"mic"),(&mut c.pc_sound,"pc"),(&mut c.auto_on_off,"auto"),(&mut c.gsi,"gsi"),(&mut c.ping,"ping"),(&mut c.auto_clip,"clip"),(&mut c.mouse,"cursor"),(&mut c.hevc,"codec"),(&mut c.game_only,"gameAudio"),(&mut c.autostart,"startup"),(&mut c.autostart_on,"power"),(&mut c.mic_file,"split"),(&mut c.drive,"drive"),(&mut c.desktop_folder,"desktop"),(&mut c.stretch,"stretch")]{*field=v[id].as_bool().ok_or("Invalid switch")?}
 for (field,id,min,max) in [(&mut c.replay_seconds,"seconds",5,1200),(&mut c.fps,"rate",10,240),(&mut c.bitrate_mbps,"mbps",1,150),(&mut c.mic_volume,"volume",0,300),(&mut c.pc_volume,"sound",0,200),(&mut c.own_volume,"alerts",0,100)]{*field=v[id].as_u64().filter(|n|*n>=min&&*n<=max).ok_or("Check capture values")? as u32;}
 for (field,id) in [(&mut c.monitor,"monitor"),(&mut c.mic_device,"device")]{
   let val=v[id].as_str().ok_or("Missing device")?;
   if val.contains(['\r','\n']){return Err("Invalid device".into())}
   *field=val.into();
 }
 if let Some(folder)=PICK.with_borrow(Clone::clone){c.output=folder}
 let height=v["size"].as_u64().ok_or("Missing resolution")? as u32;
 if c.video_size.map_or(0,|x|x.1)!=height{c.video_size=match height{0=>None,720=>Some((1280,720)),1080=>Some((1920,1080)),1440=>Some((2560,1440)),_=>return Err("Invalid size".into())};}
 if APP.with_borrow(|a|{
  let mut current=a.as_ref().unwrap().config.clone();
  current.replay_seconds=c.replay_seconds;
  current==c
 }) {return resize(c.replay_seconds)}
 if APP.with_borrow(|a|a.as_ref().unwrap().recording){return Err("Stop recording before applying changes".into())}
 config::save(&config::file(&app_folder()),&c)?;
 unsafe{let _=PostMessageW(Some(WINDOW.get()),WM_SETTINGS_DONE,WPARAM(1),LPARAM(0));}
 Ok(())
}
fn listening(on:bool){
 if LISTEN.replace(on)!=on{unsafe{let _=PostMessageW(Some(WINDOW.get()),WM_SETTINGS_ACTIVE,WPARAM(on as usize),LPARAM(0));}}
}
fn handle(h:HWND,v:Value)->Outcome<()>{
 let id=v["id"].as_u64().unwrap_or(999) as usize;
 unsafe{match v["cmd"].as_str().unwrap_or(""){
 "painted"=>log("Studio dashboard rendered"),
 "ready"=>{state(true);library();}
 "refresh"=>library(),
 "autoUpdate"=>{update::set_automatic(v["data"].as_bool().ok_or("Invalid update setting")?)?;state(false);}
 "checkUpdates"=>{update::check(false);state(false);}
 "installUpdate"=>{
    if update_blocked(){return Err("Finish recording, saving, exporting or uploading before updating.".into())}
    update::begin(v["data"].as_str().unwrap_or_default())?;
    state(false);
 }
 "duration"=>resize(u32::try_from(id).map_err(|_|"Invalid duration")?)?,
 "timed"=>APP.with_borrow_mut(|a|->Outcome<()>{
    let app=a.as_mut().ok_or("Recorder unavailable")?;
    if !app.on||app.recording{return Err("Enable capture and stop any active recording first".into())}
    app.record_for(Some(app.config.replay_seconds));
    Ok(())
 })?,
 "export"=>crate::edit::start(v["id"].as_str().unwrap_or_default(),&v["data"])?,
 "cancelExport"=>crate::edit::cancel(),
 "prefs"=>{
  if v["data"].is_object()&&v["data"]["stars"].is_array(){
   std::fs::write(app_folder().join("player.json"),v["data"].to_string()).map_err(|e|e.to_string())?;
  }
 }
 "reveal"=>crate::library::reveal(v["id"].as_str().unwrap_or_default()),
 "trash"|"restore"=>{
  if crate::edit::active(){return Err("Wait for your export before moving clips.".into())}
  let result=crate::library::change(&v["data"],v["cmd"]=="restore");
  library();
  result?;
  send(json!({"notice":if v["cmd"]=="restore"{"Clips restored"}else{"Moved to Trash. Restore from the Trash tab."}}));
 }
 "hud"=>{overlay::configure(v["data"].clone())?;send(json!({"hud":overlay::prefs()}));}

 "listen"=>listening(id==1),
 "save"=>save(&v["data"])?,
 "browse"=>{
  let current=APP.with_borrow(|a|a.as_ref().unwrap().config.output.clone());
  if let Ok(path)=settings::pick_folder(h,&current){
   send(json!({"picked":path.to_string_lossy()}));
   PICK.set(Some(path));
  }
 }
 "gsi"=>events::export().map_err(|e|e.to_string())?,
 "play"|"share"=>{
  let p=crate::library::path(v["id"].as_str().unwrap_or_default()).ok_or("Refresh clips")?;
  if !p.is_file()||p.is_symlink()||p.parent().is_some_and(Path::is_symlink){return Err("Clip unavailable".into())}
  if v["cmd"]=="play"{open(&p)}
  else if !BUSY.load(Ordering::Relaxed){
    BUSY.store(true,Ordering::Relaxed);
    std::thread::spawn(move||{*LINK.lock().unwrap()=Some(upload(p).unwrap_or_else(|e|e));BUSY.store(false,Ordering::Relaxed);});
  }
 }
 "releaseUI" if !IsWindowVisible(h).as_bool() && !crate::edit::active() && !BUSY.load(Ordering::Relaxed)=>{
    HOST.set(None);
    let _=KillTimer(Some(h),79);
    drop(VIEW.take());
    let _=DestroyWindow(h);
 }
 "hide"=>{send(json!({"pause":true}));listening(false);let _=ShowWindow(h,SW_HIDE);}
 "min"=>{listening(false);let _=ShowWindow(h,SW_MINIMIZE);}
 "max"=>{let _=ShowWindow(h,if IsZoomed(h).as_bool(){SW_RESTORE}else{SW_MAXIMIZE});}
 "drag"=>{let _=PostMessageW(Some(h),WM_NCLBUTTONDOWN,WPARAM(HTCAPTION as usize),LPARAM(0));}
 "action" if matches!(id,SAVE|RECORD|MIC|FOLDER|MARK|RESET|OVERLAY|CORNER|DETAIL|ON_OFF|SMALL|QUIT)=>{
   let allowed=APP.with_borrow(|a|a.as_ref().is_some_and(|a|(a.on||!matches!(id,SAVE|RECORD|MIC))&&(id!=MIC||a.config.mic)));
   if !allowed{return Err("Enable capture or microphone first".into())}
   let _=PostMessageW(Some(WINDOW.get()),WM_COMMAND,WPARAM(id),LPARAM(0));
 }
 _=>{}
 }}
 Ok(())
}
const IPC:u32=WM_APP+77;
extern "system" fn proc(h:HWND,m:u32,w:WPARAM,l:LPARAM)->LRESULT{
 unsafe{match m{
 WM_NCCALCSIZE if w.0!=0=>return LRESULT(0),
 WM_NCACTIVATE=>return DefWindowProcW(h,m,w,LPARAM(-1)),
 WM_TIMER if w.0==79=>{if IsWindowVisible(h).as_bool()&&!IsIconic(h).as_bool(){state(false)}}
 WM_CLOSE=>{send(json!({"pause":true}));listening(false);let _=ShowWindow(h,SW_HIDE);}
 WM_ACTIVATE if w.0&65535==0=>listening(false),
 IPC=>{for msg in QUEUE.take(){if let Ok(v)=serde_json::from_str(&msg)&&let Err(e)=handle(h,v){send(json!({"error":e}))}}}
 _=>return DefWindowProcW(h,m,w,l)
 }}
 LRESULT(0)
}
pub fn show()->Outcome<()>{
 unsafe{
 if let Some(h)=HOST.get(){let _=ShowWindow(h,SW_RESTORE);let _=SetForegroundWindow(h);state(true);library();return Ok(())}
 let inst:HINSTANCE=GetModuleHandleW(None).map_err(|e|e.to_string())?.into();
 let class=w!("AfterframeStudio");
 RegisterClassW(&WNDCLASSW{hInstance:inst,lpszClassName:class,lpfnWndProc:Some(proc),hIcon:load_icon(ICON_ON,32).unwrap_or_default(),..Default::default()});
 let (x,y)=(GetSystemMetrics(SM_CXSCREEN),GetSystemMetrics(SM_CYSCREEN));
 let scale=windows::Win32::UI::HiDpi::GetDpiForSystem() as i32;
 let (a,b)=((1180*scale/96).min(x-40),(760*scale/96).min(y-80));
 let h=CreateWindowExW(WS_EX_APPWINDOW,class,w!("Afterframe Studio"),WS_POPUP|WS_CLIPCHILDREN|WS_MINIMIZEBOX|WS_MAXIMIZEBOX,(x-a)/2,(y-b)/2,a,b,None,None,Some(inst),None).map_err(|e|e.to_string())?;
 let glass=glass::enable(h);
 let html=include_str!("../ui/index.html")
 .replace(r#"<link rel="stylesheet" href="lens.css">"#,concat!("<style>",include_str!("../ui/lens.css"),"</style>"))
 .replace(r#"<link rel="stylesheet" href="glass.css">"#,concat!("<style>",include_str!("../ui/glass.css"),"</style>"))
 .replace("/*INTRO*/",&format!("window.intro={};",INTRO.replace(false)&&preferences()["skip"]!=true));
 let addr=h.0 as usize;
 let mut context=wry::WebContext::new(std::env::var_os("LOCALAPPDATA").map(|p|PathBuf::from(p).join("Afterframe/WebView")));
 let web=wry::WebViewBuilder::new_with_web_context(&mut context).with_transparent(glass).with_html(html)
 .with_asynchronous_custom_protocol("afclip".into(),|_,req,res|{
    std::thread::spawn(move||res.respond(crate::library::stream(req)));
 })
 .with_navigation_handler(|url|url=="about:blank"||url.starts_with("data:text/html"))
 .with_ipc_handler(move|req|{
   QUEUE.with_borrow_mut(|q|q.push(req.body().clone()));
   let _=PostMessageW(Some(HWND(addr as _)),IPC,WPARAM(0),LPARAM(0));
 }).build(&Host(h)).map_err(|e|{let _=DestroyWindow(h);e.to_string()})?;
 VIEW.set(Some(web));HOST.set(Some(h));
 SetTimer(Some(h),79,700,None);
 let _=ShowWindow(h,SW_SHOW);
 let _=SetForegroundWindow(h);
 Ok(())
 }
}
pub fn closed()->bool{HOST.get().is_none()}
pub fn transferring()->bool{BUSY.load(Ordering::Relaxed)}
pub fn show_updates(){
 UPDATES.set(true);
 if let Err(e)=show(){log(&format!("Dashboard: {e}"));advanced();settings::show_update();}
}
pub fn visible()->bool{HOST.get().is_some_and(|h|unsafe{IsWindowVisible(h).as_bool()})}

pub fn refresh_library(){if visible(){send(json!({"refresh":true}))}}

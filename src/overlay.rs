//! Non-activating, click-through status panel, owned by the tray thread.
use crate::events;
use serde_json::{Value,json};
use crate::{APP, CORNER, DETAIL, OVERLAY};
use std::cell::{Cell,RefCell};
use windows::core::{w, Result};
use windows::Win32::{Foundation::*,Graphics::Gdi::*,System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::GetDpiForSystem,WindowsAndMessaging::*}};

const REFRESH: usize = 91;
#[derive(Default, Clone, PartialEq)]
struct Panel {
    status: String,
    clock: String, fill:i32, active:bool, hidden:bool, saved:bool,
    info: String, stats:String,
    recording: bool,
    rows: Vec<(&'static str, String)>,
}
thread_local! {
    static SAVED: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
    static HANDLE: Cell<Option<HWND>> = const { Cell::new(None) };
    static CORNER_INDEX: Cell<usize> = const { Cell::new(0) };
    static FULL: Cell<bool> = const { Cell::new(false) };
    static PREF:RefCell<Value>=RefCell::new(Value::Null);
    static PANEL: RefCell<Panel> = RefCell::new(Panel::default());
}

fn file()->std::path::PathBuf{crate::app_folder().join("overlay.json")}
fn options(v:&Value)->Value{
 let num=|k:&str,d:u64,lo:u64,hi:u64|v[k].as_u64().unwrap_or(d).clamp(lo,hi);
 let flag=|k:&str,d|v[k].as_bool().unwrap_or(d);
 json!({"scale":num("scale",100,70,150),"opacity":num("opacity",90,40,100),"margin":num("margin",20,0,120),"corner":num("corner",0,0,5),"mini":flag("mini",false),"bar":flag("bar",true),"gamesOnly":flag("gamesOnly",false),"accent":num("accent",0,0,4),"full":flag("full",false),"show":flag("show",false),"fps":flag("fps",true),"kills":flag("kills",true),"latency":flag("latency",true),"mic":flag("mic",true),"game":flag("game",true),"shortcuts":flag("shortcuts",false)})
}
pub fn prefs()->Value{PREF.with_borrow(Clone::clone)}
fn apply(v:Value){
 CORNER_INDEX.set(v["corner"].as_u64().unwrap() as usize);
 FULL.set(v["full"].as_bool().unwrap());
 PREF.set(v);
}
pub fn init(){
 if !prefs().is_null(){return}
 let v=std::fs::read(file()).ok().and_then(|d|serde_json::from_slice(&d).ok()).unwrap_or(Value::Null);
 apply(options(&v));
 if prefs()["show"]==true{let _=action(OVERLAY);}
}
pub fn configure(v:Value)->std::result::Result<(),String>{
 let v=options(&v);
 std::fs::write(file(),v.to_string()).map_err(|e|e.to_string())?;
 apply(v);
 if HANDLE.get().is_some(){action(0).map_err(|e|e.to_string())?}
 Ok(())
}
pub fn enabled()->bool{HANDLE.get().is_some()}
pub fn saved(){SAVED.set(Some(std::time::Instant::now()));}
fn mini()->bool{!FULL.get() && prefs()["mini"]==true}
fn width()->i32{if mini(){196}else{380}}
fn height()->i32{if mini(){48}else if !FULL.get(){64}else if prefs()["shortcuts"]==true{416}else{191}}
fn clock(n:i64)->String{format!("{}:{:02}",n/60,n%60)}
fn meter(elapsed:i64,target:i64)->i32{((elapsed*1000/target.max(1)).clamp(0,1000)) as i32}
fn tone()->u32{[0xDAF78A,0xFFA893,0xFFB3CB,0x85C6FF,0xA393FF][prefs()["accent"].as_u64().unwrap_or(0) as usize]}

fn snapshot() -> Option<Panel> {
    APP.try_with(|slot| {
        let guard = slot.try_borrow().ok()?;
        let a = guard.as_ref()?;
        let c = &a.config;
        let (seconds,left)={
            let b=a.shared.lock().ok()?;
            (b.available()/crate::buffer::SECOND,b.remaining().map(|t|(t+crate::buffer::SECOND-1)/crate::buffer::SECOND))
        };
        let target=i64::from(c.replay_seconds);
        let saved=SAVED.get().is_some_and(|t|t.elapsed().as_secs()<3);
        let status = if saved {"SAVED"} else if a.recording { "REC" } else if !a.on { "OFF" }
            else if seconds>=target {"READY"} else {"FILLING"};
        let stamp=if let Some(t)=left{format!("{} left",clock(t))}
            else if a.on{format!("{} / {}",clock(seconds),clock(target))}else{"Standby".into()};
        let mic = if !c.mic { "Disabled" } else if c.mic_muted { "Muted" } else { "Enabled" };
        let v=prefs();
        let mut rows = Vec::new();
        let mut stats=vec![];
        if v["fps"]==true && a.on{stats.push(format!("{} FPS",events::FPS.get()))}
        if v["latency"]==true && c.ping{stats.push(events::latency())}
        if v["kills"]==true{stats.push(format!("{} K",events::COUNT.get()))}
        let game=events::GAME.with_borrow(Clone::clone);
        let mut info=vec![];
        if v["game"]==true{info.push(if game.is_empty(){"Desktop".into()}else{game.chars().take(18).collect::<String>()})}
        info.push(format!("{} replay",clock(target)));
        if v["mic"]==true{info.push(format!("Mic {mic}"))}
        if FULL.get() {
            for (label,key) in [
                ("Save replay",&c.save_key), ("Record",&c.record_key), ("Mark kill",&c.mark_key), ("Microphone",&c.mic_key),
                ("Discord copy",&c.discord_key), ("Recorder power",&c.on_off_key),
                ("Show / hide",&c.overlay_key), ("Next corner",&c.corner_key),
                ("Compact / full",&c.detail_key), ("Open folder",&c.folder_key), ("Dashboard",&c.settings_key),("Reset kills",&c.reset_key)
            ] {
                if rows.len()<3||v["shortcuts"]==true{rows.push((label,key.text.clone()));}
            }
        }
        Some(Panel { status: status.into(),clock:stamp,fill:if a.on && v["bar"]==true{meter(seconds,target)}else{0},
            hidden:v["gamesOnly"]==true && game.is_empty(),active:a.on,saved,recording: a.recording, rows,
            stats:stats.join("    ·    "),info:info.join("   /   ") })
    }).ok().flatten()
}

fn px(n:i32) -> i32 { n * unsafe { GetDpiForSystem() as i32 } * PREF.with_borrow(|v|v["scale"].as_i64().unwrap_or(100) as i32) / 9600 }

fn position(index:usize,w:i32,h:i32,sw:i32,sh:i32,g:i32) -> (i32,i32) {
    let x=if index>=4{(sw-w)/2}else if index<2{sw-w-g}else{g};
    let y=if matches!(index,1|2|5){sh-h-g}else{g};
    (x.clamp(0,(sw-w).max(0)),y.clamp(0,(sh-h).max(0)))
}

pub fn refresh() {
    let Some(hwnd) = HANDLE.get() else { return };
    let Some(next) = snapshot() else { return };
    if PANEL.with_borrow(|old| old != &next) {
        if PANEL.with_borrow(|p|p.hidden!=next.hidden) {
            unsafe {let _=ShowWindow(hwnd,if next.hidden{SW_HIDE}else{SW_SHOWNOACTIVATE});}
        }
        PANEL.set(next);
        let _ = unsafe { InvalidateRect(Some(hwnd),None,false) };
    }
}

pub fn action(id:usize) -> Result<()> {
    unsafe {
        if id == OVERLAY && let Some(hwnd) = HANDLE.take() {
            let _ = KillTimer(Some(hwnd),REFRESH);
            DestroyWindow(hwnd)?;
            return Ok(());
        }
        if id == CORNER { CORNER_INDEX.set((CORNER_INDEX.get()+1)%6); }
        if id == DETAIL { FULL.set(!FULL.get()); }
        let hwnd = match HANDLE.get() {
            Some(h) => h,
            None => {
                let instance:HINSTANCE = GetModuleHandleW(None)?.into();
                let class = w!("AfterframeHUD");
                let wc = WNDCLASSW { hInstance: instance, lpszClassName: class,
                    lpfnWndProc: Some(message), ..Default::default() };
                RegisterClassW(&wc);
                let h = CreateWindowExW(WS_EX_NOACTIVATE|WS_EX_TOPMOST|WS_EX_TOOLWINDOW|WS_EX_TRANSPARENT|WS_EX_LAYERED,
                    class,w!("Afterframe"),WS_POPUP,0,0,0,0,None,None,Some(instance),None)?;
                if let Err(e) = SetLayeredWindowAttributes(h,COLORREF(0),224,LWA_ALPHA) {
                    let _ = DestroyWindow(h);
                    return Err(e);
                }
                let _ = SetWindowDisplayAffinity(h,WDA_EXCLUDEFROMCAPTURE);
                HANDLE.set(Some(h));
                SetTimer(Some(h),REFRESH,500,None);
                h
            }
        };
        if id==CORNER||id==DETAIL{
           let mut v=prefs();
           v["corner"]=json!(CORNER_INDEX.get());v["full"]=json!(FULL.get());
           let _=std::fs::write(file(),v.to_string());PREF.set(v);
        }
        refresh();
        let v=prefs();
        SetLayeredWindowAttributes(hwnd,COLORREF(0),(v["opacity"].as_u64().unwrap_or(90)*255/100) as u8,LWA_ALPHA)?;
        let (width,height) = (px(width()),px(height()));
        let (x,y) = position(CORNER_INDEX.get(),width,height,GetSystemMetrics(SM_CXSCREEN),GetSystemMetrics(SM_CYSCREEN),px(v["margin"].as_i64().unwrap_or(20) as i32));
        let _=SetWindowRgn(hwnd,Some(CreateRoundRectRgn(0,0,width+1,height+1,px(38),px(38))),true);
        SetWindowPos(hwnd,Some(HWND_TOPMOST),x,y,width,height,SWP_NOACTIVATE|SWP_SHOWWINDOW)?;
        if PANEL.with_borrow(|p|p.hidden){let _=ShowWindow(hwnd,SW_HIDE);}
        let _ = InvalidateRect(Some(hwnd),None,false);
        Ok(())
    }
}

extern "system" fn message(h:HWND,m:u32,w:WPARAM,l:LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_NCHITTEST => return LRESULT(HTTRANSPARENT as isize),
            WM_TIMER if w.0 == REFRESH => refresh(),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h,&mut ps);
                let back=CreateCompatibleDC(Some(dc));
                let bitmap=CreateCompatibleBitmap(dc,px(width()),px(height()));
                if back.is_invalid()||bitmap.is_invalid(){PANEL.with_borrow(|p|draw(dc,p));}
                else {
                    let old=SelectObject(back,bitmap.into());
                    PANEL.with_borrow(|p| draw(back,p));
                    let _=BitBlt(dc,0,0,px(width()),px(height()),Some(back),0,0,SRCCOPY);
                    SelectObject(back,old);
                }
                let _=DeleteObject(bitmap.into());
                let _=DeleteDC(back);
                let _ = EndPaint(h,&ps);
            }
            _ => return DefWindowProcW(h,m,w,l),
        }
        LRESULT(0)
    }
}

fn draw(dc:HDC,p:&Panel) {
    unsafe {
        let width=width();
        let fill = |x,top,right,bottom,color| {
            let brush=CreateSolidBrush(COLORREF(color));
            FillRect(dc,&RECT{left:px(x),top:px(top),right:px(right),bottom:px(bottom)},brush);
            let _=DeleteObject(brush.into());
        };
        let accent = if p.saved {0xA7FFA5} else if p.recording {0x9381FF} else if !p.active {0xCCBBB3} else {tone()};
        fill(0,0,width,height(),0x29190F);
        for n in 0..24u32 {
            fill(0,n as i32*2,width,n as i32*2+2,0x29190F+(24-n)*0x020101);
        }
        fill(0,0,width,1,0xC6AAA3);
        let font = CreateFontW(-px(14),0,0,0,600,0,0,0,DEFAULT_CHARSET,OUT_DEFAULT_PRECIS,CLIP_DEFAULT_PRECIS,CLEARTYPE_QUALITY,0,w!("Segoe UI"));
        let old = SelectObject(dc,font.into());
        SetBkMode(dc,TRANSPARENT);
        let text = |s:&str,left:i32,right:i32,y:i32,align:bool,color| {
            let mut area=RECT{left:px(left),top:px(y),right:px(right),bottom:px(y+24)};
            SetTextColor(dc,COLORREF(color));
            let mut chars:Vec<u16>=s.encode_utf16().collect();
            DrawTextW(dc,&mut chars,&mut area,DT_SINGLELINE|DT_NOPREFIX|DT_VCENTER|DT_END_ELLIPSIS|if align {DT_RIGHT}else{DT_LEFT});
        };
        let y=if mini(){9}else{4};
        text(&format!("●  {}",p.status),14,93,y,false,accent);
        text(&p.clock,94,if mini(){width-13}else{190},y,mini(),0xFFFFFF);
        if !mini(){
            text(&p.stats,194,width-15,4,true,0xF8E9DF);
            text(&p.info,16,width-16,28,false,0xDEC8BB);
        }
        if prefs()["bar"]==true{
            let y=if mini(){36}else{54};
            fill(16,y,width-16,y+3,0x554539);
            if p.fill>0{fill(16,y,16+(width-32)*p.fill/1000,y+3,accent);}
        }
        if FULL.get(){
            fill(15,68,width-15,69,0x48382B);
            text("SHORTCUTS",18,180,74,false,0xCAB6A9);
        }
        for (i,(label,key)) in p.rows.iter().enumerate(){
            let y=102+i as i32*25;
            text(label,18,169,y,false,0xFFEFDF);
            text(key,171,width-18,y,true,accent);
        }
        SelectObject(dc,old);
        let _ = DeleteObject(font.into());
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn clockwise() {
        assert_eq!([0,1,2,3].map(|i| super::position(i,300,100,1000,600,20)),
                   [(680,20),(680,480),(20,480),(20,20)]);
    }
}

#[test]
fn liquid_hud_limits(){
 let v=options(&json!({"scale":800,"margin":900,"accent":55,"opacity":2}));
 assert_eq!(v["scale"],150);assert_eq!(v["margin"],120);assert_eq!(v["accent"],4);assert_eq!(v["opacity"],40);
}

#[test]
fn liquid_hud_meter_and_anchors(){
 assert_eq!(clock(900),"15:00");
 assert_eq!(meter(30,60),500);
 assert_eq!(meter(90,60),1000);
 assert_eq!(position(4,380,64,1280,720,20),(450,20));
 assert_eq!(position(5,380,64,1280,720,20),(450,636));
 let legacy=options(&json!({}));
 assert_eq!(legacy["bar"],true);
 assert_eq!(legacy["mini"],false);
 assert_eq!(legacy["gamesOnly"],false);
}

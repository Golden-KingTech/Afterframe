//! Non-activating, click-through status panel, owned by the tray thread.
use crate::events;
use crate::{APP, CORNER, DETAIL, OVERLAY};
use std::cell::{Cell,RefCell};
use windows::core::{w, Result};
use windows::Win32::{Foundation::*,Graphics::Gdi::*,System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::GetDpiForSystem,WindowsAndMessaging::*}};

const REFRESH: usize = 91;
#[derive(Default, Clone, PartialEq)]
struct Panel {
    status: String,
    info: String, stats:String,
    recording: bool,
    rows: Vec<(&'static str, String)>,
}
thread_local! {
    static HANDLE: Cell<Option<HWND>> = const { Cell::new(None) };
    static CORNER_INDEX: Cell<usize> = const { Cell::new(0) };
    static FULL: Cell<bool> = const { Cell::new(true) };
    static PANEL: RefCell<Panel> = RefCell::new(Panel::default());
}

fn snapshot() -> Option<Panel> {
    APP.try_with(|slot| {
        let guard = slot.try_borrow().ok()?;
        let a = guard.as_ref()?;
        let c = &a.config;
        let status = if a.recording { "REC" } else if a.on { "REPLAY ON" } else { "OFF" };
        let mic = if !c.mic { "Disabled" } else if c.mic_muted { "Muted" } else { "Enabled" };
        let mut rows = Vec::new();
        if FULL.get() {
            for (label,key) in [
                ("Save replay",&c.save_key), ("Record",&c.record_key), ("Microphone",&c.mic_key),
                ("Discord copy",&c.discord_key), ("Recorder power",&c.on_off_key),
                ("Show / hide",&c.overlay_key), ("Next corner",&c.corner_key),
                ("Compact / full",&c.detail_key), ("Open folder",&c.folder_key), ("Dashboard",&c.settings_key),("Mark kill",&c.mark_key),("Reset kills",&c.reset_key)
            ] {
                rows.push((label,key.text.clone()));
            }
        }
        Some(Panel { status: status.into(), recording: a.recording, rows,
            stats:format!("{} kills    ·    {} capture FPS    ·    {}",events::COUNT.get(),events::FPS.get(),events::latency()), info: format!("{}s target   /   {} fps   /   Mic {}",c.replay_seconds,c.fps,mic) })
    }).ok().flatten()
}

fn px(n:i32) -> i32 { n * unsafe { GetDpiForSystem() as i32 } / 96 }

fn position(index:usize,w:i32,h:i32,sw:i32,sh:i32,g:i32) -> (i32,i32) {
    (if index < 2 { (sw-w-g).max(0) } else { g },
     if index == 1 || index == 2 { (sh-h-g).max(0) } else { g })
}

pub fn refresh() {
    let Some(hwnd) = HANDLE.get() else { return };
    let Some(next) = snapshot() else { return };
    if PANEL.with_borrow(|old| old != &next) {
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
        if id == CORNER { CORNER_INDEX.set((CORNER_INDEX.get()+1)%4); }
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
        refresh();
        let (width,height) = (px(352),px(if FULL.get() { 405 } else { 94 }));
        let (x,y) = position(CORNER_INDEX.get(),width,height,GetSystemMetrics(SM_CXSCREEN),GetSystemMetrics(SM_CYSCREEN),px(20));
        let _=SetWindowRgn(hwnd,Some(CreateRoundRectRgn(0,0,width+1,height+1,px(38),px(38))),true);
        SetWindowPos(hwnd,Some(HWND_TOPMOST),x,y,width,height,SWP_NOACTIVATE|SWP_SHOWWINDOW)?;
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
                PANEL.with_borrow(|p| draw(dc,p));
                let _ = EndPaint(h,&ps);
            }
            _ => return DefWindowProcW(h,m,w,l),
        }
        LRESULT(0)
    }
}

fn draw(dc:HDC,p:&Panel) {
    unsafe {
        let fill = |top,bottom,color| {
            let brush = CreateSolidBrush(COLORREF(color));
            FillRect(dc,&RECT{left:0,top:px(top),right:px(352),bottom:px(bottom)},brush);
            let _ = DeleteObject(brush.into());
        };
        let accent = if p.recording { 0x7970FF } else { 0xEBF48F };
        fill(0,405,0x311D16);
        for n in 0..32u32 {
            let v=32-n;
            fill(n as i32*3,n as i32*3+3,0x311D16+v*0x020101);
        }
        fill(0,1,0xECDCCA);
        fill(89,90,0x745B51);
        let font = CreateFontW(-px(14),0,0,0,500,0,0,0,DEFAULT_CHARSET,OUT_DEFAULT_PRECIS,CLIP_DEFAULT_PRECIS,CLEARTYPE_QUALITY,0,w!("Segoe UI"));
        let old = SelectObject(dc,font.into());
        SetBkMode(dc,TRANSPARENT);
        let text = |s:&str,y:i32,right:bool,color| {
            let mut area = RECT { left:px(15), top:px(y), right:px(337), bottom:px(y+24) };
            SetTextColor(dc,COLORREF(color));
            let mut chars:Vec<u16> = s.encode_utf16().collect();
            DrawTextW(dc,&mut chars,&mut area,DT_SINGLELINE|DT_NOPREFIX|DT_VCENTER|if right { DT_RIGHT } else { DT_LEFT });
        };
        text("AFTERFRAME",9,false,0xFFFFFF);
        text(&p.status,9,true,accent);
        text(&p.info,34,false,0xF6DFCF);
        text(&p.stats,59,false,accent);
        for (i,(label,key)) in p.rows.iter().enumerate() {
            let y = 96+i as i32*25;
            text(label,y,false,0xFFEFDF);
            text(key,y,true,0xEBF48F);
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

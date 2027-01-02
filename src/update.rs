//! Checks stable Afterframe releases and installs verified updates in standby, on quit or on request.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

const LATEST: &str = "https://api.github.com/repos/Golden-KingTech/Afterframe/releases/latest";
const DOWNLOADS: &str = "https://github.com/Golden-KingTech/Afterframe/releases/download";
/// The app itself in a release, next to the zip for people who do not have it yet.
const FILE: &str = "Afterframe.exe";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A version on GitHub that is newer than this one.
#[derive(Clone, PartialEq, Debug)]
pub struct Release {
    pub version: String,
    /// What is new, one line each.
    pub changes: Vec<String>,
    sha256: String,
    size: usize,
}

/// Windows' own curl does the downloading, so no network code is loaded while playing.
fn download(address: &str, limit: usize, mut progress: impl FnMut(usize)) -> Result<Vec<u8>, String> {
    use std::process::Stdio;
    use std::io::Read;
    let windows = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Missing Windows directory")?);
    let mut child = Command::new(windows.join("System32/curl.exe"))
        .args(["-q","--fail","--silent","--location","--proto","=https","--proto-redir","=https",
               "--user-agent","Afterframe","--connect-timeout","10","--max-time","120",
               "--max-filesize",&limit.to_string(),address])
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped())
        .spawn().map_err(|e| e.to_string())?;
    let mut stream = child.stdout.take().unwrap();
    let mut bytes = Vec::with_capacity(limit);
    let mut chunk = [0u8; 32768];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) if bytes.len()+n <= limit => {
                bytes.extend_from_slice(&chunk[..n]);
                progress(bytes.len());
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Invalid or oversized GitHub response.".into());
            }
        }
    }
    if !child.wait().map_err(|e|e.to_string())?.success() {
        return Err("Could not download from GitHub. Check your connection and try again.".into());
    }
    Ok(bytes)
}

/// The list in the text of a release, without the signs for bold and code. Short, so it fits on a small screen.
fn changes(text: &str) -> Vec<String> {
    let items = text.lines().filter_map(|l| l.trim().strip_prefix("- ").or(l.trim().strip_prefix("* ")));
    items.take(6).map(|i| i.replace("**", "").replace(['`', '*'], "").trim().chars().filter(|c| !c.is_control()).take(160).collect()).collect()
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Option<Vec<u32>> = version.split('.').map(|n| if n.bytes().all(|c| c.is_ascii_digit()) { n.parse().ok() } else { None }).collect();
    parts?.try_into().ok()
}

/// Reads GitHub's answer. None when `current` is the newest.
fn read(json: &str, current: &str) -> Result<Option<Release>, String> {
    let info: serde_json::Value = serde_json::from_str(json).map_err(|_| "Invalid release information")?;
    if info["draft"] == true || info["prerelease"] == true { return Ok(None); }
    let version = info["tag_name"].as_str().and_then(|t| t.strip_prefix('v')).ok_or("Missing release tag")?;
    if numbers(version).ok_or("Invalid release version")? <= numbers(current).ok_or("Invalid app version")? {
        return Ok(None);
    }
    let file = info["assets"].as_array().and_then(|a| a.iter().find(|f| f["name"] == FILE))
        .ok_or("Windows build is not available yet.")?;
    let sha256 = file["digest"].as_str().and_then(|d|d.strip_prefix("sha256:"))
        .filter(|d|d.len()==64 && d.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or("Missing GitHub checksum. Update blocked.")?.to_ascii_lowercase();
    let size = file["size"].as_u64().filter(|n| (1..=67_108_864).contains(n))
        .ok_or("Invalid Windows build size.")? as usize;
    let body = info["body"].as_str().unwrap_or_default();
    let mut changes = changes(body);
    if changes.is_empty() && !body.is_empty() { changes.push(body.chars().take(500).collect()); }
    Ok(Some(Release { version: version.into(), changes, sha256, size }))
}

/// Changed every time Afterframe has looked for a new version by itself.
fn last_look() -> PathBuf {
    crate::app_folder().join("update.txt")
}

fn is_old(file: &Path) -> bool {
    let age = std::fs::metadata(file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    age.is_none_or(|a| a.as_secs() >= 24 * 60 * 60)
}

/// Whether the last look was a day ago.
pub fn is_due() -> bool {
    is_old(&last_look())
}

pub fn looked() {
    let _ = std::fs::write(last_look(), "Afterframe last looked for a new version when this file was changed.\r\n");
}

pub fn look() -> Result<Option<Release>, String> {
    let bytes = download(LATEST, 1_048_576, |_|{})?;
    read(std::str::from_utf8(&bytes).map_err(|_|"Invalid GitHub response")?, VERSION)
}

fn sha256(data: &[u8]) -> String {
    let mut hash = [0; 32];
    if unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) }.0 != 0 { return String::new(); }
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// Where the new app waits until it takes the place of this one, and where this one goes then.
fn new_and_old(app: &Path) -> (PathBuf, PathBuf) {
    (app.with_extension("new.exe"), app.with_extension("old.exe"))
}

use std::sync::Mutex;
use serde_json::{Value, json};

fn preference() -> PathBuf { crate::app_folder().join("manual-updates.txt") }
static AUTO: std::sync::LazyLock<std::sync::atomic::AtomicBool> =
    std::sync::LazyLock::new(||std::sync::atomic::AtomicBool::new(!preference().try_exists().unwrap_or(true)));
pub fn automatic() -> bool { AUTO.load(std::sync::atomic::Ordering::Acquire) }
pub fn set_automatic(on:bool) -> Result<(),String>{
    let mut u=STATUS.lock().unwrap();
    if matches!(u.phase,"downloading"|"verifying"|"installing"|"ready"){return Err("Wait for the update to finish.".into())}
    if on != automatic() {
        if on {std::fs::remove_file(preference())}
        else {std::fs::write(preference(),"Afterframe: notify only")}
        .map_err(|e|format!("Could not save update preference. {e}"))?;
        AUTO.store(on,std::sync::atomic::Ordering::Release);
    }
    if !on && u.phase=="queued"{u.phase="available";u.verified=None;}
    drop(u);
    if on {check(true)}
    Ok(())
}
struct Status {
    phase: &'static str,
    release: Option<Release>,
    percent: usize,
    error: String,
    verified: Option<Vec<u8>>,
}
static STATUS: Mutex<Status> = Mutex::new(Status {
    phase: "idle", release: None, percent: 0, error: String::new(), verified: None,
});

pub fn status() -> Value {
    let u = STATUS.lock().unwrap();
    json!({"auto":automatic(),"current": VERSION, "phase": u.phase, "percent": u.percent, "error": u.error,
           "version": u.release.as_ref().map(|r| &r.version),
           "changes": u.release.as_ref().map(|r| &r.changes),
           "bytes": u.release.as_ref().map(|r|r.size)})
}

pub fn check(auto: bool) {
    {
        let mut u = STATUS.lock().unwrap();
        if matches!(u.phase,"queued"|"checking"|"downloading"|"verifying"|"ready"|"installing") { return; }
        u.phase = "checking";
        u.error.clear();
        u.release = None;
    }
    std::thread::spawn(move || {
        let result = look();
        let mut u = STATUS.lock().unwrap();
        match result {
            Ok(found) => {
                u.release = found.clone();
                u.phase = if found.is_some() { "available" } else { "current" };
                drop(u);
                looked();
                if auto && let Some(release) = found && crate::game::current().is_none() {
                    if automatic(){let _=start_download(&release.version,true);}
                    else{crate::popup::show(&release);}
                }
            }
            Err(e) => {u.phase = "error"; u.error = e;}
        }
    });
}

fn validate(r: &Release, data: &[u8]) -> Result<(), String> {
    if data.len() != r.size || !data.starts_with(b"MZ") || sha256(data) != r.sha256 {
        return Err("File verification failed. Your installed version was kept.".into());
    }
    Ok(())
}

pub fn fetch(release: &Release) -> Result<(), String> {
    let data = download(&format!("{DOWNLOADS}/v{}/{FILE}", release.version), release.size, |n| {
        STATUS.lock().unwrap().percent = n*100/release.size;
    })?;
    STATUS.lock().unwrap().phase = "verifying";
    validate(release, &data)?;
    STATUS.lock().unwrap().verified = Some(data);
    Ok(())
}

pub fn begin(version:&str)->Result<(),String> { start_download(version,false) }
fn start_download(version: &str, background:bool) -> Result<(), String> {
    let mut u = STATUS.lock().unwrap();
    if background && !automatic(){return Ok(())}
    if !background && u.phase=="queued" && u.release.as_ref().is_some_and(|r|r.version==version) {
        u.phase="ready";
        return Ok(());
    }
    let r = u.release.clone().filter(|r|r.version==version && u.phase=="available")
        .ok_or("Check for updates again.")?;
    u.phase = "downloading";
    u.percent = 0;
    u.error.clear();
    drop(u);
    std::thread::spawn(move || match fetch(&r) {
        Ok(()) => STATUS.lock().unwrap().phase = if background {"queued"} else {"ready"},
        Err(e) => failed(e),
    });
    Ok(())
}

pub fn queued()->bool { STATUS.lock().unwrap().phase=="queued" && automatic() }
pub fn ready() -> bool { STATUS.lock().unwrap().phase == "ready" }
pub fn failed(error: String) {
    let mut u = STATUS.lock().unwrap();
    u.verified = None;
    u.phase = "error";
    u.error = error;
    u.release = None;
}

/// Windows lets a running app be renamed, but not overwritten.
fn swap(app: &Path) -> std::io::Result<()> {
    let (new, old) = new_and_old(app);
    if old.try_exists()? { return Err(std::io::ErrorKind::AlreadyExists.into()); }
    std::fs::rename(app, &old)?;
    std::fs::rename(&new, app).inspect_err(|_| {
        let _ = std::fs::rename(&old, app);
    })
}

/// Puts the fetched app in the place of this one. It is used from the next start on.
pub fn install() -> Result<(), String> {
    use std::io::Write;
    let app = std::env::current_exe().map_err(|e|e.to_string())?;
    let data = {
        let mut u = STATUS.lock().unwrap();
        u.phase = "installing";
        u.verified.take().ok_or("No verified download")?
    };
    let new = new_and_old(&app).0;
    let mut out = std::fs::File::create_new(&new)
        .map_err(|e|format!("Use a writable folder and check for an existing .new.exe file. {e}"))?;
    let write = out.write_all(&data).and_then(|_|out.sync_all());
    drop(out);
    write.and_then(|_|swap(&app)).map_err(|e| {
        let _ = std::fs::remove_file(&new);
        format!("Could not replace Afterframe. {e}")
    })
}

/// Goes back to this app, for when the new one does not start.
pub fn undo() {
    if let Ok(app) = std::env::current_exe() {
        let _ = std::fs::rename(new_and_old(&app).1, &app);
    }
}

// On a normal quit Windows can still have the previous image open.
// Only clean a backup matching the hash we recorded during this swap.
fn receipt(app:&Path)->PathBuf {app.with_extension("af-previous.sha256")}
pub fn install_on_exit()->Result<(),String>{
    let app=std::env::current_exe().map_err(|e|e.to_string())?;
    let hash=sha256(&std::fs::read(&app).map_err(|e|e.to_string())?);
    if hash.len()!=64{return Err("Cannot verify the previous app".into())}
    install()?;
    std::fs::write(receipt(&app),hash).map_err(|e|e.to_string())
}
pub fn finish_exit_update(){
    let Ok(app)=std::env::current_exe() else{return};
    let Ok(hash)=std::fs::read_to_string(receipt(&app)) else{return};
    let old=new_and_old(&app).1;
    if hash.len()==64 && std::fs::read(&old).is_ok_and(|data|sha256(&data)==hash) {
        clean_up();
    }
    if !old.exists(){let _=std::fs::remove_file(receipt(&app));}
}

/// Deletes the version before this one, which may take a moment to end.
pub fn clean_up() {
    let Ok(app) = std::env::current_exe() else { return };
    let (_, old) = new_and_old(&app);
    for _ in 0..60 {
        if !old.exists() || std::fs::remove_file(&old).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liquid_update_manifest() {
        let data = b"MZtest";
        let mut info = json!({"tag_name":"v1.10.0","body":"- **New** feature","assets":[
            {"name":"Afterframe.exe","digest":format!("sha256:{}",sha256(data)),"size":data.len()}]});
        let release = read(&info.to_string(),"1.9.3").unwrap().unwrap();
        assert_eq!(release.changes, ["New feature"]);
        assert!(validate(&release,data).is_ok());
        assert!(validate(&release,b"MZevil").is_err());
        assert!(validate(&release,b"MZ").is_err());
        for current in ["1.10.0","2.0.0"] { assert_eq!(read(&info.to_string(),current),Ok(None)); }
        for tag in ["1.10.0","v1.10","v1/../x","v2.0.0-beta",""] {
            info["tag_name"]=json!(tag);
            assert!(read(&info.to_string(),VERSION).is_err());
        }
        info["tag_name"]=json!("v99.1.0");
        info["prerelease"]=json!(true);
        assert_eq!(read(&info.to_string(),VERSION),Ok(None));
        info["prerelease"]=json!(false);
        info["assets"][0]["digest"]=json!("sha256:bad");
        assert!(read(&info.to_string(),VERSION).is_err());
        info["assets"]=json!([]);
        assert!(read(&info.to_string(),VERSION).is_err());
    }

    #[test]
    fn liquid_release_asset() {
        let Ok(path)=std::env::var("AF_RELEASE_FIXTURE") else{return};
        let r=read(&std::fs::read_to_string(path).unwrap(),"0.0.0").unwrap().unwrap();
        let data=download(&format!("{DOWNLOADS}/v{}/{FILE}",r.version),r.size,|_|{}).unwrap();
        validate(&r,&data).unwrap();
        println!("Verified official Afterframe {} download ({} bytes)",r.version,r.size);
    }

    #[test]
    fn looks_once_a_day() {
        let file = std::env::temp_dir().join(format!("afterframe look {}.txt", std::process::id()));
        assert!(is_old(&file), "never looked");
        std::fs::write(&file, "").unwrap();
        assert!(!is_old(&file));
        let day_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(24 * 60 * 60 + 1);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(day_ago).unwrap();
        assert!(is_old(&file));
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn sha256_is_right() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn the_old_app_stays_when_the_new_one_is_missing() {
        let folder = std::env::temp_dir().join(format!("afterframe update {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let app = folder.join("Afterframe.exe");
        std::fs::write(&app, "1").unwrap();
        assert!(swap(&app).is_err());
        assert_eq!(std::fs::read(&app).unwrap(), b"1");
        std::fs::write(folder.join("Afterframe.new.exe"), "2").unwrap();
        swap(&app).unwrap();
        assert_eq!(std::fs::read(&app).unwrap(), b"2");
        assert_eq!(std::fs::read(folder.join("Afterframe.old.exe")).unwrap(), b"1");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

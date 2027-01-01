//! The webview receives opaque clip identifiers. No request specifies a filesystem path.
use std::{fs::{self,File},io::{self,Read,Seek,SeekFrom},path::{Path,PathBuf},sync::{LazyLock,Mutex},hash::{RandomState,BuildHasher},collections::HashMap,time::SystemTime};
use serde_json::{Value,json};
use wry::http::{Request,Response};
const BIN:&str=".Afterframe-Trash";
static SESSION:LazyLock<RandomState>=LazyLock::new(RandomState::new);
static INDEX:LazyLock<Mutex<HashMap<String,Clip>>>=LazyLock::new(Default::default);

#[derive(Clone)]
struct Clip{p:PathBuf,stamp:SystemTime,size:u64,trash:bool}
fn safe(p:&Path)->bool{
 use std::os::windows::fs::MetadataExt;
 fs::symlink_metadata(p).is_ok_and(|m|m.file_attributes()&0x400==0)
}
impl Clip {
 fn valid(&self)->bool{
  safe(&self.p)&&self.p.parent().is_some_and(safe)&&self.p.metadata().is_ok_and(|m|m.len()==self.size&&m.modified().ok()==Some(self.stamp))
 }
}
fn get(id:&str)->Option<Clip>{INDEX.lock().ok()?.get(id).cloned().filter(Clip::valid)}
pub fn path(id:&str)->Option<PathBuf>{get(id).map(|c|c.p)}
fn root()->PathBuf{crate::APP.with_borrow(|a|a.as_ref().unwrap().config.output.clone())}
pub fn scan()->Value{
 let root=root();
 let mut all=vec![];
 let mut dirs=vec![root.clone()];
 while let Some(dir)=dirs.pop(){
 for trash in [false,true]{
  let d=if trash{dir.join(BIN)}else{dir.clone()};
  if !safe(&d){continue}
  for f in fs::read_dir(&d).into_iter().flatten().flatten(){
   let p=f.path();
   if !safe(&p){continue}
   if p.is_dir()&&!trash&&dir==root&&!f.file_name().eq_ignore_ascii_case(BIN){dirs.push(p);continue}
   if !p.extension().is_some_and(|s|s.eq_ignore_ascii_case("mp4")){continue}
   let Ok(m)=f.metadata() else{continue};
   if !m.is_file()||m.len()==0{continue}
   let Ok(stamp)=m.modified() else{continue};
   all.push(Clip{p,stamp,size:m.len(),trash});
  }
 }}
 all.sort_by_key(|c|std::cmp::Reverse(c.stamp));
 let mut index=HashMap::new();
 let mut items=vec![];
 for c in all{
  let p=&c.p;
  let parent=p.parent().unwrap();
  let folder=if c.trash{parent.parent().unwrap()}else{parent};
  let key=format!("{:016x}",SESSION.hash_one((p,c.stamp,c.size)));
  let time=c.stamp.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
  items.push(json!({"key":key,"trash":c.trash,"name":p.file_stem().unwrap().to_string_lossy(),"folder":folder.file_name().unwrap_or_default().to_string_lossy(),"bytes":c.size,"mb":c.size/1000000,"time":time.as_secs(),"created":time.as_millis()}));
  index.insert(key,c);
 }
 *INDEX.lock().unwrap()=index;
 json!({"files":items})
}
fn relocate(c:&Clip)->io::Result<()>{
 let p=&c.p;
 let dir=p.parent().unwrap();
 let original=if c.trash{dir.parent().unwrap()}else{dir};
 if !c.valid()||!safe(original){return Err(io::Error::other("Clip changed. Refresh your library."))}
 let target=if c.trash{original.to_owned()}else{dir.join(BIN)};
 fs::create_dir_all(&target)?;
 if !safe(&target){return Err(io::Error::other("Unsafe destination"))}
 // Check the complete group before moving the first file.
 let mut pairs=vec![];
 for src in crate::mp4::part_names(p).into_iter().chain([p.clone()]){
  if !src.try_exists()?{continue}
  if !safe(&src)||!src.is_file(){return Err(io::Error::other("Invalid companion file"))}
  let dst=target.join(src.file_name().unwrap());
  if dst.try_exists()?{return Err(io::Error::other("A file with this name already exists. No files replaced."))}
  pairs.push((src,dst));
 }
 for (i,(src,dst)) in pairs.iter().enumerate(){
  // MoveFileW fails if a destination appeared after the checks above.
  let mv=|a:&Path,b:&Path|unsafe{windows::Win32::Storage::FileSystem::MoveFileW(&windows::core::HSTRING::from(a),&windows::core::HSTRING::from(b))};
  if let Err(e)=mv(src,dst){
    for (a,b) in pairs[..i].iter().rev(){let _=mv(b,a);}
    return Err(io::Error::other(e.to_string()))
  }
 }
 Ok(())
}
pub fn change(ids:&Value,restore:bool)->Result<(),String>{
 let ids=ids.as_array().ok_or("No clips selected")?;
 let mut errors=vec![];
 for id in ids{
  if let Some(c)=id.as_str().and_then(get).filter(|c|c.trash==restore){
    if let Err(e)=relocate(&c){errors.push(e.to_string())}
  }else{errors.push("Clip changed. Refresh and try again.".into())}
 }
 if errors.is_empty(){Ok(())}else{Err(format!("{} skipped. {}",errors.len(),errors[0]))}
}
pub fn reveal(id:&str){
 if let Some(p)=path(id){crate::open(p.parent().unwrap())}
}
fn bounds(range:&str,len:u64)->Option<(u64,u64)>{
 let (a,b)=range.strip_prefix("bytes=")?.split_once('-')?;
 let start=if a.is_empty(){len.saturating_sub(b.parse().ok()?)}else{a.parse().ok()?};
 let end=if b.is_empty()||a.is_empty(){len.checked_sub(1)?}else{b.parse::<u64>().ok()?.min(len.checked_sub(1)?)};
 (start<=end).then(||(start,end.min(start.saturating_add(2*1024*1024-1))))
}
pub fn stream(req:Request<Vec<u8>>)->Response<Vec<u8>>{
 let empty=|code:u16|Response::builder().status(code).body(vec![]).unwrap();
 let id=req.uri().path().trim_start_matches('/').trim_end_matches(".mp4");
 let Some(c)=get(id)else{return empty(404)};
 let head=req.method()=="HEAD";
 let range=req.headers().get("range").and_then(|v|v.to_str().ok()).unwrap_or("bytes=0-");
 let Some((start,end))=bounds(range,c.size)else{return empty(416)};
 let mut data=Vec::new();
 let len=end-start+1;
 let mut resp=Response::builder().header("Content-Type","video/mp4").header("Cache-Control","no-store").header("Accept-Ranges","bytes");
 if !head{
  let Ok(mut f)=File::open(c.p)else{return empty(404)};
  if f.seek(SeekFrom::Start(start)).is_err()||f.take(len).read_to_end(&mut data).is_err()||data.len() as u64!=len{return empty(500)}
  if req.headers().contains_key("range")||len!=c.size{resp=resp.status(206).header("Content-Range",format!("bytes {start}-{end}/{}",c.size))}
 }
 resp.header("Content-Length",if head{c.size}else{len}).body(data).unwrap()
}
#[test]
fn liquid_preview_ranges(){
 assert_eq!(bounds("bytes=50-",100),Some((50,99)));
 assert_eq!(bounds("bytes=-12",100),Some((88,99)));
 assert_eq!(bounds("bytes=0-",50000000),Some((0,2097151)));
 assert_eq!(bounds("bytes=600-700",100),None);
 assert_eq!(bounds("bytes=9-4",100),None);
}
#[test]
fn liquid_restore(){
 let dir=std::env::temp_dir().join(format!("afterframe-test-{}",std::process::id()));
 fs::create_dir(&dir).unwrap();
 let p=dir.join("clip.mp4");
 let audio=crate::mp4::part_names(&p)[0].clone();
 fs::write(&p,b"clip").unwrap();fs::write(&audio,b"sound").unwrap();
 let mut c=Clip{stamp:p.metadata().unwrap().modified().unwrap(),size:4,p:p.clone(),trash:false};
 relocate(&c).unwrap();assert!(!p.exists()&&!audio.exists());
 c.p=dir.join(BIN).join("clip.mp4");c.trash=true;
 fs::write(&p,b"new").unwrap();assert!(relocate(&c).is_err());assert_eq!(fs::read(&p).unwrap(),b"new");
 fs::remove_file(&p).unwrap();relocate(&c).unwrap();
 assert_eq!(fs::read(&audio).unwrap(),b"sound");assert_eq!(fs::read(&p).unwrap(),b"clip");
 fs::remove_dir_all(dir).unwrap();
}

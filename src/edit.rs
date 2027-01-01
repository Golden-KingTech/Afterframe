//! Non-destructive Media Foundation exports. Only the UI's opaque clip ID selects a source.
use crate::{buffer::SECOND,mp4};
use serde_json::{Value,json};
use std::{path::{Path,PathBuf},sync::{Mutex,atomic::{AtomicBool,AtomicU32,Ordering::Relaxed}},fs};
use windows::{core::{HSTRING,Interface},Win32::Media::MediaFoundation::*};
type Res<T>=Result<T,String>;
static BUSY:AtomicBool=AtomicBool::new(false);
static STOP:AtomicBool=AtomicBool::new(false);
static PROGRESS:AtomicU32=AtomicU32::new(0);
static RESULT:Mutex<Option<Res<PathBuf>>>=Mutex::new(None);

pub fn cancel(){STOP.store(true,Relaxed);}
pub fn active()->bool{BUSY.load(Relaxed)}
pub fn poll()->Option<Value>{
 if let Some(result)=RESULT.lock().unwrap().take(){
   BUSY.store(false,Relaxed);
   return Some(match result{
     Ok(file)=>json!({"exported":file.file_stem().unwrap().to_string_lossy(),"folder":file.parent().unwrap().file_name().unwrap_or_default().to_string_lossy()}),
     Err(e)=>json!({"exportError":e})
   })
 }
 active().then(||json!({"progress":PROGRESS.load(Relaxed)}))
}
pub fn start(id:&str,v:&Value)->Res<()>{
 let src=crate::library::path(id).ok_or("This clip changed. Refresh the library.")?;
 let edit=Edit::parse(v)?;
 if BUSY.swap(true,Relaxed){return Err("An export is already running".into())}
 STOP.store(false,Relaxed); PROGRESS.store(0,Relaxed);
 std::thread::spawn(move||{
  crate::start_com();
  let result=unsafe{MFStartup(MF_VERSION,MFSTARTUP_FULL)}.map_err(|e|e.to_string()).and_then(|_|{
    let result=export(&src,&edit);
    unsafe{let _=MFShutdown();}
    result
  });
  *RESULT.lock().unwrap()=Some(result);
 });
 Ok(())
}
struct Edit{start:i64,end:i64,x:usize,y:usize,w:usize,h:usize,width:usize,height:usize,fps:u32,volume:f64,fade_in:f64,fade_out:f64,cap:u64,rate:u32}
impl Edit{
 fn parse(v:&Value)->Res<Self>{
  let num=|k:&str,min:f64,max:f64|v[k].as_f64().filter(|x|x.is_finite()&&*x>=min&&*x<=max).ok_or_else(||format!("Invalid {k}"));
  let even=|k:&str,min:f64|num(k,min,8192.).map(|n|n as usize & !1);
  let e=Self{start:(num("start",0.,86400.)?*SECOND as f64) as i64,end:(num("end",0.,86400.)?*SECOND as f64) as i64,
   x:even("x",0.)?,y:even("y",0.)?,w:even("w",64.)?,h:even("h",64.)?,width:even("width",64.)?,height:even("height",64.)?,
   fps:num("fps",1.,120.)? as u32,volume:num("volume",0.,200.)?/100.,fade_in:num("fadeIn",0.,10.)?,fade_out:num("fadeOut",0.,10.)?,
   cap:(num("mb",0.,4000.)?*1e6) as u64,rate:(num("mbps",0.1,80.)?*1e6) as u32};
  if e.end-e.start<SECOND/5||e.width>e.w||e.height>e.h||e.width.max(e.height)>4096{return Err("Choose at least 0.2 seconds and a smaller output size.".into())}
  Ok(e)
 }
 fn bitrate(&self)->Res<u32>{
   if self.cap==0{return Ok(self.rate)}
   let bps=self.cap as f64*7.36*SECOND as f64/(self.end-self.start) as f64-if self.volume>0.{128000.}else{0.};
   if bps<100000.{return Err("This limit is too small. Shorten the clip or raise the MB limit.".into())}
   Ok((bps as u32).min(self.rate))
 }
}
fn export(src:&Path,e:&Edit)->Res<PathBuf>{
 let mut rate=e.bitrate()?;
 let parent=src.parent().ok_or("Missing folder")?;
 let dir=parent.join(format!(".af-export-{}-{}",std::process::id(),crate::now()));
 fs::create_dir(&dir).map_err(|x|x.to_string())?;
 let tmp=dir.join("render.mp4");
 let result=(||{
   for _ in 0..3{
    if STOP.load(Relaxed){return Err("Export cancelled".into())}
    render(src,&tmp,e,rate).map_err(|x|if STOP.load(Relaxed){"Export cancelled".to_string()}else{format!("Windows encoder failed ({x}). Try 720p at 30 FPS.")})?;
    if STOP.load(Relaxed){return Err("Export cancelled".into())}
    let size=fs::metadata(&tmp).map_err(|x|x.to_string())?.len();
    if size>0&&(e.cap==0||size<=e.cap){
     let dst=mp4::new_path(parent,"Edit").map_err(|x|x.to_string())?;
     unsafe{windows::Win32::Storage::FileSystem::MoveFileW(&HSTRING::from(tmp.as_path()),&HSTRING::from(dst.as_path()))}.map_err(|x|x.to_string())?;
     return Ok(dst)
    }
    fs::remove_file(&tmp).map_err(|x|x.to_string())?;
    rate=(rate as f64*e.cap as f64/size.max(1) as f64*0.86) as u32;
    if rate<100000{break}
   }
   Err("Could not fit that limit. Raise MB or shorten the selection.".into())
 })();
 let _=fs::remove_file(&tmp); let _=fs::remove_dir(&dir);
 result
}
fn bytes(sample:&IMFSample,buf:&mut Vec<u8>)->windows::core::Result<()>{
 unsafe{
  let b=sample.ConvertToContiguousBuffer()?;
  if let Ok(two)=b.cast::<IMF2DBuffer>(){
   buf.resize(two.GetContiguousLength()? as usize,0);
   return two.ContiguousCopyTo(buf);
  }
  let mut ptr=std::ptr::null_mut();let mut len=0;
  b.Lock(&mut ptr,None,Some(&mut len))?;
  buf.clear();
  if len>0&&!ptr.is_null(){buf.extend_from_slice(std::slice::from_raw_parts(ptr,len as usize))}
  b.Unlock()
 }
}
// NV12 luma and interleaved UV share the same stride. Keep chroma pairs aligned.
fn crop(data:&[u8],stride:usize,rows:usize,e:&Edit,out:&mut [u8]){
 for plane in 0..2{
  let step=1+plane;
  let base=plane*stride*rows;
  let dest=plane*e.width*e.height;
  for row in 0..e.height/step{
   let y=e.y/step+((2*row+1)*e.h)/(2*e.height);
   let start=base+y*stride+e.x;
   let line=&data[start..start+e.w];
   let at=dest+row*e.width;
   let d=&mut out[at..at+e.width];
   if e.w==e.width{d.copy_from_slice(line);continue}
   for i in 0..e.width/step{
    let x=((2*i+1)*e.w)/(2*e.width)*step;
    d[i*step]=line[x];
    if step==2{d[i*2+1]=line[x+1]}
   }
  }
 }
}
fn gain(pcm:&mut[u8],channels:usize,hz:i64,t:i64,e:&Edit){
 for (i,v) in pcm.chunks_exact_mut(2).enumerate(){
  let position=t as f64/SECOND as f64+(i/channels) as f64/hz as f64;
  let remaining=(e.end-e.start) as f64/SECOND as f64-position;
  let mut level=e.volume;
  if e.fade_in>0.{level*=(position/e.fade_in).clamp(0.,1.)}
  if e.fade_out>0.{level*=(remaining/e.fade_out).clamp(0.,1.)}
  v.copy_from_slice(&((i16::from_le_bytes([v[0],v[1]]) as f64*level) as i16).to_le_bytes())
 }
}
#[allow(non_upper_case_globals)]
fn render(src:&Path,tmp:&Path,e:&Edit,bitrate:u32)->windows::core::Result<()>{
 unsafe{
 let bad=||windows::core::Error::from(MF_E_INVALIDMEDIATYPE);
 let mut attrs=None;MFCreateAttributes(&mut attrs,2)?;
 let attrs=attrs.unwrap();
 attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING,1)?;
 #[cfg(debug_assertions)] crate::log("reader");
 let r=MFCreateSourceReaderFromURL(&HSTRING::from(src),&attrs)?;
 let mut vid=None;let mut aud=None;
 for i in 0..{
  let Ok(t)=r.GetNativeMediaType(i,0)else{break};
  match t.GetGUID(&MF_MT_MAJOR_TYPE)?{
   MFMediaType_Video if vid.is_none()=>vid=Some((i,t)),
   MFMediaType_Audio if aud.is_none()&&e.volume>0.=>aud=Some(i),
   _=>r.SetStreamSelection(i,false)?
  }
 }
 let (vi,native)=vid.ok_or_else(bad)?;
 let dims=native.GetUINT64(&MF_MT_FRAME_SIZE)?;
 let (w,h)=((dims>>32) as usize,dims as u32 as usize);
 if w>8192||h>8192||w%2!=0||h%2!=0||e.x+e.w>w||e.y+e.h>h{return Err(bad())}
 let nv=MFCreateMediaType()?;
 nv.SetGUID(&MF_MT_MAJOR_TYPE,&MFMediaType_Video)?;
 nv.SetGUID(&MF_MT_SUBTYPE,&MFVideoFormat_NV12)?;
 nv.SetUINT64(&MF_MT_FRAME_SIZE,dims)?;
 #[cfg(debug_assertions)] crate::log("reader NV12");
 r.SetCurrentMediaType(vi,None,&nv)?;
 #[cfg(debug_assertions)] crate::log("writer");
 let writer=MFCreateSinkWriterFromURL(&HSTRING::from(tmp),None,None)?;
 let output=MFCreateMediaType()?;
 let (dw,dh)=(e.width as u32,e.height as u32);
 mp4::set_video_attributes(&output,dw,dh,e.fps)?;
 output.SetGUID(&MF_MT_SUBTYPE,&MFVideoFormat_H264)?;
 output.SetUINT32(&MF_MT_AVG_BITRATE,bitrate)?;
 output.SetUINT32(&MF_MT_MPEG2_PROFILE,eAVEncH264VProfile_High.0 as u32)?;
 #[cfg(debug_assertions)] crate::log("add H264");
 let vo=writer.AddStream(&output)?;
 let raw=MFCreateMediaType()?;
 mp4::set_video_attributes(&raw,dw,dh,e.fps)?;
 raw.SetGUID(&MF_MT_SUBTYPE,&MFVideoFormat_NV12)?;
 #[cfg(debug_assertions)] crate::log("set H264 input");
 writer.SetInputMediaType(vo,&raw,None)?;
 let mut audio=None;
 #[cfg(debug_assertions)] crate::log("audio");
 if let Some(ai)=aud{
  let pcm=MFCreateMediaType()?;
  pcm.SetGUID(&MF_MT_MAJOR_TYPE,&MFMediaType_Audio)?;
  pcm.SetGUID(&MF_MT_SUBTYPE,&MFAudioFormat_PCM)?;
  pcm.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE,16)?;
  r.SetCurrentMediaType(ai,None,&pcm)?;
  let pcm=r.GetCurrentMediaType(ai)?;
  let aac=MFCreateMediaType()?;
  aac.SetGUID(&MF_MT_MAJOR_TYPE,&MFMediaType_Audio)?;
  aac.SetGUID(&MF_MT_SUBTYPE,&MFAudioFormat_AAC)?;
  aac.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE,16)?;
  aac.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND,16000)?;
  let hz=pcm.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
  let channels=pcm.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?;
  if hz==0||!(1..=2).contains(&channels){return Err(bad())}
  aac.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS,channels)?;
  aac.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND,hz)?;
  let ao=writer.AddStream(&aac)?;
  writer.SetInputMediaType(ao,&pcm,None)?;
  audio=Some((ao,hz as i64,channels as usize));
 }
 if e.start>SECOND{
  let mut seek=std::mem::ManuallyDrop::new(windows::Win32::System::Com::StructuredStorage::PROPVARIANT::default());
  (*seek.Anonymous.Anonymous).vt=windows::Win32::System::Variant::VT_I8;
  (*seek.Anonymous.Anonymous).Anonymous.hVal=e.start;
  let _=r.SetCurrentPosition(&windows::core::GUID::default(),&*seek);
 }
 #[cfg(debug_assertions)] crate::log("begin");
 writer.BeginWriting()?;
 #[cfg(debug_assertions)] crate::log("reading");
 let mut next=0;
 let mut emitted=false;
 let frame=SECOND/e.fps as i64;
 let mut picture=vec![0u8;e.width*e.height*3/2];
 let mut buf=Vec::new();
 let mut vd=false;let mut ad=audio.is_none();
 while !vd||!ad{
  if STOP.load(Relaxed){return Err(bad())}
  let(mut stream,mut flags,mut t,mut sample)=(0,0,0,None);
  r.ReadSample(MF_SOURCE_READER_ALL_STREAMS.0 as u32,0,Some(&mut stream),Some(&mut flags),Some(&mut t),Some(&mut sample))?;
  if flags&MF_SOURCE_READERF_ERROR.0 as u32!=0{return Err(bad())}
  if t>=e.end||flags&MF_SOURCE_READERF_ENDOFSTREAM.0 as u32!=0{
   if stream==vi{vd=true}else{ad=true}
   if !vd||!ad{r.SetStreamSelection(stream,false)?}
   continue
  }
  let Some(sample)=sample else{continue};
  if stream==vi{
   if t<e.start||t-e.start+frame/4<next{continue}
   bytes(&sample,&mut buf)?;
   let (stride,rows)=[(w,h),(w,h.next_multiple_of(16)),(w.next_multiple_of(16),h.next_multiple_of(16)),(w.next_multiple_of(64),h.next_multiple_of(16)),(w.next_multiple_of(64),h),(w.next_multiple_of(32),h.next_multiple_of(32)),(w.next_multiple_of(128),h.next_multiple_of(32))].into_iter().find(|(a,b)|a*b*3/2==buf.len()).ok_or_else(||{crate::log(&format!("Unexpected decoded size {} for {w}x{h}",buf.len()));bad()})?;
   if !emitted{crate::log(&format!("Source {w}x{h} layout {stride}x{rows}"));}
   crop(&buf,stride,rows,e,&mut picture);
   let pts=if emitted{t-e.start}else{0};
   writer.WriteSample(vo,&mp4::sample(pts,frame.min(e.end-e.start-pts),false,&picture)?)?;
   emitted=true;next=(next+frame).max(pts);
   PROGRESS.store((pts*100/(e.end-e.start)).min(99) as u32,Relaxed);
  }else if let Some((ao,hz,ch))=audio{
   bytes(&sample,&mut buf)?;
   let frames=buf.len()/(2*ch);
   let first=(((e.start-t).max(0)*hz+SECOND-1)/SECOND) as usize;
   let last=frames.min(((e.end-t)*hz/SECOND) as usize);
   if first>=last{continue}
   let pts=(t+first as i64*SECOND/hz-e.start).max(0);
   let part=&mut buf[first*ch*2..last*ch*2];
   gain(part,ch,hz,pts,e);
   writer.WriteSample(ao,&mp4::sample(pts,(last-first) as i64*SECOND/hz,false,part)?)?;
  }
 }
 if !emitted{crate::log("No frames emitted");return Err(bad())}
 #[cfg(debug_assertions)] crate::log("finish");
 writer.Finalize()
 }
}
#[test]
fn liquid_edit(){
 let e=Edit::parse(&json!({"start":1,"end":5,"x":2,"y":2,"w":64,"h":64,"width":64,"height":64,"fps":30,"volume":50,"fadeIn":1,"fadeOut":1,"mb":1,"mbps":8})).unwrap();
 assert_eq!(e.bitrate().unwrap(),1712000);
 let mut b=vec![0;66*66*3/2];b[134]=173;b[66*66+68]=150;
 let mut out=vec![0;64*64*3/2];crop(&b,66,66,&e,&mut out);
 assert_eq!((out[0],out[4096]),(173,150));
 let mut pcm=1000i16.to_le_bytes();gain(&mut pcm,1,48000,SECOND/2,&e);assert_eq!(i16::from_le_bytes(pcm),250);
}

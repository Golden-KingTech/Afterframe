use crate::drive::Place;
use std::collections::VecDeque;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// All times are in 100 ns units on the Windows performance counter clock.
pub const SECOND: i64 = 10_000_000;

#[derive(Clone)]
pub struct Packet {
    pub pts: i64,
    pub key: bool,
    pub data: Arc<[u8]>,
}

/// What the PC plays, and the microphone if it is kept apart. Both cover the same time.
use crate::pack::Packed;
type PackedSound = (Packed, Option<Packed>);
pub type Sound = (Packet, Option<Packet>);

/// A frame of the replay.
#[derive(Clone)]
pub struct Frame {
    pub pts: i64,
    pub key: bool,
    data: Data,
}

#[derive(Clone)]
enum Data {
    Memory(Arc<[u8]>),
    Drive(Place),
}

impl Frame {
    pub fn load(&self) -> std::io::Result<Packet> {
        let data = match &self.data {
            Data::Memory(d) => d.clone(),
            Data::Drive(place) => place.read()?,
        };
        Ok(Packet { pts: self.pts, key: self.key, data })
    }
}

#[derive(Debug, PartialEq)]
pub struct VideoFormat {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
    pub hevc: bool,
    /// SPS and PPS (and VPS for HEVC), which the MP4 file needs up front.
    pub header: Vec<u8>,
}

pub enum Event {
    /// The second one tells whether the microphone is kept apart.
    Format(Arc<VideoFormat>, bool),
    Video(Packet),
    Audio(Sound),
}

#[derive(Default)]
pub struct Buffer {
    keep: i64,
    format: Option<Arc<VideoFormat>>,
    video: VecDeque<Frame>,
    audio: VecDeque<PackedSound>,
    pub resident: usize,
    pub disk_failed: bool,
    /// Whether the microphone is kept apart.
    apart: bool,
    recorder: Option<Sender<Event>>,
    timed: Option<i64>,
    started: Option<i64>,
    resumed: bool,
}

pub type Shared = Arc<Mutex<Buffer>>;

pub struct Snapshot {
    pub format: Arc<VideoFormat>,
    pub video: Vec<Frame>,
    pub audio: Vec<PackedSound>,
    pub apart: bool,
}

impl Buffer {
    pub fn new(seconds: u32, apart: bool) -> Self {
        Buffer { keep: seconds as i64 * SECOND, apart, ..Default::default() }
    }

    pub fn resize(&mut self, seconds:u32) {
        self.keep=i64::from(seconds)*SECOND;
        self.evict();
    }

    pub fn available(&self)->i64 {
        match (self.video.front(), self.video.back(), &self.format) {
            (Some(first),Some(last),Some(f)) => (last.pts-first.pts+SECOND/i64::from(f.fps.max(1))).clamp(0,self.keep),
            _=>0
        }
    }

    pub fn remaining(&self)->Option<i64> {
        self.timed.map(|limit| if self.recorder.is_none(){0}else{
            let elapsed=self.started.zip(self.video.back()).map_or(0,|(start,last)|last.pts-start);
            (limit-elapsed).max(1)
        })
    }

    /// A short capture restart can reuse encoded frames with identical headers.

    pub fn set_format(&mut self, format: VideoFormat) {
        if self.format.as_deref()==Some(&format) {
            self.resumed=true;
            return;
        }
        if !self.video.is_empty(){crate::log("Replay buffer reset: encoder format changed");}
        self.resumed=false;
        let format = Arc::new(format);
        self.video.clear(); self.resident = 0;
        self.send(|| Event::Format(format.clone(), self.apart));
        self.format = Some(format);
    }

    pub fn push_video(&mut self, p: Packet) {
        if self.resumed {
            self.resumed=false;
            if self.video.back().is_some_and(|v|p.pts<=v.pts||p.pts-v.pts>2*SECOND) {
                self.video.clear(); self.resident = 0;
                crate::log("Replay buffer reset: capture clock discontinuity");
            }
        }
        if self.timed.is_some() && self.started.is_none() && p.key {self.started=Some(p.pts)}
        if self.started.zip(self.timed).is_some_and(|(start,limit)|p.pts-start>=limit) {
            self.recorder=None;
        }
        self.send(|| Event::Video(p.clone()));
        let key=p.key;
        self.resident += p.data.len();
        self.video.push_back(Frame { pts: p.pts, key, data: Data::Memory(p.data) });
        if !key {
            return;
        }
        self.evict();
    }

    fn evict(&mut self) {
        let Some(last)=self.video.back() else{return};
        let oldest_wanted=last.pts-self.keep;
        // Playback must start on a keyframe, so drop only whole groups of frames.
        while let Some(next) = self.video.iter().skip(1).position(|p| p.key) {
            if self.video[next + 1].pts > oldest_wanted && !(self.disk_failed && self.resident > 64 * 1024 * 1024) {
                break;
            }
            for frame in self.video.drain(..=next) {
                if let Data::Memory(d) = frame.data { self.resident -= d.len(); }
            }
        }
    }

    /// The newest frames, which are not on the drive yet.
    pub fn in_memory(&self) -> Vec<Packet> {
        let new = self.video.iter().rev().map_while(|f| match &f.data {
            Data::Memory(d) => Some(Packet { pts: f.pts, key: f.key, data: d.clone() }),
            Data::Drive(_) => None,
        });
        let mut list: Vec<_> = new.collect();
        list.reverse();
        list
    }

    /// Lets go of the memory of frames that are on the drive now.
    pub fn moved(&mut self, places: Vec<(i64, Place)>) {
        let mut places = places.into_iter().rev().peekable();
        for f in self.video.iter_mut().rev() {
            // Newer frames came in meanwhile, and some of the written ones may be gone already.
            while places.next_if(|p| p.0 > f.pts).is_some() {}
            match places.peek() {
                None => break,
                Some(p) if p.0 == f.pts => {
                    if let Data::Memory(d) = &f.data { self.resident -= d.len(); }
                    f.data = Data::Drive(places.next().unwrap().1);
                }
                Some(_) => {}
            }
        }
    }

    pub fn push_audio(&mut self, s: Sound) {
        if self.timed.is_none() || self.started.zip(self.timed).is_some_and(|(start,limit)|s.0.pts<start+limit) {
            self.send(|| Event::Audio(s.clone()));
        }
        let oldest_wanted = self.video.front().map_or(s.0.pts - self.keep, |v| v.pts).max(s.0.pts - self.keep - 3 * SECOND) - SECOND;
        self.audio.push_back((Packed::new(&s.0), s.1.as_ref().map(Packed::new)));
        while self.audio.front().is_some_and(|a| a.0.pts < oldest_wanted) {
            self.audio.pop_front();
        }
    }

    pub fn snapshot(&self) -> Option<Snapshot> {
        if self.video.is_empty() {
            return None;
        }
        let cutoff=self.video.back()?.pts-self.keep+SECOND/i64::from(self.format.as_ref()?.fps.max(1));
        let first=self.video.iter().rposition(|v|v.key&&v.pts<=cutoff).unwrap_or(0);
        let pts=self.video[first].pts;
        Some(Snapshot {
            format: self.format.clone()?,
            video: self.video.iter().skip(first).cloned().collect(),
            audio: self.audio.iter().skip_while(|a|a.0.pts<pts-SECOND).cloned().collect(),
            apart: self.apart,
        })
    }

    pub fn start_recording(&mut self, sender: Sender<Event>) {
        self.start_for(sender,None);
    }
    pub fn start_for(&mut self,sender:Sender<Event>,seconds:Option<u32>){
        self.started=None;
        self.timed=seconds.map(|n|i64::from(n)*SECOND);
        self.recorder = Some(sender);
        if let Some(f) = self.format.clone() {
            self.send(|| Event::Format(f, self.apart));
        }
    }

    /// Dropping the sender tells the recording thread to finish its file.
    pub fn stop_recording(&mut self) {
        self.recorder = None;
        self.timed=None;self.started=None;
    }

    fn send(&self, event: impl FnOnce() -> Event) {
        if let Some(r) = &self.recorder {
            // Fails only when the recording thread died, and that thread reports its own error.
            let _ = r.send(event());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(pts: i64, key: bool) -> Packet {
        Packet { pts, key, data: Arc::from([0u8].as_slice()) }
    }

    #[test]
    fn keeps_requested_length_and_starts_on_keyframe() {
        let mut b = Buffer::new(5, false);
        b.set_format(VideoFormat { width: 2, height: 2, fps: 10, bitrate: 1, hevc: false, header: vec![] });
        for i in 0..200 {
            b.push_video(packet(i * SECOND / 10, i % 10 == 0));
            b.push_audio((packet(i * SECOND / 10, false), None));
            let s = b.snapshot().unwrap();
            assert!(s.video[0].key);
            let length = s.video.last().unwrap().pts - s.video[0].pts;
            assert!(length <= 6 * SECOND);
            assert!(i < 50 || length + SECOND/10 >= 5 * SECOND);
            assert!(s.audio[0].0.pts <= s.video[0].pts, "audio must cover the whole clip");
        }
        assert!(b.audio.len() <= 75);
    }

    #[test]
    fn format_change_drops_old_video() {
        let mut b = Buffer::new(5, false);
        let f = |w| VideoFormat { width: w, height: 2, fps: 10, bitrate: 1, hevc: false, header: vec![] };
        b.set_format(f(2));
        b.push_video(packet(0, true));
        b.set_format(f(4));
        assert!(b.snapshot().is_none());
    }
}

#[cfg(test)]
mod duration_tests {
    use super::*;
    fn format()->VideoFormat{
        VideoFormat{width:160,height:96,fps:10,bitrate:200000,hevc:false,header:vec![]}
    }
    fn frame(i:i64)->Packet{
        Packet{pts:i*SECOND/10,key:i%10==0,data:Arc::from([0u8].as_slice())}
    }
    #[test]
    fn liquid_resize_preserves_history(){
        let mut b=Buffer::new(60,false);
        b.set_format(format());
        for i in 0..600{b.push_video(frame(i));}
        b.resize(900);
        b.set_format(format());
        for i in 600..620{b.push_video(frame(i));}
        assert_eq!(b.available(),62*SECOND);
        b.resize(60);
        assert_eq!(b.snapshot().unwrap().video.len(),600);
        b.set_format(format());
        b.push_video(frame(800));
        assert_eq!(b.available(),SECOND/10);
    }
    #[test]
    fn liquid_record_next(){
        for seconds in [60,180,300,900]{
            let mut b=Buffer::new(60,false);
            b.set_format(format());
            let (tx,rx)=std::sync::mpsc::channel();
            b.start_for(tx,Some(seconds));
            for i in 0..=seconds as i64*10+20{b.push_video(frame(i));}
            assert_eq!(b.remaining(),Some(0));
            assert_eq!(rx.try_iter().filter(|ev|matches!(ev,Event::Video(_))).count(),seconds as usize*10);
        }
    }
    #[test]
    fn liquid_mux_minutes(){
        use windows::Win32::Media::MediaFoundation::*;
        use windows::core::HSTRING;
        let Ok(input)=std::env::var("AF_FRAME")else{return};
        crate::start_com();
        unsafe{MFStartup(MF_VERSION,MFSTARTUP_FULL).unwrap()}
        let data:Arc<[u8]>=std::fs::read(input).unwrap().into();
        let folder=std::env::temp_dir().join(format!("af-duration-{}",std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        for seconds in [60,180,300,900]{
            let mut b=Buffer::new(seconds,false);
            let header=crate::video::parameter_sets(&data,false);
            assert!(!header.is_empty());
            b.set_format(VideoFormat{header,..format()});
            for i in 0..(seconds as i64+5)*10{
                b.push_video(Packet{data:data.clone(),key:true,..frame(i)});
            }
            let mut snap=b.snapshot().unwrap();
            let first=snap.video[0].pts;
            snap.audio.push((Packed::new(&Packet{pts:first,key:false,data:vec![0u8;19200].into()}),None));
            let file=crate::mp4::save_replay(&folder,&format!("Replay{seconds}"),snap).unwrap();
            let ticks=unsafe{
                let reader=MFCreateSourceReaderFromURL(&HSTRING::from(file.as_path()),None).unwrap();
                let dur=reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32,&MF_PD_DURATION).unwrap();
                dur.Anonymous.Anonymous.Anonymous.uhVal as i64
            };
            println!("Saved replay target {seconds}s measured {ticks} ticks");
            assert!((ticks-i64::from(seconds)*SECOND).abs()<SECOND/5);
            std::fs::remove_file(file).unwrap();
        }
        std::fs::remove_dir(folder).unwrap();
        unsafe{MFShutdown().unwrap()}
    }
}

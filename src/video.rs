use crate::buffer::{SECOND, Shared, VideoFormat};
use crate::config::Config;
use crate::duplicate::{Duplicate, Next};
use crate::encoder::{Encoder, Settings};
use crate::{now, screens};
use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::Foundation::TimeSpan;
use windows::Graphics::Capture::*;
use windows::Graphics::SizeInt32;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::Direct3D11::*;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CMONITORS};
use windows::core::{Interface, Result, factory};

pub fn run(shared: &Shared, config: &Config, stop: &AtomicBool, report: impl Fn(&str)) {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
    let mut last_error = String::new();
    while !stop.load(Ordering::Relaxed) {
        // Ends normally when the display changes, then starts again with the new size.
        if let Err(e) = session(shared, config, stop) {
            let text = format!("{} ({:#010x})", e.message(), e.code().0);
            if text != last_error {
                report(&text);
                last_error = text;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}

/// Changes when another monitor should be recorded. Cheap enough to ask every second.
fn screens_now(config: &Config) -> (HMONITOR, i32) {
    // Only a chosen monitor can come back when one is plugged in.
    let count = if config.monitor.is_empty() { 0 } else { unsafe { GetSystemMetrics(SM_CMONITORS) } };
    (screens::main(), count)
}

fn session(shared: &Shared, config: &Config, stop: &AtomicBool) -> Result<()> {
    unsafe {
        let (device, context) = create_device()?;
        let screens_before = screens_now(config);
        let (monitor, screen) = screens::find(&config.monitor);
        let mut source = Source::new(&device, &context, monitor, config)?;
        let (screen_width, screen_height) = source.size();
        // H.264 needs even sizes.
        let (width, height) =
            config.video_size.unwrap_or((screen_width & !1, screen_height & !1));
        let (fps, bitrate) = (config.fps, config.bitrate_mbps * 1_000_000);

        let mut converter = Converter::new(&device, &context, screen_width, screen_height, width, height, config.stretch)?;
        let mut encoder = Encoder::new(&device, Settings { width, height, fps, bitrate, hevc: config.hevc })?;
        let (encoder_hevc, bitrate) = (encoder.hevc, encoder.bitrate);

        let timer = Timer::new()?;
        let start = now();
        let mut frame = 0i64;
        let mut have_format = false;
        // Stays set while the encoder is too busy to take it.
        let mut is_new = false;
        let (mut new, mut late, mut refused) = (0, 0, 0);
        let _ = SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS);
        let mut help = Help::default();

        while !stop.load(Ordering::Relaxed) {
            // If the PC fell behind, skip to the current frame instead of rushing through old ones.
            let next = (frame + 1).max((now() - start) * fps as i64 / SECOND);
            late += next - frame - 1;
            help.lost += next - frame - 1;
            help.frames += next - frame;
            let minute = next / (60 * fps as i64) > frame / (60 * fps as i64);
            frame = next;
            if minute {
                // Tells where a choppy video comes from: few new pictures in a moving game mean that the game itself was slow.
                log_aside(format!(
                    "Last minute at {fps} FPS on a {screen} Hz screen: {} new pictures a second, {late} frames skipped because Afterframe ran late, {refused} because the encoder was busy",
                    new / 60
                ));
                (new, late, refused) = (0, 0, 0);
            }
            let pts = start + frame * SECOND / fps as i64;
            timer.wait_until(pts)?;

            match source.next(&mut converter)? {
                Next::New => {
                    new += 1;
                    is_new = true;
                }
                Next::Same => {}
                Next::Changed => return Ok(()),
            }

            encoder.poll(|p| {
                let mut buffer = shared.lock().unwrap();
                if !have_format {
                    let header = parameter_sets(&p.data, encoder_hevc);
                    if !p.key || header.is_empty() {
                        return;
                    }
                    buffer.set_format(VideoFormat { width, height, fps, bitrate, hevc: encoder_hevc, header });
                    have_format = true;
                }
                buffer.push_video(p);
                crate::events::FRAMES.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
            })?;

            // A still screen is encoded again, so the video keeps a constant frame rate for editors.
            if converter.input.is_some() {
                // Windows hands over a picture taken right after the previous one was collected.
                let taken = encoder.encode(&converter, is_new, pts - SECOND / fps as i64)?;
                is_new &= !taken;
                refused += !taken as i64;
                help.lost += !taken as i64;
            }
            if encoder.is_chip() && help.is_needed(fps) {
                let _ = SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
                log_aside("The PC is too busy to record every frame, so Afterframe now runs before other programs.".into());
            }

            if frame % fps as i64 == 0 {
                device.GetDeviceRemovedReason()?;
                if screens_now(config) != screens_before {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}

/// Logs without waiting for the disk: on a USB hard disk one line stopped the video for a quarter of a second.
fn log_aside(text: String) {
    std::thread::spawn(move || crate::log(&text));
}

/// Decides when Afterframe must run before other programs. On a full CPU the driver feeds the video chip too late
/// without it. But it took 3% of the FPS in VALORANT and 10% of the slowest ones, so only when frames get lost.
#[derive(Default)]
struct Help {
    frames: i64,
    lost: i64,
    given: bool,
}

impl Help {
    /// True once, after 5 seconds in which one frame in ten was lost.
    fn is_needed(&mut self, fps: u32) -> bool {
        if self.given || self.frames < 5 * fps as i64 {
            return false;
        }
        self.given = self.lost * 10 >= self.frames;
        (self.frames, self.lost) = (0, 0);
        self.given
    }
}

/// Where the pictures of the screen come from.
enum Source {
    Newer(Newer),
    Older(Duplicate),
}

impl Source {
    fn new(device: &ID3D11Device, context: &ID3D11DeviceContext, monitor: HMONITOR, config: &Config) -> Result<Self> {
        let newer = Newer::new(device, monitor, config);
        // The newer way costs a little less and knows every screen, so the older one is only for a border that can't
        // be hidden, or when Windows refuses.
        if !newer.as_ref().is_ok_and(|n| n.no_border) {
            match Duplicate::new(device, context, monitor, config.mouse) {
                Ok(d) => return Ok(Source::Older(d)),
                Err(e) => log_aside(format!("Older screen capture: {}", e.message())),
            }
        }
        let newer = newer?;
        newer.capture.StartCapture()?;
        Ok(Source::Newer(newer))
    }

    fn size(&self) -> (u32, u32) {
        match self {
            Source::Newer(n) => (n.size.Width as u32, n.size.Height as u32),
            Source::Older(o) => (o.width, o.height),
        }
    }

    /// Hands the newest picture to the converter.
    fn next(&mut self, converter: &mut Converter) -> Result<Next> {
        match self {
            Source::Newer(n) => n.next(converter),
            Source::Older(o) => {
                let next = o.next()?;
                if let Next::New = next {
                    converter.set_input(&o.picture)?;
                }
                Ok(next)
            }
        }
    }
}

struct Newer {
    pool: Direct3D11CaptureFramePool,
    capture: GraphicsCaptureSession,
    size: SizeInt32,
    no_border: bool,
    /// Kept until the next one arrives. It fills one of the two buffers, so Windows copies the screen
    /// once per video frame instead of twice, which leaves more of the GPU to the game.
    picture: Option<Direct3D11CaptureFrame>,
}

impl Newer {
    fn new(device: &ID3D11Device, monitor: HMONITOR, config: &Config) -> Result<Self> {
        unsafe {
            let item: GraphicsCaptureItem =
                factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForMonitor(monitor)?;
            let size = item.Size()?;
            let winrt: IDirect3DDevice =
                CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &winrt,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                2,
                size,
            )?;
            let capture = pool.CreateCaptureSession(&item)?;
            // Hides the yellow border. Windows 10 does not have this switch.
            let no_border = capture.SetIsBorderRequired(false).is_ok();
            // Windows waits 16.7 ms between pictures unless asked, rounded up to a whole refresh of the screen: at
            // 144 Hz that is 48 a second. Half a frame never skips one, and costs nothing, because only one buffer
            // is free per video frame. Older versions can't be asked.
            let _ = capture.SetMinUpdateInterval(TimeSpan { duration: SECOND / config.fps as i64 / 2 });
            if !config.mouse {
                capture.SetIsCursorCaptureEnabled(false)?;
            }
            Ok(Newer { pool, capture, size, no_border, picture: None })
        }
    }

    fn next(&mut self, converter: &mut Converter) -> Result<Next> {
        let mut next = Next::Same;
        for _ in 0..3 {
            let Ok(f) = self.pool.TryGetNextFrame() else { break };
            if f.ContentSize()? != self.size {
                return Ok(Next::Changed);
            }
            let access: IDirect3DDxgiInterfaceAccess = f.Surface()?.cast()?;
            converter.set_input(&unsafe { access.GetInterface::<ID3D11Texture2D>()? })?;
            if let Some(old) = self.picture.replace(f) {
                old.Close()?;
            }
            next = Next::New;
        }
        Ok(next)
    }
}

impl Drop for Newer {
    fn drop(&mut self) {
        let _ = self.capture.Close();
        let _ = self.pool.Close();
    }
}

pub fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    unsafe {
        let (mut device, mut context) = (None, None);
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            // The driver's helper thread costs more CPU than this little work is worth.
            D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS
                | D3D11_CREATE_DEVICE_BGRA_SUPPORT
                | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let (device, context) = (device.unwrap(), context.unwrap());
        // The encoder uses the device from its own threads.
        let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        // The GPU priority stays normal: raising it cost the game FPS and saved no video frames.
        Ok((device, context))
    }
}

/// Scales the BGRA screen to the video size and makes the NV12 the encoder wants, on the GPU.
pub struct Converter {
    context: ID3D11VideoContext1,
    device: ID3D11VideoDevice,
    list: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    input: Option<ID3D11VideoProcessorInputView>,
    /// Windows reuses a few textures, so their views are made once and kept.
    inputs: Vec<(ID3D11Texture2D, ID3D11VideoProcessorInputView)>,
    outputs: RefCell<Vec<(ID3D11Texture2D, u32, ID3D11VideoProcessorOutputView)>>,
}

/// More textures than Windows should ever rotate through. Past this the old views are let go.
const MAX_VIEWS: usize = 16;

impl Converter {
    fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        screen_width: u32,
        screen_height: u32,
        width: u32,
        height: u32,
        stretch: bool,
    ) -> Result<Self> {
        unsafe {
            let video: ID3D11VideoDevice = device.cast()?;
            let context: ID3D11VideoContext1 = context.cast()?;
            let rate = DXGI_RATIONAL { Numerator: 60, Denominator: 1 };
            let list = video.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: rate,
                InputWidth: screen_width,
                InputHeight: screen_height,
                OutputFrameRate: rate,
                OutputWidth: width,
                OutputHeight: height,
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
            })?;
            let processor = video.CreateVideoProcessor(&list, 0)?;
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            // The whole screen is scaled to fill the whole video, unless told where to go.
            if !stretch {
                let area = fit(screen_width, screen_height, width, height);
                context.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&area));
                let black = D3D11_VIDEO_COLOR {
                    Anonymous: D3D11_VIDEO_COLOR_0 { RGBA: D3D11_VIDEO_COLOR_RGBA { R: 0.0, G: 0.0, B: 0.0, A: 1.0 } },
                };
                context.VideoProcessorSetOutputBackgroundColor(&processor, false, &black);
            }
            context.VideoProcessorSetStreamColorSpace1(&processor, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            context.VideoProcessorSetOutputColorSpace1(&processor, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
            Ok(Converter { context, device: video, list, processor, input: None, inputs: Vec::new(), outputs: RefCell::default() })
        }
    }

    fn set_input(&mut self, texture: &ID3D11Texture2D) -> Result<()> {
        if let Some((_, view)) = self.inputs.iter().find(|(t, _)| t == texture) {
            self.input = Some(view.clone());
            return Ok(());
        }
        let desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        let mut view = None;
        unsafe { self.device.CreateVideoProcessorInputView(texture, &self.list, &desc, Some(&mut view))? };
        if self.inputs.len() == MAX_VIEWS {
            self.inputs.clear();
        }
        self.inputs.extend(view.clone().map(|v| (texture.clone(), v)));
        self.input = view;
        Ok(())
    }

    fn output(&self, texture: &ID3D11Texture2D, slice: u32) -> Result<ID3D11VideoProcessorOutputView> {
        let mut outputs = self.outputs.borrow_mut();
        if let Some((.., view)) = outputs.iter().find(|(t, s, _)| t == texture && *s == slice) {
            return Ok(view.clone());
        }
        unsafe {
            let mut desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            if slice > 0 {
                desc.ViewDimension = D3D11_VPOV_DIMENSION_TEXTURE2DARRAY;
                desc.Anonymous.Texture2DArray =
                    D3D11_TEX2D_ARRAY_VPOV { MipSlice: 0, FirstArraySlice: slice, ArraySize: 1 };
            }
            let mut output = None;
            self.device.CreateVideoProcessorOutputView(texture, &self.list, &desc, Some(&mut output))?;
            let output = output.unwrap();
            if outputs.len() == MAX_VIEWS {
                outputs.clear();
            }
            outputs.push((texture.clone(), slice, output.clone()));
            Ok(output)
        }
    }

    pub fn convert(&self, texture: &ID3D11Texture2D, slice: u32) -> Result<()> {
        let output = self.output(texture, slice)?;
        unsafe {
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: ManuallyDrop::new(self.input.clone()),
                ..Default::default()
            };
            let result =
                self.context.VideoProcessorBlt(&self.processor, &output, 0, std::slice::from_ref(&stream));
            ManuallyDrop::drop(&mut stream.pInputSurface);
            result
        }
    }
}

/// The largest centred area with the screen's shape. Even numbers, because colour is stored in 2x2 blocks.
fn fit(screen_width: u32, screen_height: u32, width: u32, height: u32) -> RECT {
    let w = (height * screen_width / screen_height).min(width) & !1;
    let h = (width * screen_height / screen_width).min(height) & !1;
    let (left, top) = (((width - w) / 2 & !1) as i32, ((height - h) / 2 & !1) as i32);
    RECT { left, top, right: left + w as i32, bottom: top + h as i32 }
}

/// Copies the SPS and PPS units (and the VPS of HEVC) out of a frame.
pub(crate) fn parameter_sets(data: &[u8], hevc: bool) -> Vec<u8> {
    let starts: Vec<usize> = (0..data.len().saturating_sub(3)).filter(|&i| data[i..i + 3] == [0, 0, 1]).collect();
    let mut header = Vec::new();
    for (n, &start) in starts.iter().enumerate() {
        let first = data[start + 3];
        if if hevc { matches!(first >> 1 & 63, 32..=34) } else { matches!(first & 31, 7 | 8) } {
            let mut end = starts.get(n + 1).copied().unwrap_or(data.len());
            // The next start code may be the 4-byte form.
            while end > start + 4 && data[end - 1] == 0 {
                end -= 1;
            }
            header.push(0);
            header.extend_from_slice(&data[start..end]);
        }
    }
    header
}

/// Precise timer that does not raise the timer speed of the whole PC.
struct Timer(HANDLE);

impl Timer {
    fn new() -> Result<Self> {
        let access = TIMER_ALL_ACCESS.0;
        unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, access).map(Timer) }
    }

    fn wait_until(&self, time: i64) -> Result<()> {
        let left = time - now();
        if left > 0 {
            unsafe {
                SetWaitableTimer(self.0, &-left, 0, None, None, false)?;
                WaitForSingleObject(self.0, 1000);
            }
        }
        Ok(())
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFShutdown, MFStartup};
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    /// Closing an encoder that was still working crashed the app. Needs a graphics card, so run it with
    /// `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn encoder_can_be_closed_while_busy() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            for round in 0..60 {
                MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
                {
                    let (device, context) = create_device().unwrap();
                    let mut converter = Converter::new(&device, &context, 1280, 720, 1920, 1080, true).unwrap();
                    let desc = D3D11_TEXTURE2D_DESC {
                        Width: 1280,
                        Height: 720,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                        ..Default::default()
                    };
                    let mut texture = None;
                    device.CreateTexture2D(&desc, None, Some(&mut texture)).unwrap();
                    converter.set_input(&texture.unwrap()).unwrap();
                    let settings = Settings { width: 1920, height: 1080, fps: 60, bitrate: 20_000_000, hevc: round % 2 == 1 };
                    let mut encoder = Encoder::new(&device, settings).unwrap();
                    for i in 0..40 {
                        encoder.poll(|_| {}).unwrap();
                        encoder.encode(&converter, i % 3 != 2, i * SECOND / 60).unwrap();
                        // A different moment to close at every round.
                        std::thread::sleep(Duration::from_micros(500 + round * 37));
                    }
                }
                MFShutdown().unwrap();
            }
        }
    }

    /// Calm menus must not let the match after them go over the chosen bit rate. Needs a graphics card.
    #[test]
    #[ignore]
    fn busy_scenes_stay_at_the_bit_rate() {
        const SIZE: (u32, u32) = (2560, 1440);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            for hevc in [false, true] {
                let (device, context) = create_device().unwrap();
                let mut converter = Converter::new(&device, &context, SIZE.0, SIZE.1, SIZE.0, SIZE.1, true).unwrap();
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: SIZE.0,
                    Height: SIZE.1,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                    ..Default::default()
                };
                let mut texture = None;
                device.CreateTexture2D(&desc, None, Some(&mut texture)).unwrap();
                let texture = texture.unwrap();
                converter.set_input(&texture).unwrap();
                // Noise that starts at another place in every busy frame, so nothing can be reused.
                let mut seed = 1u32;
                let noise: Vec<u32> = (0..SIZE.0 * (SIZE.1 + 64))
                    .map(|_| {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        0xFF606060 + (seed >> 27) * 0x010101
                    })
                    .collect();
                let mut encoder = Encoder::new(&device, Settings { width: SIZE.0, height: SIZE.1, fps: 60, bitrate: 28_000_000, hevc }).unwrap();
                let wanted = encoder.bitrate as f64 / 1e6;
                let (calm, busy) = (40, 15);
                let mut seconds = vec![0; calm + busy + 1];
                for i in 0..(calm + busy) as i64 * 60 {
                    if i >= calm as i64 * 60 {
                        let from = &noise[(i * 7919 % (SIZE.0 as i64 * 64)) as usize..];
                        context.UpdateSubresource(&texture, 0, None, from.as_ptr() as _, SIZE.0 * 4, 0);
                    }
                    loop {
                        encoder.poll(|p| seconds[(p.pts / SECOND) as usize] += p.data.len() * 8).unwrap();
                        if encoder.encode(&converter, true, i * SECOND / 60).unwrap() {
                            break;
                        }
                        std::thread::sleep(Duration::from_micros(500));
                    }
                }
                let rates: Vec<_> = seconds.iter().map(|b| (*b as f64 / 1e6).round()).collect();
                println!("hevc {hevc}, wanted {wanted} Mbps, each second: {:?}", &rates[calm - 2..]);
                let average = seconds[calm..calm + busy - 1].iter().sum::<usize>() as f64 / 1e6 / (busy - 1) as f64;
                println!("average {average:.1}");
                assert!(average < wanted * 1.1, "{average} instead of {wanted} Mbps");
            }
        }
    }

    #[test]
    fn runs_before_others_only_when_frames_get_lost() {
        let mut help = Help::default();
        let mut five_seconds = |lost| {
            help.frames += 300;
            help.lost += lost;
            help.is_needed(60)
        };
        assert!(!five_seconds(0));
        assert!(!five_seconds(29), "a short hiccup is not enough");
        assert!(!five_seconds(29), "every 5 seconds count alone");
        assert!(five_seconds(30));
        assert!(!five_seconds(300), "only once");
    }

    #[test]
    fn keeps_the_shape_when_not_stretched() {
        let area = |r: super::RECT| (r.left, r.top, r.right, r.bottom);
        assert_eq!(area(fit(1568, 1080, 3840, 2160)), (352, 0, 3488, 2160)); // bars left and right
        assert_eq!(area(fit(2560, 1080, 1920, 1080)), (0, 134, 1920, 944)); // bars above and below
        assert_eq!(area(fit(1920, 1080, 1280, 720)), (0, 0, 1280, 720)); // same shape, no bars
    }

    #[test]
    fn finds_sps_and_pps() {
        let frame = [
            0, 0, 0, 1, 9, 16, // access unit delimiter
            0, 0, 0, 1, 0x67, 1, 2, // SPS
            0, 0, 0, 1, 0x68, 3, // PPS
            0, 0, 1, 0x65, 9, 9, // picture
        ];
        assert_eq!(parameter_sets(&frame, false), [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3]);
        assert!(parameter_sets(&[0, 0, 1], false).is_empty());
        let hevc = [0, 0, 0, 1, 0x40, 1, 5, 0, 0, 0, 1, 0x42, 1, 6, 0, 0, 0, 1, 0x44, 1, 7, 0, 0, 1, 0x26, 1, 9];
        assert_eq!(parameter_sets(&hevc, true), hevc[..21]); // VPS, SPS and PPS, not the picture
    }
}

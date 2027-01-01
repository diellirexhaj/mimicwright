//! Webcams on Windows, through Media Foundation. Asking for the list does not switch a camera on.

use mimicwright_core::eye::Picture;
use windows::Win32::Media::DirectShow::{CameraControl_Flags_Manual, CameraControl_Focus, IAMCameraControl};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree};
use windows::core::{GUID, Interface, PWSTR};

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

fn told(e: windows::core::Error) -> String {
    let words = e.message();
    if words.is_empty() { format!("Windows error {:#x}", e.code().0) } else { words.trim().into() }
}

fn begin() -> Result<(), String> {
    // SAFETY: both calls may be repeated in any thread. The first one reports it if COM already runs.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE).map_err(told)
    }
}

fn text(a: &IMFActivate, key: &GUID) -> String {
    let (mut p, mut n) = (PWSTR::null(), 0u32);
    // SAFETY: Windows allocates the text and hands it over; it is freed here after it was copied.
    unsafe {
        if a.GetAllocatedString(key, &mut p, &mut n).is_err() || p.is_null() {
            return String::new();
        }
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

fn devices() -> Result<Vec<IMFActivate>, String> {
    begin()?;
    // SAFETY: the list belongs to the caller. Every entry is taken out of it once, then it is freed.
    unsafe {
        let mut a = None;
        MFCreateAttributes(&mut a, 1).map_err(told)?;
        let a = a.ok_or("no attributes")?;
        a.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID).map_err(told)?;
        let (mut list, mut n) = (std::ptr::null_mut::<Option<IMFActivate>>(), 0u32);
        MFEnumDeviceSources(&a, &mut list, &mut n).map_err(told)?;
        let all = (0..n as usize).filter_map(|i| (*list.add(i)).take()).collect();
        if !list.is_null() {
            CoTaskMemFree(Some(list as *const _));
        }
        Ok(all)
    }
}

/// Names of all cameras. Two of the same kind have the same name, so the place in the list counts.
pub fn list() -> Vec<String> {
    devices().unwrap_or_default().iter().map(|d| text(d, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)).collect()
}

pub struct Webcam {
    reader: IMFSourceReader,
    w: usize,
    h: usize,
    /// What could not be held still, for example a focus that the camera moves by itself.
    pub note: Option<String>,
}

impl Webcam {
    /// Switches on the camera at this place of the list, with pictures of 1280 x 720 or as near to that
    /// as it has them.
    pub fn open(index: usize) -> Result<Self, String> {
        let all = devices()?;
        let d = all.get(index).ok_or_else(|| format!("there is no camera {}, only {}", index + 1, all.len()))?;
        // SAFETY: plain calls on objects that live long enough; all pointers go to locals.
        unsafe {
            let source: IMFMediaSource = d.ActivateObject().map_err(told)?;
            let note = hold_focus(&source).err();
            let mut a = None;
            MFCreateAttributes(&mut a, 1).map_err(told)?;
            let a = a.ok_or("no attributes")?;
            a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).map_err(told)?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, &a).map_err(told)?;
            let mut best: Option<((u64, u64), u64, _)> = None;
            for i in 0.. {
                let Ok(t) = reader.GetNativeMediaType(STREAM, i) else { break };
                let s = t.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
                let r = t.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(1);
                let rate = (r >> 32) / (r & 0xffff_ffff).max(1);
                let (w, h) = (s >> 32, s & 0xffff_ffff);
                if w < 320 || h < 200 {
                    continue;
                }
                // First the size, then 30 pictures a second.
                let bad = (w.abs_diff(1280) + h.abs_diff(720), rate.abs_diff(30));
                if best.as_ref().is_none_or(|(b, ..)| bad < *b) {
                    best = Some((bad, s, t));
                }
            }
            let (_, want, native) = best.ok_or("it offers no pictures")?;
            let size = [(want >> 32) as usize, (want & 0xffff_ffff) as usize];
            reader.SetCurrentMediaType(STREAM, None, &native).map_err(told)?;
            let t = MFCreateMediaType().map_err(told)?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(told)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12).map_err(told)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, want).map_err(told)?;
            reader.SetCurrentMediaType(STREAM, None, &t).map_err(told)?;
            Ok(Self { reader, w: size[0], h: size[1], note })
        }
    }
}

/// Keeps the focus where it is now. A lens that moves makes every calibration wrong.
fn hold_focus(source: &IMFMediaSource) -> Result<(), String> {
    // SAFETY: plain calls, all pointers go to locals.
    unsafe {
        let c: IAMCameraControl = source.cast().map_err(|_| "the focus cannot be locked by the program".to_string())?;
        let (mut value, mut flags) = (0, 0);
        c.Get(CameraControl_Focus.0, &mut value, &mut flags).map_err(|_| "the camera does not tell its focus; most likely it is fixed".to_string())?;
        c.Set(CameraControl_Focus.0, value, CameraControl_Flags_Manual.0).map_err(|_| "the focus cannot be locked".to_string())
    }
}

impl Webcam {
    /// Waits for the next picture.
    pub fn picture(&mut self) -> Result<Picture, String> {
        // SAFETY: the buffer stays locked while it is read, and nothing past its stated length is touched.
        unsafe {
            loop {
                let (mut flags, mut sample) = (0u32, None);
                self.reader.ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample)).map_err(told)?;
                if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32 != 0 {
                    return Err("it was unplugged or stopped".into());
                }
                let Some(sample) = sample else { continue };
                let buffer = sample.ConvertToContiguousBuffer().map_err(told)?;
                let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
                buffer.Lock(&mut p, None, Some(&mut n)).map_err(told)?;
                let out = colours(std::slice::from_raw_parts(p, n as usize), self.w, self.h);
                let _ = buffer.Unlock();
                return out;
            }
        }
    }
}

/// The colours out of an NV12 picture: brightness of all pixels, then two colour numbers for every four
/// of them. Some decoders add rows until the height is a multiple of 16.
fn colours(b: &[u8], w: usize, h: usize) -> Result<Picture, String> {
    let rows = b.len() * 2 / 3 / w;
    if rows < h || w * rows * 3 / 2 > b.len() {
        return Err(format!("a picture has {} bytes, too few for {w} x {h}", b.len()));
    }
    let mut rgb = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        let tint = &b[w * rows + y / 2 * w..][..w];
        for x in 0..w {
            // Video keeps black at 16 and white at 235. The numbers are those of BT.709.
            let l = (f32::from(b[y * w + x]) - 16.0) * 1.164;
            let (u, v) = (f32::from(tint[x & !1]) - 128.0, f32::from(tint[x | 1]) - 128.0);
            rgb.extend([l + 1.793 * v, l - 0.213 * u - 0.533 * v, l + 2.112 * u].map(|c| c.round().clamp(0.0, 255.0) as u8));
        }
    }
    Ok(Picture { w, h, rgb })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_come_out_right() {
        // 16 rows in the buffer, 10 in the picture.
        let mut b = vec![16u8; 16 * 16];
        b.extend([128; 16 * 8]);
        b[17] = 235;
        // Pure red: brightness 63, blue 102, red 240.
        (b[2], b[3], b[18], b[19]) = (63, 63, 63, 63);
        (b[256 + 2], b[256 + 3]) = (102, 240);
        let p = colours(&b, 16, 10).unwrap();
        assert_eq!((p.rgb.len(), p.rgb[0], p.rgb[17 * 3]), (480, 0, 255));
        let red = &p.rgb[6..9];
        assert!(red[0] > 250 && red[1] < 5 && red[2] < 5, "{red:?}");
        assert!(colours(&b[..100], 16, 10).is_err());
    }

    /// Asks for a camera that does not exist, so none is switched on.
    #[test]
    fn a_missing_camera_is_an_error() {
        assert!(Webcam::open(list().len() + 3).is_err());
    }
}

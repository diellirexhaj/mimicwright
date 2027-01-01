//! Eyes for the real world: pictures of a webcam, and where a hand is in them.
//!
//! Nothing in here switches a camera on by itself, and no picture is written to the disk or sent away.

pub mod hands;
pub mod session;
#[cfg(windows)]
pub mod webcam;

#[cfg(not(windows))]
pub mod webcam {
    //! Only Windows is connected so far.
    use mimicwright_core::eye::Picture;
    pub struct Webcam;
    pub fn list() -> Vec<String> {
        Vec::new()
    }
    impl Webcam {
        pub fn open(_: usize) -> Result<Self, String> {
            Err("webcams are only connected on Windows so far".into())
        }
        pub fn picture(&mut self) -> Result<Picture, String> {
            Err("no camera".into())
        }
    }
}

//! Safe, main-thread bindings for app services not provided by Rune.

#[cfg(target_os = "macos")]
mod space {
    use std::cell::RefCell;
    use std::rc::Rc;

    // SAFETY: desktop.m checks the calling thread, takes only a static function
    // pointer and scalar values, and calls back on the application thread.
    unsafe extern "C" {
        safe fn rs_watch_space(callback: extern "C" fn(bool, bool)) -> bool;
        safe fn rs_unwatch_space();
    }

    type Listener = Rc<dyn Fn(bool, bool)>;
    thread_local! {
        static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
    }

    extern "C" fn space_changed(down: bool, pin: bool) {
        let _ = std::panic::catch_unwind(|| {
            if let Some(callback) = LISTENER.with_borrow(Clone::clone) {
                callback(down, pin);
            }
        });
    }

    /// A single, non-transferable registration. Dropping it returns Space to macOS.
    pub struct SpaceWatch(std::marker::PhantomData<Rc<()>>);

    impl SpaceWatch {
        pub fn start(listener: impl Fn(bool, bool) + 'static) -> Option<Self> {
            if !rs_watch_space(space_changed) {
                return None;
            }
            LISTENER.set(Some(Rc::new(listener)));
            Some(Self(std::marker::PhantomData))
        }
    }

    impl Drop for SpaceWatch {
        fn drop(&mut self) {
            rs_unwatch_space();
            LISTENER.set(None);
        }
    }
}

#[cfg(target_os = "macos")]
pub use space::SpaceWatch;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoginItem {
    #[default]
    Off,
    On,
    NeedsApproval,
    Unavailable,
}

#[cfg(target_os = "macos")]
// SAFETY: all arguments and return values are scalars with the same ABI as desktop.m.
unsafe extern "C" {
    safe fn rs_login_status() -> i32;
    safe fn rs_set_login(enabled: bool) -> bool;
    safe fn rs_review_login();
}

#[cfg(target_os = "macos")]
impl LoginItem {
    pub fn status() -> Self {
        Self::from_status(rs_login_status())
    }

    fn from_status(status: i32) -> Self {
        match status {
            // The main app can have no background task record until its first
            // registration. A missing record must still allow the user to opt in.
            0 | 3 => Self::Off,
            1 => Self::On,
            2 => Self::NeedsApproval,
            _ => Self::Unavailable,
        }
    }

    pub fn set(enabled: bool) -> Self {
        rs_set_login(enabled);
        Self::status()
    }

    pub fn review() {
        rs_review_login();
    }
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn first_registration_stays_available_when_macos_has_no_record() {
    assert_eq!(LoginItem::from_status(3), LoginItem::Off);
    assert_eq!(LoginItem::from_status(1), LoginItem::On);
    assert_eq!(LoginItem::from_status(2), LoginItem::NeedsApproval);
    assert_eq!(LoginItem::from_status(-1), LoginItem::Unavailable);
}

unsafe extern "C" {
    #[link_name = "rs_can_freeze"]
    pub safe fn can_freeze() -> bool;
    fn rs_snapshot(display: u32, width: u32, height: u32, rect: *const u32, rgba: *mut u8) -> bool;
}
/// The source is in display-local points. Output dimensions are pixels.
/// None selects the entire display.
pub fn snapshot(
    display: u32,
    width: u32,
    height: u32,
    source: Option<[u32; 4]>,
) -> Option<Vec<u8>> {
    if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) {
        return None;
    }
    let mut rgba = vec![0; width as usize * height as usize * 4];
    let rect = source.as_ref().map_or(std::ptr::null(), |r| r.as_ptr());
    // SAFETY: rs_snapshot reads the four coordinates before dispatching and
    // synchronously copies exactly width*height*4 bytes on success.
    unsafe { rs_snapshot(display, width, height, rect, rgba.as_mut_ptr()) }.then_some(rgba)
}

pub fn pointer() -> [f32; 2] {
    unsafe extern "C" {
        safe fn rs_pointer_x() -> f64;
        safe fn rs_pointer_y() -> f64;
    }
    [rs_pointer_x() as f32, rs_pointer_y() as f32]
}

pub fn line(
    text: &str,
    height: u32,
    rgb: u32,
    marker: bool,
    backing: bool,
) -> Option<(u32, Vec<u8>)> {
    unsafe extern "C" {
        fn rs_line(
            text: *const std::ffi::c_char,
            height: u32,
            rgb: u32,
            marker: bool,
            backing: bool,
            out: *mut u8,
            capacity: usize,
        ) -> u32;
    }
    let string = std::ffi::CString::new(text).ok()?;
    if string.as_bytes().len() > 4096 {
        return None;
    }
    // SAFETY: the string outlives both calls. The sizing pass does not
    // write anything and the drawing pass checks the supplied capacity.
    let render =
        |out, len| unsafe { rs_line(string.as_ptr(), height, rgb, marker, backing, out, len) };
    let width = render(std::ptr::null_mut(), 0);
    if !(1..=8192).contains(&width) {
        return None;
    }
    let mut buffer = vec![0; (width * height * 4) as usize];
    (render(buffer.as_mut_ptr(), buffer.len()) == width).then_some((width, buffer))
}

pub fn store_string(key: &str, value: &str) {
    use objc2_foundation::{NSString, NSUserDefaults};
    let value = NSString::from_str(value);
    // SAFETY: NSString is a property-list object. Both strings remain
    // valid for the duration of the call and defaults copies the value.
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&value), &NSString::from_str(key))
    }
}

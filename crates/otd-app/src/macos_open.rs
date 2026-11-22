#[cfg(target_os = "macos")]
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::sync::Mutex;
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicU8, Ordering};

#[cfg(target_os = "macos")]
use objc2::runtime::{NSObject, Sel};
#[cfg(target_os = "macos")]
use objc2::{ClassType, msg_send, msg_send_id, sel};
#[cfg(target_os = "macos")]
use objc2_foundation::{
    MainThreadMarker, NSAppleEventDescriptor, NSAppleEventManager, NSNotification,
    NSNotificationCenter, NSString,
};

#[cfg(target_os = "macos")]
const CORE_EVENT: u32 = u32::from_be_bytes(*b"aevt");
#[cfg(target_os = "macos")]
const OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
#[cfg(target_os = "macos")]
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

#[cfg(target_os = "macos")]
static OPEN_QUEUE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
#[cfg(target_os = "macos")]
static LAUNCH: AtomicU8 = AtomicU8::new(0);

#[cfg(target_os = "macos")]
pub enum Poll {
    Pending,
    Startup,
    Files(Vec<PathBuf>),
}

#[cfg(target_os = "macos")]
pub fn poll() -> Poll {
    let files = take_pending_opens();
    if !files.is_empty() {
        LAUNCH.store(2, Ordering::Relaxed);
        return Poll::Files(files);
    }
    match LAUNCH.load(Ordering::Relaxed) {
        0 => {
            LAUNCH.store(1, Ordering::Relaxed);
            Poll::Pending
        }
        1 => {
            LAUNCH.store(2, Ordering::Relaxed);
            Poll::Startup
        }
        _ => Poll::Pending,
    }
}

#[cfg(target_os = "macos")]
fn take_pending_opens() -> Vec<PathBuf> {
    OPEN_QUEUE
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
pub fn skip_startup() {
    LAUNCH.store(2, Ordering::Relaxed);
}

#[cfg(target_os = "macos")]
fn push_paths(paths: Vec<PathBuf>) {
    let Ok(mut q) = OPEN_QUEUE.lock() else {
        return;
    };
    for path in paths {
        if !q.iter().any(|p| p == &path) {
            q.push(path);
        }
    }
}

#[cfg(target_os = "macos")]
pub fn install() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if MainThreadMarker::new().is_none() {
            log::warn!("macOS open-document handler: not on the main thread");
            return;
        }
        let Some(mut builder) =
            objc2::runtime::ClassBuilder::new("OtdOpenDocuments", NSObject::class())
        else {
            log::warn!("macOS open-document handler: OtdOpenDocuments already registered");
            return;
        };
        unsafe {
            builder.add_method(
                sel!(willFinishLaunching:),
                will_finish_launching as extern "C" fn(_, _, _),
            );
            builder.add_method(
                sel!(openDocuments:withReplyEvent:),
                open_documents as extern "C" fn(_, _, _, _),
            );
        }
        let cls = builder.register();
        let obj: objc2::rc::Retained<NSObject> =
            unsafe { msg_send_id![msg_send_id![cls, alloc], init] };
        let name = NSString::from_str("NSApplicationWillFinishLaunchingNotification");
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                &obj,
                sel!(willFinishLaunching:),
                Some(&name),
                None,
            );
        }
        std::mem::forget(obj);
    });
}

#[cfg(not(target_os = "macos"))]
pub fn install() {}

#[cfg(target_os = "macos")]
extern "C" fn will_finish_launching(_this: &NSObject, _cmd: Sel, _note: &NSNotification) {
    let manager = unsafe { NSAppleEventManager::sharedAppleEventManager() };
    let _: () = unsafe {
        msg_send![
            &*manager,
            setEventHandler: _this,
            andSelector: sel!(openDocuments:withReplyEvent:),
            forEventClass: CORE_EVENT,
            andEventID: OPEN_DOCUMENTS,
        ]
    };
}

#[cfg(target_os = "macos")]
extern "C" fn open_documents(
    _this: &NSObject,
    _cmd: Sel,
    event: &NSAppleEventDescriptor,
    _reply: &NSAppleEventDescriptor,
) {
    push_paths(paths_of(event));
}

#[cfg(target_os = "macos")]
fn paths_of(event: &NSAppleEventDescriptor) -> Vec<PathBuf> {
    let direct: Option<objc2::rc::Retained<NSAppleEventDescriptor>> =
        unsafe { msg_send_id![event, paramDescriptorForKeyword: DIRECT_OBJECT] };
    let Some(direct) = direct else {
        return Vec::new();
    };
    let count = unsafe { direct.numberOfItems() };
    let mut items = Vec::new();
    if count > 0 {
        for index in 1..=count {
            if let Some(item) = unsafe { direct.descriptorAtIndex(index) } {
                items.push(item);
            }
        }
    } else {
        items.push(direct);
    }
    items
        .iter()
        .filter_map(|item| unsafe { item.fileURLValue() })
        .filter_map(|url| unsafe { url.path() })
        .map(|path| PathBuf::from(path.to_string()))
        .filter(|path| !path.as_os_str().is_empty())
        .collect()
}

#[cfg(target_os = "macos")]
impl crate::app::OtdApp {
    pub(crate) fn poll_macos_open_files(&mut self) {
        match poll() {
            Poll::Files(paths) => {
                self.document.pending_launch = crate::app::PendingLaunch::None;
                crate::media::accept(self, &paths, None);
            }
            Poll::Startup => self.run_pending_launch(),
            Poll::Pending => {}
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl crate::app::OtdApp {
    pub(crate) fn poll_macos_open_files(&mut self) {}
}

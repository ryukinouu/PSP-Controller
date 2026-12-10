//! The game's sound on Windows: WASAPI process loopback. A capture stream on the virtual
//! "process loopback" device of the game's process tree, which Windows converts to 44.1 kHz
//! 16-bit stereo; a thread of its own takes each packet as it comes (event driven, about every
//! 10 ms) and hands it on.

use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::core::{implement, Interface, Ref, HRESULT};
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
    AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, BLOB, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;

use super::OnSamples;

// Objects made by `implement` are agile (IAgileObject) already, which this call requires.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(Mutex<mpsc::Sender<()>>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _operation: Ref<IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        if let Ok(tx) = self.0.lock() {
            let _ = tx.send(());
        }
        Ok(())
    }
}

fn format() -> WAVEFORMATEX {
    WAVEFORMATEX { wFormatTag: 1, nChannels: 2, nSamplesPerSec: 44100, nAvgBytesPerSec: 44100 * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 }
}

/// The audio client for the process tree of `pid`.
fn activate(pid: u32) -> windows::core::Result<IAudioClient> {
    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // The parameters go as a BLOB that points at `params` (never freed by the PROPVARIANT).
    let mut prop = ManuallyDrop::new(PROPVARIANT::default());
    // SAFETY: writes the union's BLOB variant and its tag; `params` outlives the call that
    // reads it.
    unsafe {
        let inner = &mut *prop.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB { cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32, pBlobData: (&raw const params) as *mut u8 };
    }
    let (tx, rx) = mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(Mutex::new(tx)).into();
    // SAFETY: a COM call with arguments that live through it; the result is read once the
    // handler says it is there.
    unsafe {
        let operation = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*prop), &handler)?;
        rx.recv_timeout(Duration::from_secs(5)).map_err(|_| windows::core::Error::from_hresult(HRESULT(0x8000_000Au32 as i32)))?;
        let mut result = HRESULT(0);
        let mut unknown = None;
        operation.GetActivateResult(&mut result, &mut unknown)?;
        result.ok()?;
        unknown.ok_or_else(|| windows::core::Error::from_hresult(HRESULT(0x8000_4005u32 as i32)))?.cast()
    }
}

pub struct Loopback {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Loopback {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Loopback {
    pub fn start(pid: u32, mut on_samples: OnSamples) -> Result<Loopback, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let flag = stop.clone();
        let thread = std::thread::Builder::new()
            .name("game sound".into())
            .spawn(move || {
                // SAFETY: COM for this thread, undone at its end; the audio objects are used on
                // this thread only; the event handle is closed at the end.
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    let setup = (|| -> windows::core::Result<(IAudioClient, IAudioCaptureClient, windows::Win32::Foundation::HANDLE)> {
                        let client = activate(pid)?;
                        let fmt = format();
                        client.Initialize(
                            AUDCLNT_SHAREMODE_SHARED,
                            AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                            200_000, // 20 ms
                            0,
                            &fmt,
                            None,
                        )?;
                        let event = CreateEventW(None, false, false, None)?;
                        client.SetEventHandle(event)?;
                        let capture: IAudioCaptureClient = client.GetService()?;
                        client.Start()?;
                        Ok((client, capture, event))
                    })();
                    let (client, capture, event) = match setup {
                        Ok(s) => {
                            let _ = ready_tx.send(Ok(()));
                            s
                        }
                        Err(e) => {
                            let _ = ready_tx.send(Err(format!("The game's sound could not be taken: {}", e.message())));
                            CoUninitialize();
                            return;
                        }
                    };
                    let mut silence: Vec<i16> = Vec::new();
                    while !flag.load(Ordering::SeqCst) {
                        if WaitForSingleObject(event, 100) != WAIT_OBJECT_0 {
                            continue;
                        }
                        while let Ok(n) = capture.GetNextPacketSize() {
                            if n == 0 {
                                break;
                            }
                            let mut data = std::ptr::null_mut();
                            let mut frames = 0u32;
                            let mut flags = 0u32;
                            if capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None).is_err() {
                                break;
                            }
                            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                                silence.clear();
                                silence.resize(frames as usize * 2, 0);
                                on_samples(&silence);
                            } else {
                                on_samples(std::slice::from_raw_parts(data as *const i16, frames as usize * 2));
                            }
                            let _ = capture.ReleaseBuffer(frames);
                        }
                    }
                    let _ = client.Stop();
                    let _ = CloseHandle(event);
                    drop(capture);
                    drop(client);
                    CoUninitialize();
                }
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv_timeout(Duration::from_secs(8)) {
            Ok(Ok(())) => Ok(Loopback { stop, thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                stop.store(true, Ordering::SeqCst);
                Err("The game's sound could not be taken: Windows did not answer.".into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use windows::Win32::Media::Audio::{eConsole, eRender, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

    /// Takes the sound of the test's own process while it plays silence (nothing is heard):
    /// needs an audio device, so it runs only when asked: cargo test -- --ignored sound
    #[test]
    #[ignore]
    fn the_tests_own_silence_is_taken() {
        let got = Arc::new(Mutex::new(0usize));
        let count = got.clone();
        // SAFETY: a render stream of this process on the default device, writing silence.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).unwrap();
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
            let fmt = format();
            client
                .Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 1_000_000, 0, &fmt, None)
                .unwrap();
            let render: IAudioRenderClient = client.GetService().unwrap();
            let size = client.GetBufferSize().unwrap();
            client.Start().unwrap();
            let loopback = Loopback::start(std::process::id(), Box::new(move |s| *count.lock().unwrap() += s.len() / 2)).expect("process loopback starts");
            let started = Instant::now();
            while started.elapsed() < Duration::from_millis(800) {
                let free = size - client.GetCurrentPadding().unwrap();
                if free > 0 {
                    render.GetBuffer(free).unwrap();
                    render.ReleaseBuffer(free, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32).unwrap();
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            drop(loopback);
            let _ = client.Stop();
        }
        let frames = *got.lock().unwrap();
        println!("{frames} sample frames in 0.8 s");
        assert!(frames > 44100 / 4, "{frames}");
    }
}

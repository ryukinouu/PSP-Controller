//! The game's sound on macOS, with ScreenCaptureKit (macOS 13 and later): a stream that takes
//! what the game's program plays (the program whose window is captured), or, with no program
//! to go by, everything the computer plays; never PSP-Controller's own. It needs the same
//! Screen Recording permission as the picture.
//!
//! macOS hands the sound out at 48 kHz, as a row of floating-point samples for each side;
//! resample.rs brings it to the PSP's 44.1 kHz.

use std::ptr::NonNull;
use std::sync::Mutex;

use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::CGMainDisplayID;
use objc2_core_media::{CMAudioFormatDescriptionGetStreamBasicDescription, CMBlockBuffer, CMSampleBuffer, CMTime, CMTimeFlags};
use objc2_foundation::NSArray;
use objc2_screen_capture_kit::{SCContentFilter, SCRunningApplication, SCStream, SCStreamConfiguration, SCStreamOutput, SCStreamOutputType, SCWindow};

use super::resample::Resampler;
use super::OnSamples;
use crate::capture::{error_text, shareable, wait_for};

/// The rate macOS is asked for (it takes 8, 16, 24 and 48 kHz, not the PSP's 44.1).
const ASKED_RATE: u32 = 48000;
/// kAudioFormatFlagIsFloat.
const IS_FLOAT: u32 = 1;
/// kCMSampleBufferFlag_AudioBufferList_Assure16ByteAlignment.
const ALIGNED: u32 = 1;

/// A list of two buffers: the one AudioBufferList has room for, and the second after it.
#[repr(C)]
struct TwoBuffers {
    list: AudioBufferList,
    second: AudioBuffer,
}

struct State {
    on_samples: OnSamples,
    rate: u32,
    resampler: Resampler,
    left: Vec<f32>,
    right: Vec<f32>,
    out: Vec<i16>,
}

struct Ivars {
    state: Mutex<State>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and `Output` does not implement Drop.
    #[unsafe(super(NSObject))]
    #[ivars = Ivars]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn stream_did_output(&self, _stream: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            if kind == SCStreamOutputType::Audio {
                self.sound(sample);
            }
        }
    }
);

impl Output {
    fn new(on_samples: OnSamples) -> Retained<Output> {
        let state = State { on_samples, rate: ASKED_RATE, resampler: Resampler::new(ASKED_RATE), left: Vec::new(), right: Vec::new(), out: Vec::new() };
        let this = Output::alloc().set_ivars(Ivars { state: Mutex::new(state) });
        // SAFETY: NSObject's init, on a new object whose instance variables are set.
        unsafe { msg_send![super(this), init] }
    }

    /// Hands a piece of sound on at the PSP's rate.
    fn sound(&self, sample: &CMSampleBuffer) {
        let mut guard = self.ivars().state.lock().unwrap_or_else(|e| e.into_inner());
        let state = &mut *guard;
        // SAFETY: the sample is valid during the call. Its format says how the samples lie;
        // the buffers it lists stay valid while the block buffer got with them is held.
        unsafe {
            let Some(format) = sample.format_description() else { return };
            let described = CMAudioFormatDescriptionGetStreamBasicDescription(&format);
            if described.is_null() {
                return;
            }
            let described = *described;
            // Only what was asked for is understood: 32-bit floating-point samples.
            if described.mFormatFlags & IS_FLOAT == 0 || described.mBitsPerChannel != 32 || described.mSampleRate < 8000.0 {
                return;
            }
            let rate = described.mSampleRate as u32;
            if rate != state.rate {
                state.rate = rate;
                state.resampler = Resampler::new(rate);
            }

            let mut buffers: TwoBuffers = std::mem::zeroed();
            let mut block: *mut CMBlockBuffer = std::ptr::null_mut();
            let status = sample.audio_buffer_list_with_retained_block_buffer(std::ptr::null_mut(), &raw mut buffers.list, std::mem::size_of::<TwoBuffers>(), None, None, ALIGNED, &mut block);
            let Some(block) = NonNull::new(block) else { return };
            // Let go of when this returns.
            let _held = CFRetained::from_raw(block);
            if status != 0 {
                return;
            }
            let count = (buffers.list.mNumberBuffers as usize).min(2);
            let first = (&raw const buffers).cast::<u8>().add(std::mem::offset_of!(AudioBufferList, mBuffers)).cast::<AudioBuffer>();
            let rows = std::slice::from_raw_parts(first, count);
            let samples = |row: &AudioBuffer| {
                if row.mData.is_null() {
                    &[][..]
                } else {
                    std::slice::from_raw_parts(row.mData.cast::<f32>().cast_const(), row.mDataByteSize as usize / 4)
                }
            };
            state.out.clear();
            match rows {
                // A row for each side.
                [left, right] => state.resampler.push(samples(left), samples(right), &mut state.out),
                // One row with both sides in turn.
                [both] if both.mNumberChannels == 2 => {
                    let both = samples(both);
                    state.left.clear();
                    state.right.clear();
                    state.left.extend(both.iter().step_by(2));
                    state.right.extend(both.iter().skip(1).step_by(2));
                    state.resampler.push(&state.left, &state.right, &mut state.out);
                }
                // One side only: the same on both.
                [one] => state.resampler.push(samples(one), samples(one), &mut state.out),
                _ => {}
            }
        }
        if !state.out.is_empty() {
            (state.on_samples)(&state.out);
        }
    }
}

pub struct Loopback {
    stream: Retained<SCStream>,
    _output: Retained<Output>,
    _queue: DispatchRetained<DispatchQueue>,
}

// SAFETY: a stream may be used from any thread (its answers come on queues of its own), and
// the output object's state is behind a lock.
unsafe impl Send for Loopback {}

impl Loopback {
    /// Starts taking the sound of program `pid`; 0 for everything the computer plays.
    pub fn start(pid: u32, on_samples: OnSamples) -> Result<Loopback, String> {
        let content = shareable()?.0;
        let output = Output::new(on_samples);
        // SAFETY: ScreenCaptureKit's calls as its documentation gives them, on objects made
        // here or taken from its own list.
        unsafe {
            let displays = content.displays();
            let main = CGMainDisplayID();
            let display = displays.iter().find(|d| d.displayID() == main).or_else(|| displays.iter().next()).ok_or("macOS lists no screen, so there is no sound to take.")?;
            let no_windows = NSArray::<SCWindow>::new();
            let filter = if pid == 0 {
                SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &display, &no_windows)
            } else {
                // The sound of a program is taken with its windows: the filter names the program.
                let programs = content.applications();
                let program = programs.iter().find(|p| p.processID() as u32 == pid).ok_or("macOS does not list the game's program among those whose sound can be taken.")?;
                let only: Retained<NSArray<SCRunningApplication>> = NSArray::from_retained_slice(&[program]);
                SCContentFilter::initWithDisplay_includingApplications_exceptingWindows(SCContentFilter::alloc(), &display, &only, &no_windows)
            };
            let config = SCStreamConfiguration::new();
            config.setCapturesAudio(true);
            config.setSampleRate(ASKED_RATE as isize);
            config.setChannelCount(2);
            config.setExcludesCurrentProcessAudio(true);
            // The stream has a picture too, which nobody takes: as small and as seldom as can be.
            config.setWidth(2);
            config.setHeight(2);
            config.setMinimumFrameInterval(CMTime { value: 1, timescale: 1, flags: CMTimeFlags::Valid, epoch: 0 });
            config.setShowsCursor(false);
            let stream = SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, &config, None);
            let queue = DispatchQueue::new("PSP-Controller sound", DispatchQueueAttr::SERIAL);
            let receiver: &ProtocolObject<dyn SCStreamOutput> = ProtocolObject::from_ref(&*output);
            stream.addStreamOutput_type_sampleHandlerQueue_error(receiver, SCStreamOutputType::Audio, Some(&queue)).map_err(|e| error_text(Retained::as_ptr(&e).cast_mut()))?;
            wait_for("starting the sound", |handler| stream.startCaptureWithCompletionHandler(Some(handler)))?;
            Ok(Loopback { stream, _output: output, _queue: queue })
        }
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        // SAFETY: stops the stream this started; waited for, so no sound comes after this.
        let _ = wait_for("stopping the sound", |handler| unsafe { self.stream.stopCaptureWithCompletionHandler(Some(handler)) });
    }
}

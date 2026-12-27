use crate::config::OutputFormat;
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::BufWriter;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::core::{implement, IUnknown, Interface, HSTRING, PROPVARIANT};
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, eCapture, eConsole, eRender,
    IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
    IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
    VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX,
};
use windows::Win32::Media::MediaFoundation::{
    IMFSinkWriter, MFAudioFormat_MP3, MFAudioFormat_PCM, MFCreateMediaType,
    MFCreateMemoryBuffer, MFCreateSample, MFCreateSinkWriterFromURL, MFMediaType_Audio,
    MFShutdown, MFStartup, MFSTARTUP_LITE, MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
    MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS,
    MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_VERSION,
};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, BLOB, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Variant::VT_BLOB;

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u16 = 2;
const BITS_PER_SAMPLE: u16 = 32;
const MAX_MIC_BUFFER_SAMPLES: usize = (SAMPLE_RATE as usize) * (CHANNELS as usize); // 1 second cap
const HNS_PER_SECOND: i64 = 10_000_000;
const BUFFER_DURATION_HNS: i64 = HNS_PER_SECOND / 10; // 100 ms buffer

#[derive(Debug, Clone)]
pub enum CaptureSource {
    SystemAudio,
    Process { pid: u32 },
}

pub struct RecordingMetrics {
    pub peak_l: AtomicU32,
    pub peak_r: AtomicU32,
    pub frames_recorded: AtomicU64,
    pub bytes_written: AtomicU64,
    pub error: Mutex<Option<String>>,
}

impl RecordingMetrics {
    fn new() -> Self {
        Self {
            peak_l: AtomicU32::new(0.0f32.to_bits()),
            peak_r: AtomicU32::new(0.0f32.to_bits()),
            frames_recorded: AtomicU64::new(0),
            bytes_written: AtomicU64::new(0),
            error: Mutex::new(None),
        }
    }

    pub fn peaks(&self) -> (f32, f32) {
        (
            f32::from_bits(self.peak_l.load(Ordering::Relaxed)),
            f32::from_bits(self.peak_r.load(Ordering::Relaxed)),
        )
    }

    pub fn set_peaks(&self, l: f32, r: f32) {
        self.peak_l.store(l.to_bits(), Ordering::Relaxed);
        self.peak_r.store(r.to_bits(), Ordering::Relaxed);
    }

    pub fn duration_seconds(&self) -> f64 {
        self.frames_recorded.load(Ordering::Relaxed) as f64 / SAMPLE_RATE as f64
    }

    pub fn bytes_written(&self) -> u64 {
        self.bytes_written.load(Ordering::Relaxed)
    }

    pub fn take_error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|mut g| g.take())
    }

    fn set_error(&self, msg: String) {
        if let Ok(mut g) = self.error.lock() {
            if g.is_none() {
                *g = Some(msg);
            }
        }
    }
}

pub struct RecordingSession {
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    pub metrics: Arc<RecordingMetrics>,
    pub output_path: PathBuf,
    worker: Option<JoinHandle<()>>,
}

impl RecordingSession {
    pub fn start(
        source: CaptureSource,
        include_mic: bool,
        format: OutputFormat,
        output_path: PathBuf,
    ) -> Result<Self, String> {
        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Không thể tạo thư mục lưu: {}", e))?;
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let paused_flag = Arc::new(AtomicBool::new(false));
        let metrics = Arc::new(RecordingMetrics::new());

        let stop_bg = Arc::clone(&stop_flag);
        let paused_bg = Arc::clone(&paused_flag);
        let metrics_bg = Arc::clone(&metrics);
        let path_bg = output_path.clone();

        let worker = thread::Builder::new()
            .name("audio-capture".to_string())
            .spawn(move || {
                if let Err(err) = run_capture_loop(
                    source,
                    include_mic,
                    format,
                    &path_bg,
                    &stop_bg,
                    &paused_bg,
                    &metrics_bg,
                ) {
                    metrics_bg.set_error(err);
                }
            })
            .map_err(|e| format!("Không thể khởi tạo luồng thu âm: {}", e))?;

        Ok(Self {
            stop_flag,
            paused_flag,
            metrics,
            output_path,
            worker: Some(worker),
        })
    }

    pub fn is_paused(&self) -> bool {
        self.paused_flag.load(Ordering::Relaxed)
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused_flag.store(paused, Ordering::Relaxed);
        if paused {
            self.metrics.set_peaks(0.0, 0.0);
        }
    }

    pub fn stop(mut self) -> Result<PathBuf, String> {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        if let Some(err) = self.metrics.take_error() {
            return Err(err);
        }
        Ok(self.output_path.clone())
    }
}

impl Drop for RecordingSession {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

/// Build the unified 48 kHz stereo 32-bit IEEE float WAVEFORMATEX.
fn target_wave_format() -> WAVEFORMATEX {
    let block_align = CHANNELS * (BITS_PER_SAMPLE / 8);
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: CHANNELS,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * block_align as u32,
        nBlockAlign: block_align,
        wBitsPerSample: BITS_PER_SAMPLE,
        cbSize: 0,
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct ActivationHandler {
    tx: Mutex<Option<mpsc::SyncSender<()>>>,
}

impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationHandler_Impl {
    fn ActivateCompleted(
        &self,
        _activateoperation: Option<&IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        if let Ok(mut guard) = self.tx.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(());
            }
        }
        Ok(())
    }
}

#[repr(C)]
struct BlobPropVariant {
    vt: u16,
    w_reserved1: u16,
    w_reserved2: u16,
    w_reserved3: u16,
    blob: BLOB,
}

fn activate_process_loopback(pid: u32) -> Result<IAudioClient, String> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };

    // Build a raw VT_BLOB PROPVARIANT pointing to stack-allocated `params`.
    // Using a non-Drop repr(C) struct avoids PropVariantClear calling CoTaskMemFree on stack memory.
    debug_assert_eq!(size_of::<BlobPropVariant>(), size_of::<PROPVARIANT>());
    let raw_pv = BlobPropVariant {
        vt: VT_BLOB.0,
        w_reserved1: 0,
        w_reserved2: 0,
        w_reserved3: 0,
        blob: BLOB {
            cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            pBlobData: (&mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS) as *mut u8,
        },
    };
    let pv_ptr = (&raw_pv as *const BlobPropVariant) as *const PROPVARIANT;

    let (tx, rx) = mpsc::sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = ActivationHandler {
        tx: Mutex::new(Some(tx)),
    }
    .into();

    let op = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(pv_ptr),
            &handler,
        )
        .map_err(|e| format!("Lỗi kích hoạt thu âm ứng dụng (PID {}): {}", pid, e))?
    };

    // Wait for completion handler (keep `params` and `propvariant` alive until complete).
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| "Quá thời gian chờ Windows cấp quyền thu âm ứng dụng.".to_string())?;

    let mut hr = windows::core::HRESULT(0);
    let mut unk: Option<IUnknown> = None;
    unsafe {
        op.GetActivateResult(&mut hr, &mut unk)
            .map_err(|e| format!("Không thể lấy kết quả thu âm ứng dụng: {}", e))?;
    }
    hr.ok()
        .map_err(|e| format!("Windows từ chối thu âm ứng dụng (PID {}): {}", pid, e))?;

    let unknown = unk.ok_or_else(|| "IAudioClient trả về rỗng.".to_string())?;
    unknown
        .cast::<IAudioClient>()
        .map_err(|e| format!("Không thể chuyển đổi sang IAudioClient: {}", e))
}

fn activate_default_endpoint(flow: windows::Win32::Media::Audio::EDataFlow) -> Result<IAudioClient, String> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("Không thể tạo IMMDeviceEnumerator: {}", e))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(flow, eConsole)
            .map_err(|e| format!("Không tìm thấy thiết bị âm thanh mặc định: {}", e))?;
        device
            .Activate::<IAudioClient>(CLSCTX_ALL, None)
            .map_err(|e| format!("Không thể kích hoạt thiết bị âm thanh: {}", e))
    }
}

fn init_capture_client(
    client: &IAudioClient,
    loopback: bool,
) -> Result<IAudioCaptureClient, String> {
    let fmt = target_wave_format();
    let mut flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    if loopback {
        flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
    }

    unsafe {
        // NOTE: Never call GetMixFormat() on a Process Loopback IAudioClient (returns E_NOTIMPL).
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                BUFFER_DURATION_HNS,
                0,
                &fmt,
                None,
            )
            .map_err(|e| format!("Không thể khởi tạo luồng WASAPI: {}", e))?;

        client
            .GetService::<IAudioCaptureClient>()
            .map_err(|e| format!("Không thể lấy IAudioCaptureClient: {}", e))
    }
}

fn start_mic_thread(
    stop_flag: Arc<AtomicBool>,
    mic_buffer: Arc<Mutex<VecDeque<f32>>>,
) -> Result<JoinHandle<()>, String> {
    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);

    let handle = thread::Builder::new()
        .name("mic-capture".to_string())
        .spawn(move || unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr.is_ok();

            let setup = (|| -> Result<(IAudioClient, IAudioCaptureClient), String> {
                let client = activate_default_endpoint(eCapture)
                    .map_err(|e| format!("Không mở được Micro: {}", e))?;
                let capture = init_capture_client(&client, false)
                    .map_err(|e| format!("Không khởi tạo được Micro: {}", e))?;
                client
                    .Start()
                    .map_err(|e| format!("Không bắt đầu thu Micro được: {}", e))?;
                Ok((client, capture))
            })();

            match setup {
                Ok((client, capture)) => {
                    let _ = ready_tx.send(Ok(()));
                    let mut packet_buf: Vec<f32> = Vec::with_capacity(4096);

                    while !stop_flag.load(Ordering::Relaxed) {
                        let mut got_any = false;
                        loop {
                            let packet_len = match capture.GetNextPacketSize() {
                                Ok(n) => n,
                                Err(_) => break,
                            };
                            if packet_len == 0 {
                                break;
                            }
                            got_any = true;

                            let mut data_ptr: *mut u8 = std::ptr::null_mut();
                            let mut num_frames: u32 = 0;
                            let mut flags: u32 = 0;

                            if capture
                                .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                                .is_err()
                            {
                                break;
                            }

                            let sample_count = (num_frames as usize) * (CHANNELS as usize);
                            packet_buf.clear();
                            if (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0
                                || data_ptr.is_null()
                            {
                                packet_buf.resize(sample_count, 0.0);
                            } else {
                                let slice = std::slice::from_raw_parts(
                                    data_ptr as *const f32,
                                    sample_count,
                                );
                                packet_buf.extend_from_slice(slice);
                            }

                            let _ = capture.ReleaseBuffer(num_frames);

                            if let Ok(mut q) = mic_buffer.lock() {
                                for &s in &packet_buf {
                                    q.push_back(s);
                                }
                                while q.len() > MAX_MIC_BUFFER_SAMPLES {
                                    q.pop_front();
                                }
                            }
                        }

                        if !got_any {
                            thread::sleep(Duration::from_millis(8));
                        }
                    }

                    let _ = client.Stop();
                }
                Err(err) => {
                    let _ = ready_tx.send(Err(err));
                }
            }

            if should_uninit {
                CoUninitialize();
            }
        })
        .map_err(|e| format!("Không tạo được luồng Micro: {}", e))?;

    match ready_rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(())) => Ok(handle),
        Ok(Err(e)) => {
            let _ = handle.join();
            Err(e)
        }
        Err(_) => Err("Quá thời gian chờ khởi tạo Micro.".to_string()),
    }
}

pub struct Mp3SinkWriter {
    sink_writer: Option<IMFSinkWriter>,
    stream_index: u32,
    path: PathBuf,
    sample_time_hns: i64,
    pcm_buf: Vec<u8>,
    bytes_written: u64,
    mf_started: bool,
    com_owned: bool,
}

impl Mp3SinkWriter {
    fn create(path: &Path) -> Result<Self, String> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let com_owned = hr.is_ok();

            let mut guard = Self {
                sink_writer: None,
                stream_index: 0,
                path: path.to_path_buf(),
                sample_time_hns: 0,
                pcm_buf: Vec::new(),
                bytes_written: 0,
                mf_started: false,
                com_owned,
            };

            MFStartup(MF_VERSION, MFSTARTUP_LITE)
                .map_err(|e| format!("Không thể khởi tạo Media Foundation: {}", e))?;
            guard.mf_started = true;

            let url = HSTRING::from(path.as_os_str());
            let sink_writer = MFCreateSinkWriterFromURL(&url, None, None)
                .map_err(|e| format!("Không thể tạo MP3 Sink Writer: {}", e))?;

            let out_type = MFCreateMediaType()
                .map_err(|e| format!("Không thể tạo output media type: {}", e))?;
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|e| format!("Lỗi cấu hình MF_MT_MAJOR_TYPE (out): {}", e))?;
            out_type
                .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_MP3)
                .map_err(|e| format!("Lỗi cấu hình MFAudioFormat_MP3: {}", e))?;
            out_type
                .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, CHANNELS as u32)
                .map_err(|e| format!("Lỗi cấu hình số kênh MP3: {}", e))?;
            out_type
                .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, SAMPLE_RATE)
                .map_err(|e| format!("Lỗi cấu hình sample rate MP3: {}", e))?;
            out_type
                .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)
                .map_err(|e| format!("Lỗi cấu hình bitrate MP3 (192 kbps): {}", e))?;

            let stream_index = sink_writer
                .AddStream(&out_type)
                .map_err(|e| format!("Không thể thêm luồng MP3 (Windows Media Foundation): {}", e))?;

            let in_type = MFCreateMediaType()
                .map_err(|e| format!("Không thể tạo input media type: {}", e))?;
            in_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|e| format!("Lỗi cấu hình MF_MT_MAJOR_TYPE (in): {}", e))?;
            in_type
                .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
                .map_err(|e| format!("Lỗi cấu hình MFAudioFormat_PCM: {}", e))?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, CHANNELS as u32)
                .map_err(|e| format!("Lỗi cấu hình số kênh PCM: {}", e))?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, SAMPLE_RATE)
                .map_err(|e| format!("Lỗi cấu hình sample rate PCM: {}", e))?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
                .map_err(|e| format!("Lỗi cấu hình bit depth PCM: {}", e))?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, (CHANNELS * 2) as u32)
                .map_err(|e| format!("Lỗi cấu hình block alignment PCM: {}", e))?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, SAMPLE_RATE * (CHANNELS * 2) as u32)
                .map_err(|e| format!("Lỗi cấu hình byte rate PCM: {}", e))?;

            sink_writer
                .SetInputMediaType(stream_index, &in_type, None)
                .map_err(|e| format!("Không thể cấu hình đầu vào PCM cho MP3: {}", e))?;

            sink_writer
                .BeginWriting()
                .map_err(|e| format!("Không thể bắt đầu ghi MP3: {}", e))?;

            guard.sink_writer = Some(sink_writer);
            guard.stream_index = stream_index;
            Ok(guard)
        }
    }

    fn write_f32(&mut self, samples: &[f32]) -> Result<u64, String> {
        let sink_writer = self
            .sink_writer
            .as_ref()
            .ok_or_else(|| "MP3 Sink Writer đã đóng.".to_string())?;

        self.pcm_buf.clear();
        self.pcm_buf.reserve(samples.len() * 2);
        for &s in samples {
            let clamped = s.clamp(-1.0, 1.0);
            let q = (clamped * i16::MAX as f32).round() as i16;
            self.pcm_buf.extend_from_slice(&q.to_le_bytes());
        }

        let byte_len = self.pcm_buf.len() as u32;
        let frames = (samples.len() / CHANNELS as usize) as i64;
        let duration_hns = (frames * HNS_PER_SECOND) / SAMPLE_RATE as i64;

        unsafe {
            let buffer = MFCreateMemoryBuffer(byte_len)
                .map_err(|e| format!("Không thể cấp phát MF buffer: {}", e))?;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            buffer
                .Lock(&mut ptr, None, None)
                .map_err(|e| format!("Không thể khóa MF buffer: {}", e))?;
            std::ptr::copy_nonoverlapping(self.pcm_buf.as_ptr(), ptr, self.pcm_buf.len());
            let _ = buffer.Unlock();
            buffer
                .SetCurrentLength(byte_len)
                .map_err(|e| format!("Không thể đặt độ dài MF buffer: {}", e))?;

            let sample = MFCreateSample()
                .map_err(|e| format!("Không thể tạo MF sample: {}", e))?;
            sample
                .AddBuffer(&buffer)
                .map_err(|e| format!("Không thể gắn buffer vào MF sample: {}", e))?;
            sample
                .SetSampleTime(self.sample_time_hns)
                .map_err(|e| format!("Không thể đặt sample time: {}", e))?;
            sample
                .SetSampleDuration(duration_hns)
                .map_err(|e| format!("Không thể đặt sample duration: {}", e))?;

            sink_writer
                .WriteSample(self.stream_index, &sample)
                .map_err(|e| format!("Lỗi ghi mẫu MP3: {}", e))?;
        }

        self.sample_time_hns += duration_hns;
        self.bytes_written = fs::metadata(&self.path)
            .map(|m| m.len())
            .unwrap_or((self.sample_time_hns.max(0) as u64 * 24_000) / HNS_PER_SECOND as u64);
        Ok(self.bytes_written)
    }

    fn finalize(mut self) -> Result<u64, String> {
        let mut finalize_err = None;
        if let Some(sink_writer) = self.sink_writer.take() {
            unsafe {
                if let Err(e) = sink_writer.Finalize() {
                    finalize_err = Some(format!("Lỗi hoàn tất file MP3: {}", e));
                }
            }
            drop(sink_writer);
        }
        let final_size = fs::metadata(&self.path)
            .map(|m| m.len())
            .unwrap_or(self.bytes_written);
        if let Some(e) = finalize_err {
            return Err(e);
        }
        Ok(final_size)
    }
}

impl Drop for Mp3SinkWriter {
    fn drop(&mut self) {
        // Ensure IMFSinkWriter is released before MFShutdown and CoUninitialize.
        self.sink_writer.take();
        unsafe {
            if self.mf_started {
                let _ = MFShutdown();
                self.mf_started = false;
            }
            if self.com_owned {
                CoUninitialize();
                self.com_owned = false;
            }
        }
    }
}

pub enum AudioWriter {
    Wav {
        writer: hound::WavWriter<BufWriter<File>>,
        pcm_buf: Vec<i16>,
        bytes_written: u64,
    },
    Mp3(Mp3SinkWriter),
}

impl AudioWriter {
    pub fn create(format: OutputFormat, path: &Path) -> Result<Self, String> {
        match format {
            OutputFormat::Wav => {
                let spec = hound::WavSpec {
                    channels: CHANNELS,
                    sample_rate: SAMPLE_RATE,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                };
                let writer = hound::WavWriter::create(path, spec)
                    .map_err(|e| format!("Không thể tạo file WAV: {}", e))?;
                Ok(AudioWriter::Wav {
                    writer,
                    pcm_buf: Vec::new(),
                    bytes_written: 44,
                })
            }
            OutputFormat::Mp3 => Ok(AudioWriter::Mp3(Mp3SinkWriter::create(path)?)),
        }
    }

    /// Write interleaved stereo f32 samples in [-1.0, 1.0]. Returns updated total bytes written.
    pub fn write_f32(&mut self, samples: &[f32]) -> Result<u64, String> {
        if samples.is_empty() {
            return Ok(self.bytes_written());
        }

        match self {
            AudioWriter::Wav {
                writer,
                pcm_buf,
                bytes_written,
            } => {
                pcm_buf.clear();
                pcm_buf.reserve(samples.len());
                for &s in samples {
                    let clamped = s.clamp(-1.0, 1.0);
                    let q = (clamped * i16::MAX as f32).round() as i16;
                    pcm_buf.push(q);
                }
                for &q in pcm_buf.iter() {
                    writer
                        .write_sample(q)
                        .map_err(|e| format!("Lỗi ghi WAV: {}", e))?;
                }
                *bytes_written += (pcm_buf.len() * 2) as u64;
                Ok(*bytes_written)
            }
            AudioWriter::Mp3(mp3) => mp3.write_f32(samples),
        }
    }

    pub fn bytes_written(&self) -> u64 {
        match self {
            AudioWriter::Wav { bytes_written, .. } => *bytes_written,
            AudioWriter::Mp3(mp3) => mp3.bytes_written,
        }
    }

    pub fn finalize(self) -> Result<u64, String> {
        match self {
            AudioWriter::Wav {
                writer,
                bytes_written,
                ..
            } => {
                writer
                    .finalize()
                    .map_err(|e| format!("Lỗi hoàn tất file WAV: {}", e))?;
                Ok(bytes_written)
            }
            AudioWriter::Mp3(mp3) => mp3.finalize(),
        }
    }
}

fn compute_stereo_peaks(samples: &[f32]) -> (f32, f32) {
    let mut max_l = 0.0f32;
    let mut max_r = 0.0f32;
    let mut iter = samples.chunks_exact(2);
    for pair in &mut iter {
        let l = pair[0].abs();
        let r = pair[1].abs();
        if l > max_l {
            max_l = l;
        }
        if r > max_r {
            max_r = r;
        }
    }
    (max_l.min(1.0), max_r.min(1.0))
}

fn run_capture_loop(
    source: CaptureSource,
    include_mic: bool,
    format: OutputFormat,
    output_path: &Path,
    stop_flag: &Arc<AtomicBool>,
    paused_flag: &Arc<AtomicBool>,
    metrics: &Arc<RecordingMetrics>,
) -> Result<(), String> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit = hr.is_ok();

        let result = (|| -> Result<(), String> {
            let client = match source {
                CaptureSource::SystemAudio => activate_default_endpoint(eRender)?,
                CaptureSource::Process { pid } => activate_process_loopback(pid)?,
            };

            let capture = init_capture_client(&client, true)?;
            let mut writer = AudioWriter::create(format, output_path)?;

            let mic_buffer = Arc::new(Mutex::new(VecDeque::<f32>::with_capacity(8192)));
            let mic_stop = Arc::new(AtomicBool::new(false));
            let mic_handle = if include_mic {
                Some(start_mic_thread(
                    Arc::clone(&mic_stop),
                    Arc::clone(&mic_buffer),
                )?)
            } else {
                None
            };

            client
                .Start()
                .map_err(|e| format!("Không thể bắt đầu thu âm WASAPI: {}", e))?;

            let mut packet_buf: Vec<f32> = Vec::with_capacity(4096);
            let mut loop_error: Option<String> = None;

            while !stop_flag.load(Ordering::Relaxed) {
                let paused = paused_flag.load(Ordering::Relaxed);
                let mut got_packet = false;

                loop {
                    let packet_len = match capture.GetNextPacketSize() {
                        Ok(n) => n,
                        Err(e) => {
                            loop_error = Some(format!("Mất kết nối luồng âm thanh: {}", e));
                            break;
                        }
                    };
                    if packet_len == 0 {
                        break;
                    }
                    got_packet = true;

                    let mut data_ptr: *mut u8 = std::ptr::null_mut();
                    let mut num_frames: u32 = 0;
                    let mut flags: u32 = 0;

                    if let Err(e) =
                        capture.GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                    {
                        loop_error = Some(format!("Lỗi đọc bộ đệm âm thanh: {}", e));
                        break;
                    }

                    let sample_count = (num_frames as usize) * (CHANNELS as usize);
                    packet_buf.clear();
                    if (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data_ptr.is_null() {
                        packet_buf.resize(sample_count, 0.0);
                    } else {
                        let slice =
                            std::slice::from_raw_parts(data_ptr as *const f32, sample_count);
                        packet_buf.extend_from_slice(slice);
                    }

                    let _ = capture.ReleaseBuffer(num_frames);

                    if paused {
                        if include_mic {
                            if let Ok(mut q) = mic_buffer.lock() {
                                q.clear();
                            }
                        }
                        metrics.set_peaks(0.0, 0.0);
                        continue;
                    }

                    if include_mic {
                        if let Ok(mut q) = mic_buffer.lock() {
                            for s in packet_buf.iter_mut() {
                                if let Some(m) = q.pop_front() {
                                    *s = (*s + m).clamp(-1.0, 1.0);
                                }
                            }
                        }
                    }

                    let (pl, pr) = compute_stereo_peaks(&packet_buf);
                    metrics.set_peaks(pl, pr);

                    match writer.write_f32(&packet_buf) {
                        Ok(bytes) => {
                            metrics
                                .frames_recorded
                                .fetch_add(num_frames as u64, Ordering::Relaxed);
                            metrics.bytes_written.store(bytes, Ordering::Relaxed);
                        }
                        Err(e) => {
                            loop_error = Some(e);
                            break;
                        }
                    }
                }

                if loop_error.is_some() {
                    break;
                }

                if !got_packet {
                    if paused {
                        if include_mic {
                            if let Ok(mut q) = mic_buffer.lock() {
                                q.clear();
                            }
                        }
                        metrics.set_peaks(0.0, 0.0);
                    } else if include_mic {
                        // Emit buffered mic audio even when the target app is silent.
                        packet_buf.clear();
                        if let Ok(mut q) = mic_buffer.lock() {
                            let avail = (q.len() / 2) * 2;
                            if avail >= 960 {
                                packet_buf.reserve(avail);
                                for _ in 0..avail {
                                    if let Some(m) = q.pop_front() {
                                        packet_buf.push(m.clamp(-1.0, 1.0));
                                    }
                                }
                            }
                        }
                        if !packet_buf.is_empty() {
                            let (pl, pr) = compute_stereo_peaks(&packet_buf);
                            metrics.set_peaks(pl, pr);
                            let frames = (packet_buf.len() / CHANNELS as usize) as u64;
                            match writer.write_f32(&packet_buf) {
                                Ok(bytes) => {
                                    metrics
                                        .frames_recorded
                                        .fetch_add(frames, Ordering::Relaxed);
                                    metrics.bytes_written.store(bytes, Ordering::Relaxed);
                                }
                                Err(e) => {
                                    loop_error = Some(e);
                                    break;
                                }
                            }
                        } else {
                            let (pl, pr) = metrics.peaks();
                            metrics.set_peaks(pl * 0.85, pr * 0.85);
                        }
                    } else {
                        let (pl, pr) = metrics.peaks();
                        metrics.set_peaks(pl * 0.85, pr * 0.85);
                    }

                    thread::sleep(Duration::from_millis(10));
                }
            }

            let _ = client.Stop();
            mic_stop.store(true, Ordering::Relaxed);
            if let Some(h) = mic_handle {
                let _ = h.join();
            }

            let final_bytes = writer.finalize()?;
            metrics.bytes_written.store(final_bytes, Ordering::Relaxed);
            metrics.set_peaks(0.0, 0.0);

            if let Some(e) = loop_error {
                return Err(e);
            }

            Ok(())
        })();

        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    fn sine_stereo(seconds: f32, freq_hz: f32) -> Vec<f32> {
        let frames = (SAMPLE_RATE as f32 * seconds) as usize;
        let mut out = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let t = i as f32 / SAMPLE_RATE as f32;
            let sample = (2.0 * PI * freq_hz * t).sin() * 0.5;
            out.push(sample);
            out.push(sample);
        }
        out
    }

    #[test]
    fn audio_writer_creates_valid_wav() {
        let path = std::env::temp_dir().join("app_recorder_test_out.wav");
        let _ = fs::remove_file(&path);

        let mut writer = AudioWriter::create(OutputFormat::Wav, &path).expect("create wav");
        let samples = sine_stereo(0.2, 440.0);
        writer.write_f32(&samples).expect("write wav");
        let bytes = writer.finalize().expect("finalize wav");

        let data = fs::read(&path).expect("read wav");
        let _ = fs::remove_file(&path);

        assert!(bytes > 44);
        assert!(data.len() > 44);
        assert_eq!(&data[0..4], b"RIFF");
        assert_eq!(&data[8..12], b"WAVE");
    }

    #[test]
    fn audio_writer_creates_valid_mp3() {
        let path = std::env::temp_dir().join("app_recorder_test_out.mp3");
        let _ = fs::remove_file(&path);

        let mut writer = AudioWriter::create(OutputFormat::Mp3, &path).expect("create mp3");
        let samples = sine_stereo(0.2, 440.0);
        writer.write_f32(&samples).expect("write mp3");
        let bytes = writer.finalize().expect("finalize mp3");

        let data = fs::read(&path).expect("read mp3");
        let _ = fs::remove_file(&path);

        assert!(bytes > 100);
        assert!(data.len() > 100);
        // Valid MP3 frame sync (0xFF followed by 0xE0 mask) or ID3 header
        let has_sync = data.windows(2).any(|w| w[0] == 0xFF && (w[1] & 0xE0) == 0xE0);
        assert!(has_sync, "Expected valid MP3 frame sync bytes");
    }
}

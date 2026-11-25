use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow, bail, ensure};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

const SAMPLE_RATE: u32 = 16_000;
/// Samples in one millisecond of `SAMPLE_RATE` audio.
pub const SAMPLES_PER_MS: u64 = SAMPLE_RATE as u64 / 1_000;

#[derive(Clone, Debug)]
pub struct RecordedAudio {
    pub sample_count: usize,
    pub duration_ms: u64,
    pub wav_bytes: Vec<u8>,
    /// The transcription that ran while recording, if one did (`live_transcribe`).
    pub live: crate::live_transcribe::Slot,
    /// Scrawl de Nacho: la transcripción con el modelo de Handy que corrió mientras grababa.
    #[cfg(windows)]
    pub handy: crate::handy::vivo::Slot,
}

pub struct AudioRecorder {
    worker: Option<std::thread::JoinHandle<Result<()>>>,
    stop_sender: Option<std::sync::mpsc::Sender<()>>,
    samples: Arc<Mutex<Vec<f32>>>,
    error: Arc<Mutex<Option<String>>>,
    live: Option<crate::live_transcribe::Live>,
    #[cfg(windows)]
    handy: Option<crate::handy::vivo::Vivo>,
}

impl AudioRecorder {
    pub fn start() -> Result<Self> {
        Self::start_on(None)
    }

    /// Scrawl de Nacho: `point` es un punto (píxeles globales) del monitor que se graba, donde va
    /// el overlay con el texto en vivo.
    pub fn start_on(point: Option<(i32, i32)>) -> Result<Self> {
        let _ = point;
        let started = std::time::Instant::now();
        let samples = Arc::new(Mutex::new(Vec::new()));
        let error = Arc::new(Mutex::new(None));
        let (stop_sender, stop_receiver) = std::sync::mpsc::channel();
        let worker_samples = Arc::clone(&samples);
        let worker_error = Arc::clone(&error);
        let worker = std::thread::Builder::new()
            .name("scrawl-audio".into())
            .spawn(move || {
                // Depuración: un WAV de 16 kHz entra como si fuera el micrófono, en tiempo real.
                if let Some(path) = std::env::var_os("SCRAWL_AUDIO_FILE") {
                    return feed_file(&PathBuf::from(path), &worker_samples, &stop_receiver);
                }
                let stream =
                    Self::open_stream(worker_samples, worker_error).inspect_err(|error| {
                        crate::capture::scrawl_log(format!("Microphone startup failed: {error:#}"));
                    })?;
                crate::ui::start_metric("audio_ready_ms", started);
                // Stream never crosses threads. Disconnect also stops abandoned recorders.
                let _ = stop_receiver.recv();
                drop(stream);
                Ok(())
            })
            .context("Could not spawn microphone worker")?;
        let live = crate::live_transcribe::wanted()
            .then(|| crate::live_transcribe::Live::start(Arc::clone(&samples)))
            .and_then(|live| {
                live.inspect_err(|error| {
                    crate::capture::scrawl_log(format!("Live transcription: {error:#}"));
                })
                .ok()
            });
        #[cfg(windows)]
        let handy = crate::handy::vivo::Vivo::arrancar(Arc::clone(&samples), point)
            .inspect_err(|error| {
                crate::capture::scrawl_log(format!(
                    "Handy: no arranca ({error:#}); transcribe Scrawl como siempre"
                ));
            })
            .ok();
        Ok(Self {
            worker: Some(worker),
            stop_sender: Some(stop_sender),
            samples,
            error,
            live,
            #[cfg(windows)]
            handy,
        })
    }

    /// The chosen microphone (`mic`), else the macOS default. A chosen device that is missing or
    /// won't open never stops the recording.
    fn open_stream(
        samples: Arc<Mutex<Vec<f32>>>,
        error: Arc<Mutex<Option<String>>>,
    ) -> Result<cpal::Stream> {
        let choice = crate::mic::choice();
        if let Some(choice) = &choice {
            if let Some(device) = crate::mic::device(&choice.id) {
                let input = crate::mic::Input {
                    id: choice.id.clone(),
                    name: device_name(&device).unwrap_or_else(|| choice.name.clone()),
                };
                crate::mic::note_pick(&crate::mic::Pick::Chosen(&input));
                match Self::open_device(&device, samples.clone(), error.clone()) {
                    Ok(stream) => {
                        crate::capture::scrawl_log(format!("Microphone: {}", input.name));
                        return Ok(stream);
                    }
                    Err(e) => crate::capture::scrawl_log(format!(
                        "Microphone: could not open {} ({e:#}); using the default",
                        input.name
                    )),
                }
            } else {
                let default = cpal::default_host()
                    .default_input_device()
                    .and_then(|device| {
                        Some(crate::mic::Input {
                            id: device.id().ok()?.id().to_owned(),
                            name: device_name(&device)?,
                        })
                    });
                let inputs = crate::mic::Inputs {
                    default: default.as_ref().map(|d| d.id.clone()),
                    devices: default.into_iter().collect(),
                };
                crate::mic::note_pick(&crate::mic::Pick::new(Some(choice), &inputs));
            }
        }
        let device = cpal::default_host()
            .default_input_device()
            .context("No microphone is available")?;
        let stream = Self::open_device(&device, samples, error)?;
        crate::capture::scrawl_log(format!(
            "Microphone: {} (default)",
            device_name(&device).unwrap_or_default()
        ));
        Ok(stream)
    }

    fn open_device(
        device: &cpal::Device,
        samples: Arc<Mutex<Vec<f32>>>,
        error: Arc<Mutex<Option<String>>>,
    ) -> Result<cpal::Stream> {
        let supported = device.default_input_config()?;
        let config = supported.config();
        crate::capture::scrawl_log(format!(
            "Microphone: {} Hz, {} ch, {:?}",
            config.sample_rate,
            config.channels,
            supported.sample_format()
        ));
        ensure!(
            config.channels > 0 && config.sample_rate > 0,
            "Invalid microphone format"
        );
        macro_rules! stream {
            ($ty:ty) => {
                input_stream::<$ty>(&device, config, samples.clone(), error.clone())?
            };
        }
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => stream!(f32),
            cpal::SampleFormat::F64 => stream!(f64),
            cpal::SampleFormat::I8 => stream!(i8),
            cpal::SampleFormat::I16 => stream!(i16),
            cpal::SampleFormat::I24 => stream!(cpal::I24),
            cpal::SampleFormat::I32 => stream!(i32),
            cpal::SampleFormat::I64 => stream!(i64),
            cpal::SampleFormat::U8 => stream!(u8),
            cpal::SampleFormat::U16 => stream!(u16),
            cpal::SampleFormat::U24 => stream!(cpal::U24),
            cpal::SampleFormat::U32 => stream!(u32),
            cpal::SampleFormat::U64 => stream!(u64),
            format => bail!("Unsupported microphone format: {format}"),
        };
        stream.play().context("Could not start microphone")?;
        Ok(stream)
    }

    /// Scrawl de Nacho: el nivel del micrófono, para el medidor y el aviso de la píldora.
    pub fn medidor(&self) -> Medidor {
        Medidor {
            samples: Arc::clone(&self.samples),
            estado: Arc::default(),
        }
    }

    fn join_worker(&mut self) -> Result<()> {
        self.stop_sender.take();
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| anyhow!("Microphone worker panicked"))??;
        }
        Ok(())
    }

    pub fn stop(mut self) -> Result<RecordedAudio> {
        #[cfg(windows)]
        if let Some(handy) = self.handy.as_mut() {
            handy.esconder();
        }
        // Joining drops the stream and stops its callback before taking the buffer,
        // including a stop requested while the device was still being initialized.
        self.join_worker()?;
        let error = self
            .error
            .lock()
            .map_err(|_| anyhow!("Microphone error lock poisoned"))?
            .take();
        let samples_16k = std::mem::take(
            &mut *self
                .samples
                .lock()
                .map_err(|_| anyhow!("Microphone buffer lock poisoned"))?,
        );
        // An overload, or a device unplugged partway, keeps what was heard before it.
        if let Some(error) = error {
            if samples_16k.is_empty() {
                bail!("Microphone capture failed: {error}");
            }
            crate::capture::scrawl_log(format!("Microphone: {error}; keeping what it heard"));
        }
        let sample_count = samples_16k.len();
        let duration_ms = sample_count as u64 * 1_000 / SAMPLE_RATE as u64;
        let wav_bytes = encode_wav_16k(&samples_16k)?;
        Ok(RecordedAudio {
            sample_count,
            duration_ms,
            wav_bytes,
            live: crate::live_transcribe::Slot::new(self.live.take()),
            #[cfg(windows)]
            handy: crate::handy::vivo::Slot::new(self.handy.take()),
        })
    }
}

impl Drop for AudioRecorder {
    fn drop(&mut self) {
        let _ = self.join_worker();
    }
}

/// Scrawl de Nacho: por debajo de esto es silencio digital o casi (la vincha muteada o apagada
/// graba −180 o −91 dBFS; la voz de Nacho anda por −50, con picos de −25).
pub const SILENCIO_DBFS: f32 = -90.0;
/// Cuánto silencio seguido desde el arranque hace falta para avisar «no te escucho».
pub const AVISO_MS: u64 = 2_000;
const VENTANA_MEDIDOR: usize = 800; // 50 ms a 16 kHz

/// El nivel en dBFS (RMS) de `x`; −180 para silencio absoluto o nada.
pub fn rms_dbfs(x: &[f32]) -> f32 {
    if x.is_empty() {
        return -180.0;
    }
    let p = x.iter().map(|s| f64::from(*s) * f64::from(*s)).sum::<f64>() / x.len() as f64;
    (10.0 * p.max(1e-18).log10()) as f32
}

/// Mira el buffer de una grabación mientras crece: el nivel de los últimos 100 ms y si desde
/// que arrancó no llegó nada por encima de `SILENCIO_DBFS`. Se clona barato (dos `Arc`).
#[derive(Clone)]
pub struct Medidor {
    samples: Arc<Mutex<Vec<f32>>>,
    estado: Arc<Mutex<EstadoMedidor>>,
}

#[derive(Default)]
struct EstadoMedidor {
    visto: usize,
    oido: bool,
    avisando: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lectura {
    /// Nivel de los últimos 100 ms.
    pub dbfs: f32,
    /// «No te escucho»: pasaron `AVISO_MS` y todavía no llegó voz.
    pub aviso: bool,
}

impl Medidor {
    pub fn leer(&self) -> Lectura {
        let Ok(mut e) = self.estado.lock() else {
            return Lectura { dbfs: -180.0, aviso: false };
        };
        let (dbfs, n) = {
            let Ok(s) = self.samples.lock() else {
                return Lectura { dbfs: -180.0, aviso: false };
            };
            let n = s.len();
            e.visto = e.visto.min(n);
            while !e.oido && e.visto + VENTANA_MEDIDOR <= n {
                if rms_dbfs(&s[e.visto..e.visto + VENTANA_MEDIDOR]) > SILENCIO_DBFS {
                    e.oido = true;
                }
                e.visto += VENTANA_MEDIDOR;
            }
            (rms_dbfs(&s[n.saturating_sub(2 * VENTANA_MEDIDOR)..n]), n)
        };
        let aviso = aviso_microfono(e.oido, n);
        if aviso != e.avisando {
            e.avisando = aviso;
            crate::capture::scrawl_log(if aviso {
                "Micrófono: no te escucho (silencio en los primeros 2 s): aviso en la píldora"
            } else {
                "Micrófono: llegó voz, saco el aviso"
            });
        }
        Lectura { dbfs, aviso }
    }
}

/// El aviso va si pasaron `AVISO_MS` de audio y no hubo ninguna ventana de 50 ms con voz.
pub fn aviso_microfono(oido: bool, muestras: usize) -> bool {
    !oido && muestras as u64 >= AVISO_MS * u64::from(SAMPLE_RATE) / 1_000
}

/// `SCRAWL_AUDIO_FILE`: mete un WAV de 16 kHz mono en el buffer como si fuera el micrófono, de a
/// 10 ms y en tiempo real; cuando se acaba sigue con silencio hasta que se corta la grabación.
fn feed_file(
    path: &std::path::Path,
    samples: &Arc<Mutex<Vec<f32>>>,
    stop: &std::sync::mpsc::Receiver<()>,
) -> Result<()> {
    let bytes = std::fs::read(path).with_context(|| format!("SCRAWL_AUDIO_FILE {}", path.display()))?;
    let audio = decode_wav_16k(&bytes)?;
    crate::capture::scrawl_log(format!(
        "Microphone: SCRAWL_AUDIO_FILE {} ({} ms)",
        path.display(),
        audio.len() as u64 * 1000 / u64::from(SAMPLE_RATE)
    ));
    let started = std::time::Instant::now();
    let silence = [0.0_f32; 160];
    for i in 0_u64.. {
        let chunk = audio.chunks(160).nth(i as usize).unwrap_or(&silence);
        if let Ok(mut out) = samples.lock() {
            out.extend_from_slice(chunk);
        }
        let due = std::time::Duration::from_millis((i + 1) * 10);
        let wait = due.saturating_sub(started.elapsed());
        match stop.recv_timeout(wait) {
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            _ => break,
        }
    }
    Ok(())
}

fn device_name(device: &cpal::Device) -> Option<String> {
    Some(device.description().ok()?.name().to_owned())
}

fn input_stream<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    samples: Arc<Mutex<Vec<f32>>>,
    error: Arc<Mutex<Option<String>>>,
) -> Result<cpal::Stream>
where
    T: cpal::SizedSample,
    f32: cpal::FromSample<T>,
{
    let channels = usize::from(config.channels);
    let rate = config.sample_rate;
    let mut phase = 0_u32;
    let mut sum = 0.0_f64;
    Ok(device.build_input_stream::<T, _, _>(
        config,
        move |data, _| {
            let Ok(mut output) = samples.lock() else {
                return;
            };
            for frame in data.chunks_exact(channels) {
                let mono = frame
                    .iter()
                    .map(|sample| sample.to_sample::<f32>() as f64)
                    .sum::<f64>()
                    / channels as f64;
                let mono = if mono.is_finite() { mono } else { 0.0 };
                // Area averaging gives a continuous-phase downmix/decimator,
                // including non-integer ratios such as 44.1 kHz -> 16 kHz.
                let mut remaining = SAMPLE_RATE;
                while remaining > 0 {
                    let weight = remaining.min(rate - phase);
                    sum += mono * weight as f64;
                    phase += weight;
                    remaining -= weight;
                    if phase == rate {
                        output.push((sum / rate as f64) as f32);
                        phase = 0;
                        sum = 0.0;
                    }
                }
            }
        },
        move |err| {
            // A buffer under- or overrun drops a few samples; the recording goes on.
            if err.kind() == cpal::ErrorKind::Xrun {
                return;
            }
            if let Ok(mut error) = error.lock() {
                *error = Some(err.to_string());
            }
        },
        None,
    )?)
}

/// Reads a 16 kHz mono WAV (as written by `scrawl-helper audio`) back into a recording.
pub fn recorded_audio_from_wav(wav_bytes: Vec<u8>) -> Result<RecordedAudio> {
    let sample_count = wav_16k_reader(&wav_bytes)?.duration() as usize;
    Ok(RecordedAudio {
        sample_count,
        duration_ms: sample_count as u64 * 1_000 / u64::from(SAMPLE_RATE),
        wav_bytes,
        live: Default::default(),
        #[cfg(windows)]
        handy: Default::default(),
    })
}

/// Decodes a 16 kHz mono 16-bit WAV (this module's own format) into samples.
pub fn decode_wav_16k(wav_bytes: &[u8]) -> Result<Vec<f32>> {
    wav_16k_reader(wav_bytes)?
        .into_samples::<i16>()
        .map(|sample| Ok(f32::from(sample?) / 32_768.0))
        .collect()
}

/// Decodes a 16 kHz mono 16-bit WAV into its raw samples.
pub fn decode_wav_pcm16(wav_bytes: &[u8]) -> Result<Vec<i16>> {
    Ok(wav_16k_reader(wav_bytes)?
        .into_samples::<i16>()
        .collect::<Result<_, _>>()?)
}

fn wav_16k_reader(wav_bytes: &[u8]) -> Result<hound::WavReader<Cursor<&[u8]>>> {
    let reader = hound::WavReader::new(Cursor::new(wav_bytes))?;
    let spec = reader.spec();
    ensure!(
        spec.sample_rate == SAMPLE_RATE
            && spec.channels == 1
            && spec.bits_per_sample == 16
            && spec.sample_format == hound::SampleFormat::Int,
        "Expected 16 kHz mono 16-bit audio"
    );
    Ok(reader)
}

/// The window `window_rms` measures loudness over.
pub const WINDOW_MS: u64 = 50;
const ISLAND_MERGE_SILENCE_MS: u64 = 350;

/// Energy-based speech spans in milliseconds, quantized to 50 ms. These are not recognizer
/// timestamps. The speech threshold follows the recording's own noise floor (10th percentile of
/// window energy) so a quiet microphone and a noisy room both find their speech.
pub fn speech_islands(samples_16k: &[f32]) -> Vec<(u64, u64)> {
    let rms = window_rms(samples_16k);
    if rms.is_empty() {
        return Vec::new();
    }
    let duration = samples_16k.len() as u64 * 1_000 / u64::from(SAMPLE_RATE);
    islands_above(&rms, island_threshold(&rms), duration)
}

/// The level `speech_islands` counts as speech: 3x the noise floor, within 0.005..0.02.
pub fn island_threshold(rms: &[f64]) -> f64 {
    (noise_floor(rms) * 3.0).clamp(0.005, 0.02)
}

/// The RMS level of each `WINDOW_MS` window of `samples_16k` (the last one may be shorter).
pub fn window_rms(samples_16k: &[f32]) -> Vec<f64> {
    let window = (u64::from(SAMPLE_RATE) * WINDOW_MS / 1_000) as usize;
    samples_16k
        .chunks(window)
        .map(|chunk| {
            (chunk
                .iter()
                .map(|&x| {
                    if x.is_finite() {
                        f64::from(x).powi(2)
                    } else {
                        0.0
                    }
                })
                .sum::<f64>()
                / chunk.len() as f64)
                .sqrt()
        })
        .collect()
}

/// A recording's noise floor: the 10th percentile of its window levels (0 without windows).
pub fn noise_floor(rms: &[f64]) -> f64 {
    let mut sorted = rms.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len() / 10).copied().unwrap_or(0.0)
}

/// Runs of `window_rms` windows louder than `threshold`, joined across silences shorter than
/// 350 ms, in milliseconds and clamped to `duration`.
pub fn islands_above(rms: &[f64], threshold: f64, duration: u64) -> Vec<(u64, u64)> {
    let mut islands: Vec<(u64, u64)> = Vec::new();
    for (index, &level) in rms.iter().enumerate() {
        if level <= threshold {
            continue;
        }
        let start = index as u64 * WINDOW_MS;
        let end = start + WINDOW_MS;
        match islands.last_mut() {
            Some(last) if start.saturating_sub(last.1) < ISLAND_MERGE_SILENCE_MS => last.1 = end,
            _ => islands.push((start, end)),
        }
    }
    for island in &mut islands {
        island.1 = island.1.min(duration);
    }
    islands.retain(|&(a, b)| b > a);
    islands
}

/// One sample as `audio.wav` stores it.
pub fn pcm16(sample: f32) -> i16 {
    let sample = if sample.is_finite() {
        sample.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    (sample * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16
}

pub fn encode_wav_16k(samples_16k: &[f32]) -> Result<Vec<u8>> {
    let mut bytes = Cursor::new(Vec::with_capacity(44 + samples_16k.len() * 2));
    {
        let mut writer = hound::WavWriter::new(
            &mut bytes,
            hound::WavSpec {
                channels: 1,
                sample_rate: SAMPLE_RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        let mut i16_writer = writer.get_i16_writer(samples_16k.len() as u32);
        for &sample in samples_16k {
            i16_writer.write_sample(pcm16(sample));
        }
        i16_writer.flush()?;
        writer.finalize()?;
    }
    Ok(bytes.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn medidor_con(muestras: Vec<f32>) -> Medidor {
        Medidor {
            samples: Arc::new(Mutex::new(muestras)),
            estado: Arc::default(),
        }
    }

    #[test]
    fn silencio_digital_avisa_y_la_voz_lo_saca() {
        // 1 s de cero: todavía no avisa.
        let m = medidor_con(vec![0.0; 16_000]);
        assert!(!m.leer().aviso);
        // 2,5 s de cero: avisa.
        m.samples.lock().unwrap().extend(vec![0.0; 24_000]);
        let l = m.leer();
        assert!(l.aviso);
        assert!(l.dbfs <= -179.0);
        // Llega voz a −50 dBFS (como la vincha de Nacho): el aviso se va y no vuelve.
        let voz: Vec<f32> = (0..8_000).map(|i| 0.0045 * (i as f32 * 0.3).sin()).collect();
        m.samples.lock().unwrap().extend(voz);
        let l = m.leer();
        assert!(!l.aviso);
        assert!(l.dbfs > -60.0 && l.dbfs < -45.0, "{}", l.dbfs);
        m.samples.lock().unwrap().extend(vec![0.0; 48_000]);
        assert!(!m.leer().aviso, "una pausa después de hablar no avisa");
    }

    #[test]
    fn casi_silencio_avisa_y_voz_baja_no() {
        // −95 dBFS de ruido (vincha muteada que deja pasar algo): avisa.
        let casi: Vec<f32> = (0..40_000).map(|i| if i % 2 == 0 { 1.8e-5 } else { -1.8e-5 }).collect();
        assert!(medidor_con(casi).leer().aviso);
        // Voz bajísima a −70 dBFS en el primer segundo: no avisa.
        let mut baja: Vec<f32> = (0..16_000).map(|i| 3.2e-4 * (i as f32 * 0.2).sin()).collect();
        baja.extend(vec![0.0; 24_000]);
        assert!(!medidor_con(baja).leer().aviso);
    }

    #[test]
    fn el_aviso_espera_dos_segundos() {
        assert!(!aviso_microfono(false, 31_999));
        assert!(aviso_microfono(false, 32_000));
        assert!(!aviso_microfono(true, 320_000));
        assert_eq!(rms_dbfs(&[]), -180.0);
        assert!((rms_dbfs(&[0.5, -0.5]) - -6.02).abs() < 0.01);
    }
    use std::time::Duration;

    #[test]
    fn stop_joins_worker_before_reading_its_last_samples() {
        let samples = Arc::new(Mutex::new(Vec::new()));
        let output = Arc::clone(&samples);
        let (stop_sender, stop_receiver) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            // Model a final callback flushed while the worker drops its stream.
            assert!(matches!(
                stop_receiver.recv_timeout(Duration::from_secs(2)),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
            ));
            output.lock().unwrap().extend([0.1, 0.2, 0.3]);
            Ok(())
        });
        let audio = AudioRecorder {
            worker: Some(worker),
            stop_sender: Some(stop_sender),
            samples,
            error: Arc::new(Mutex::new(None)),
            live: None,
            #[cfg(windows)]
            handy: None,
        }
        .stop()
        .unwrap();
        assert_eq!(audio.sample_count, 3);
        assert_eq!(
            hound::WavReader::new(Cursor::new(audio.wav_bytes))
                .unwrap()
                .duration(),
            3
        );
    }

    #[test]
    fn a_device_lost_partway_keeps_what_it_heard() {
        let recorder = |samples: Vec<f32>| AudioRecorder {
            worker: None,
            stop_sender: None,
            samples: Arc::new(Mutex::new(samples)),
            error: Arc::new(Mutex::new(Some("Device disconnected".into()))),
            live: None,
            #[cfg(windows)]
            handy: None,
        };
        assert_eq!(recorder(vec![0.1; 160]).stop().unwrap().sample_count, 160);
        assert!(recorder(Vec::new()).stop().is_err());
    }

    #[test]
    fn stop_propagates_background_initialization_failure() {
        let recorder = AudioRecorder {
            worker: Some(std::thread::spawn(|| bail!("device unavailable"))),
            stop_sender: None,
            samples: Arc::new(Mutex::new(Vec::new())),
            error: Arc::new(Mutex::new(None)),
            live: None,
            #[cfg(windows)]
            handy: None,
        };
        assert!(
            recorder
                .stop()
                .unwrap_err()
                .to_string()
                .contains("device unavailable")
        );
    }

    #[test]
    fn speech_islands_merge_only_short_silences() {
        let mut samples = vec![0.0; 32_000];
        samples[1_600..4_800].fill(0.2); // 100..300
        samples[8_800..12_800].fill(0.2); // 550..800: merge 250 ms gap
        samples[18_400..20_800].fill(0.2); // 1150..1300: keep 350 ms gap
        assert_eq!(speech_islands(&samples), vec![(100, 800), (1_150, 1_300)]);
        assert!(speech_islands(&[0.001; 800]).is_empty());
        assert!(speech_islands(&[]).is_empty());
    }

    #[test]
    fn speech_islands_adapt_to_a_noisy_floor() {
        let mut samples: Vec<f32> = (0..32_000)
            .map(|i| if i % 2 == 0 { 0.006 } else { -0.006 })
            .collect();
        samples[8_000..16_000]
            .iter_mut()
            .for_each(|s| *s = if *s > 0.0 { 0.15 } else { -0.15 });
        assert_eq!(speech_islands(&samples), vec![(500, 1_000)]);
    }

    #[test]
    fn decoded_wav_round_trips() {
        let wav = encode_wav_16k(&[0.0, 0.5, -0.5]).unwrap();
        assert_eq!(decode_wav_16k(&wav).unwrap(), vec![0.0, 0.5, -0.5]);
        assert!(decode_wav_16k(b"nope").is_err());
    }

    #[test]
    fn wav_is_mono_16k_pcm_and_clips_safely() {
        let bytes = encode_wav_16k(&[-2.0, -0.5, 0.0, 0.5, 2.0, f32::NAN]).unwrap();
        let mut reader = hound::WavReader::new(Cursor::new(bytes)).unwrap();
        assert_eq!(reader.spec().channels, 1);
        assert_eq!(reader.spec().sample_rate, 16_000);
        assert_eq!(reader.spec().bits_per_sample, 16);
        assert_eq!(reader.spec().sample_format, hound::SampleFormat::Int);
        assert_eq!(
            reader
                .samples::<i16>()
                .collect::<std::result::Result<Vec<_>, _>>()
                .unwrap(),
            vec![-32_768, -16_384, 0, 16_384, 32_767, 0]
        );
    }
}

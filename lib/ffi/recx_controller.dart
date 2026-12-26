import 'dart:async';
import 'dart:convert';
import 'package:flutter/material.dart';
import '../theme/md3e_tokens.dart';
import 'recx_bindings.dart';

enum CaptureMode { display, window, audioOnly }

enum VideoCodec { h264, hevc, av1 }

enum ResolutionPreset { native, p1440, p1080, p720 }

enum AudioOnlyFormat { m4a, wav }

enum ColorRange { limited, full }

enum RateControlMode { vbr, cbr, quality }

enum EncoderPreset { speed, balanced, quality }

enum PreviewQuality { compressed, sharp, exact }

enum RecorderState { idle, starting, recording, paused, stopping, error }

class RecordingConfig {
  const RecordingConfig({
    this.mode = CaptureMode.display,
    this.targetId = 0,
    this.fps = 60,
    this.bitrateKbps = 8000,
    this.codec = VideoCodec.h264,
    this.resolution = ResolutionPreset.native,
    this.hardwareEncoder = true,
    this.captureCursor = true,
    this.borderlessCapture = true,
    this.recordSystemAudio = true,
    this.recordMic = false,
    this.systemAudioDeviceId = '',
    this.micDeviceId = '',
    this.systemVolume = 1.0,
    this.micVolume = 1.0,
    this.micNoiseSuppression = true,
    this.audioBitrateKbps = 192,
    this.audioOnlyFormat = AudioOnlyFormat.m4a,
    this.outputDir = '',
    this.ecoPreviewDuringRecord = false,
    this.themeSeed = 0xFF6750A4,
    this.darkMode = true,
    this.expressiveMotion = true,
    this.minimizeOnRecord = false,
    this.excludeFromCapture = true,
    this.gpuIndex = -1,
    this.colorRange = ColorRange.limited,
    this.rateControl = RateControlMode.vbr,
    this.quality = 85,
    this.keyframeIntervalSec = 2,
    this.encoderPreset = EncoderPreset.balanced,
    this.closeToTray = true,
    this.previewQuality = PreviewQuality.sharp,
    this.countdownSec = 0,
    this.hotkeyRecordVk = 0x78,
    this.hotkeyPauseVk = 0x79,
    this.hotkeyShotVk = 0x7A,
    this.separateAudioTracks = false,
    this.regionX = 0,
    this.regionY = 0,
    this.regionW = 1280,
    this.regionH = 720,
    this.experimentalMicroFmp4 = false,
    this.replayMode = false,
    this.replayBufferSec = 70,
    this.hotkeyReplayVk = 0x77,
  });

  final CaptureMode mode;
  final int targetId;
  final int fps;
  final int bitrateKbps;
  final VideoCodec codec;
  final ResolutionPreset resolution;
  final bool hardwareEncoder;
  final bool captureCursor;
  final bool borderlessCapture;
  final bool recordSystemAudio;
  final bool recordMic;
  final String systemAudioDeviceId;
  final String micDeviceId;
  final double systemVolume;
  final double micVolume;
  final bool micNoiseSuppression;
  final int audioBitrateKbps;
  final AudioOnlyFormat audioOnlyFormat;
  final String outputDir;
  final bool ecoPreviewDuringRecord;
  final int themeSeed;
  final bool darkMode;
  final bool expressiveMotion;
  final bool minimizeOnRecord;
  final bool excludeFromCapture;
  final int gpuIndex;
  final ColorRange colorRange;
  final RateControlMode rateControl;
  final int quality;
  final int keyframeIntervalSec;
  final EncoderPreset encoderPreset;
  final bool closeToTray;
  final PreviewQuality previewQuality;
  final int countdownSec;
  final int hotkeyRecordVk;
  final int hotkeyPauseVk;
  final int hotkeyShotVk;
  final bool separateAudioTracks;
  final int regionX;
  final int regionY;
  final int regionW;
  final int regionH;
  final bool experimentalMicroFmp4;
  final bool replayMode;
  final int replayBufferSec;
  final int hotkeyReplayVk;

  RecordingConfig copyWith({
    CaptureMode? mode,
    int? targetId,
    int? fps,
    int? bitrateKbps,
    VideoCodec? codec,
    ResolutionPreset? resolution,
    bool? hardwareEncoder,
    bool? captureCursor,
    bool? borderlessCapture,
    bool? recordSystemAudio,
    bool? recordMic,
    String? systemAudioDeviceId,
    String? micDeviceId,
    double? systemVolume,
    double? micVolume,
    bool? micNoiseSuppression,
    int? audioBitrateKbps,
    AudioOnlyFormat? audioOnlyFormat,
    String? outputDir,
    bool? ecoPreviewDuringRecord,
    int? themeSeed,
    bool? darkMode,
    bool? expressiveMotion,
    bool? minimizeOnRecord,
    bool? excludeFromCapture,
    int? gpuIndex,
    ColorRange? colorRange,
    RateControlMode? rateControl,
    int? quality,
    int? keyframeIntervalSec,
    EncoderPreset? encoderPreset,
    bool? closeToTray,
    PreviewQuality? previewQuality,
    int? countdownSec,
    int? hotkeyRecordVk,
    int? hotkeyPauseVk,
    int? hotkeyShotVk,
    bool? separateAudioTracks,
    int? regionX,
    int? regionY,
    int? regionW,
    int? regionH,
    bool? experimentalMicroFmp4,
    bool? replayMode,
    int? replayBufferSec,
    int? hotkeyReplayVk,
  }) {
    return RecordingConfig(
      mode: mode ?? this.mode,
      targetId: targetId ?? this.targetId,
      fps: fps ?? this.fps,
      bitrateKbps: bitrateKbps ?? this.bitrateKbps,
      codec: codec ?? this.codec,
      resolution: resolution ?? this.resolution,
      hardwareEncoder: hardwareEncoder ?? this.hardwareEncoder,
      captureCursor: captureCursor ?? this.captureCursor,
      borderlessCapture: borderlessCapture ?? this.borderlessCapture,
      recordSystemAudio: recordSystemAudio ?? this.recordSystemAudio,
      recordMic: recordMic ?? this.recordMic,
      systemAudioDeviceId: systemAudioDeviceId ?? this.systemAudioDeviceId,
      micDeviceId: micDeviceId ?? this.micDeviceId,
      systemVolume: systemVolume ?? this.systemVolume,
      micVolume: micVolume ?? this.micVolume,
      micNoiseSuppression: micNoiseSuppression ?? this.micNoiseSuppression,
      audioBitrateKbps: audioBitrateKbps ?? this.audioBitrateKbps,
      audioOnlyFormat: audioOnlyFormat ?? this.audioOnlyFormat,
      outputDir: outputDir ?? this.outputDir,
      ecoPreviewDuringRecord:
          ecoPreviewDuringRecord ?? this.ecoPreviewDuringRecord,
      themeSeed: themeSeed ?? this.themeSeed,
      darkMode: darkMode ?? this.darkMode,
      expressiveMotion: expressiveMotion ?? this.expressiveMotion,
      minimizeOnRecord: minimizeOnRecord ?? this.minimizeOnRecord,
      excludeFromCapture: excludeFromCapture ?? this.excludeFromCapture,
      gpuIndex: gpuIndex ?? this.gpuIndex,
      colorRange: colorRange ?? this.colorRange,
      rateControl: rateControl ?? this.rateControl,
      quality: quality ?? this.quality,
      keyframeIntervalSec: keyframeIntervalSec ?? this.keyframeIntervalSec,
      encoderPreset: encoderPreset ?? this.encoderPreset,
      closeToTray: closeToTray ?? this.closeToTray,
      previewQuality: previewQuality ?? this.previewQuality,
      countdownSec: countdownSec ?? this.countdownSec,
      hotkeyRecordVk: hotkeyRecordVk ?? this.hotkeyRecordVk,
      hotkeyPauseVk: hotkeyPauseVk ?? this.hotkeyPauseVk,
      hotkeyShotVk: hotkeyShotVk ?? this.hotkeyShotVk,
      separateAudioTracks: separateAudioTracks ?? this.separateAudioTracks,
      regionX: regionX ?? this.regionX,
      regionY: regionY ?? this.regionY,
      regionW: regionW ?? this.regionW,
      regionH: regionH ?? this.regionH,
      experimentalMicroFmp4:
          experimentalMicroFmp4 ?? this.experimentalMicroFmp4,
      replayMode: replayMode ?? this.replayMode,
      replayBufferSec: replayBufferSec ?? this.replayBufferSec,
      hotkeyReplayVk: hotkeyReplayVk ?? this.hotkeyReplayVk,
    );
  }

  factory RecordingConfig.fromJson(Map<String, dynamic> j) {
    return RecordingConfig(
      mode: switch (j['mode']) {
        'window' => CaptureMode.window,
        'audio_only' => CaptureMode.audioOnly,
        _ => CaptureMode.display,
      },
      targetId: (j['target_id'] as num?)?.toInt() ?? 0,
      fps: (j['fps'] as num?)?.toInt() ?? 60,
      bitrateKbps: (j['bitrate_kbps'] as num?)?.toInt() ?? 8000,
      codec: switch (j['codec']) {
        'hevc' => VideoCodec.hevc,
        'av1' => VideoCodec.av1,
        _ => VideoCodec.h264,
      },
      resolution: switch (j['resolution']) {
        'p1440' => ResolutionPreset.p1440,
        'p1080' => ResolutionPreset.p1080,
        'p720' => ResolutionPreset.p720,
        _ => ResolutionPreset.native,
      },
      hardwareEncoder: j['hardware_encoder'] as bool? ?? true,
      captureCursor: j['capture_cursor'] as bool? ?? true,
      borderlessCapture: j['borderless_capture'] as bool? ?? true,
      recordSystemAudio: j['record_system_audio'] as bool? ?? true,
      recordMic: j['record_mic'] as bool? ?? false,
      systemAudioDeviceId: j['system_audio_device_id'] as String? ?? '',
      micDeviceId: j['mic_device_id'] as String? ?? '',
      systemVolume: (j['system_volume'] as num?)?.toDouble() ?? 1.0,
      micVolume: (j['mic_volume'] as num?)?.toDouble() ?? 1.0,
      micNoiseSuppression: j['mic_noise_suppression'] as bool? ?? true,
      audioBitrateKbps: (j['audio_bitrate_kbps'] as num?)?.toInt() ?? 192,
      audioOnlyFormat: j['audio_only_format'] == 'wav'
          ? AudioOnlyFormat.wav
          : AudioOnlyFormat.m4a,
      outputDir: j['output_dir'] as String? ?? '',
      ecoPreviewDuringRecord: j['eco_preview_during_record'] as bool? ?? false,
      themeSeed: (j['theme_seed'] as num?)?.toInt() ?? 0xFF6750A4,
      darkMode: j['dark_mode'] as bool? ?? true,
      expressiveMotion: true,
      minimizeOnRecord: j['minimize_on_record'] as bool? ?? false,
      excludeFromCapture: j['exclude_from_capture'] as bool? ?? true,
      gpuIndex: (j['gpu_index'] as num?)?.toInt() ?? -1,
      colorRange:
          j['color_range'] == 'full' ? ColorRange.full : ColorRange.limited,
      rateControl: switch (j['rate_control']) {
        'cbr' => RateControlMode.cbr,
        'quality' => RateControlMode.quality,
        _ => RateControlMode.vbr,
      },
      quality: (j['quality'] as num?)?.toInt() ?? 85,
      keyframeIntervalSec:
          (j['keyframe_interval_sec'] as num?)?.toInt() ?? 2,
      encoderPreset: switch (j['encoder_preset']) {
        'speed' => EncoderPreset.speed,
        'quality' => EncoderPreset.quality,
        _ => EncoderPreset.balanced,
      },
      closeToTray: j['close_to_tray'] as bool? ?? true,
      previewQuality: switch (j['preview_quality']) {
        'compressed' => PreviewQuality.compressed,
        'exact' => PreviewQuality.exact,
        _ => PreviewQuality.sharp,
      },
      countdownSec: (j['countdown_sec'] as num?)?.toInt() ?? 0,
      hotkeyRecordVk: (j['hotkey_record_vk'] as num?)?.toInt() ?? 0x78,
      hotkeyPauseVk: (j['hotkey_pause_vk'] as num?)?.toInt() ?? 0x79,
      hotkeyShotVk: (j['hotkey_shot_vk'] as num?)?.toInt() ?? 0x7A,
      separateAudioTracks: j['separate_audio_tracks'] as bool? ?? false,
      regionX: (j['region_x'] as num?)?.toInt() ?? 0,
      regionY: (j['region_y'] as num?)?.toInt() ?? 0,
      regionW: (j['region_w'] as num?)?.toInt() ?? 1280,
      regionH: (j['region_h'] as num?)?.toInt() ?? 720,
      experimentalMicroFmp4: j['experimental_micro_fmp4'] == true,
      replayMode: j['replay_mode'] == true,
      replayBufferSec: (j['replay_buffer_sec'] as num?)?.toInt() ?? 70,
      hotkeyReplayVk: (j['hotkey_replay_vk'] as num?)?.toInt() ?? 0x77,
    );
  }

  Map<String, dynamic> toJson() => {
        'mode': switch (mode) {
          CaptureMode.display => 'display',
          CaptureMode.window => 'window',
          CaptureMode.audioOnly => 'audio_only',
        },
        'target_id': targetId,
        'fps': fps,
        'bitrate_kbps': bitrateKbps,
        'codec': codec.name,
        'resolution': switch (resolution) {
          ResolutionPreset.native => 'native',
          ResolutionPreset.p1440 => 'p1440',
          ResolutionPreset.p1080 => 'p1080',
          ResolutionPreset.p720 => 'p720',
        },
        'hardware_encoder': hardwareEncoder,
        'capture_cursor': captureCursor,
        'borderless_capture': borderlessCapture,
        'record_system_audio': recordSystemAudio,
        'record_mic': recordMic,
        'system_audio_device_id': systemAudioDeviceId,
        'mic_device_id': micDeviceId,
        'system_volume': systemVolume,
        'mic_volume': micVolume,
        'mic_noise_suppression': micNoiseSuppression,
        'audio_bitrate_kbps': audioBitrateKbps,
        'audio_only_format':
            audioOnlyFormat == AudioOnlyFormat.wav ? 'wav' : 'm4a',
        'output_dir': outputDir,
        'eco_preview_during_record': ecoPreviewDuringRecord,
        'theme_seed': themeSeed,
        'dark_mode': darkMode,
        'expressive_motion': expressiveMotion,
        'minimize_on_record': minimizeOnRecord,
        'exclude_from_capture': excludeFromCapture,
        'gpu_index': gpuIndex,
        'color_range': colorRange == ColorRange.full ? 'full' : 'limited',
        'rate_control': switch (rateControl) {
          RateControlMode.vbr => 'vbr',
          RateControlMode.cbr => 'cbr',
          RateControlMode.quality => 'quality',
        },
        'quality': quality,
        'keyframe_interval_sec': keyframeIntervalSec,
        'encoder_preset': switch (encoderPreset) {
          EncoderPreset.speed => 'speed',
          EncoderPreset.balanced => 'balanced',
          EncoderPreset.quality => 'quality',
        },
        'close_to_tray': closeToTray,
        'preview_quality': switch (previewQuality) {
          PreviewQuality.compressed => 'compressed',
          PreviewQuality.sharp => 'sharp',
          PreviewQuality.exact => 'exact',
        },
        'countdown_sec': countdownSec,
        'hotkey_record_vk': hotkeyRecordVk,
        'hotkey_pause_vk': hotkeyPauseVk,
        'hotkey_shot_vk': hotkeyShotVk,
        'separate_audio_tracks': separateAudioTracks,
        'region_x': regionX,
        'region_y': regionY,
        'region_w': regionW,
        'region_h': regionH,
        'experimental_micro_fmp4': experimentalMicroFmp4,
        'replay_mode': replayMode,
        'replay_buffer_sec': replayBufferSec,
        'hotkey_replay_vk': hotkeyReplayVk,
      };
}

class MonitorInfo {
  const MonitorInfo({
    required this.id,
    required this.name,
    required this.width,
    required this.height,
    required this.refreshHz,
    required this.isPrimary,
  });

  final int id;
  final String name;
  final int width;
  final int height;
  final int refreshHz;
  final bool isPrimary;

  factory MonitorInfo.fromJson(Map<String, dynamic> j) => MonitorInfo(
        id: (j['id'] as num?)?.toInt() ?? 0,
        name: j['name'] as String? ?? 'Монитор',
        width: (j['width'] as num?)?.toInt() ?? 1920,
        height: (j['height'] as num?)?.toInt() ?? 1080,
        refreshHz: (j['refresh_hz'] as num?)?.toInt() ?? 60,
        isPrimary: j['is_primary'] as bool? ?? false,
      );
}

class WindowInfo {
  const WindowInfo({
    required this.id,
    required this.title,
    required this.processName,
    required this.width,
    required this.height,
  });

  final int id;
  final String title;
  final String processName;
  final int width;
  final int height;

  factory WindowInfo.fromJson(Map<String, dynamic> j) => WindowInfo(
        id: (j['id'] as num?)?.toInt() ?? 0,
        title: j['title'] as String? ?? 'Окно',
        processName: j['process_name'] as String? ?? '',
        width: (j['width'] as num?)?.toInt() ?? 0,
        height: (j['height'] as num?)?.toInt() ?? 0,
      );
}

class AudioDeviceInfo {
  const AudioDeviceInfo({
    required this.id,
    required this.name,
    required this.isDefault,
  });

  final String id;
  final String name;
  final bool isDefault;

  factory AudioDeviceInfo.fromJson(Map<String, dynamic> j) => AudioDeviceInfo(
        id: j['id'] as String? ?? '',
        name: j['name'] as String? ?? 'Устройство',
        isDefault: j['is_default'] as bool? ?? false,
      );
}

class GpuAdapterInfo {
  const GpuAdapterInfo({
    required this.index,
    required this.name,
    required this.vramMb,
  });

  final int index;
  final String name;
  final int vramMb;

  factory GpuAdapterInfo.fromJson(Map<String, dynamic> j) => GpuAdapterInfo(
        index: (j['index'] as num?)?.toInt() ?? 0,
        name: j['name'] as String? ?? 'GPU',
        vramMb: (j['vram_mb'] as num?)?.toInt() ?? 0,
      );
}

class SourcesSnapshot {
  const SourcesSnapshot({
    this.monitors = const [],
    this.windows = const [],
    this.outputDevices = const [],
    this.inputDevices = const [],
    this.gpuName = '',
    this.gpuAdapters = const [],
  });

  final List<MonitorInfo> monitors;
  final List<WindowInfo> windows;
  final List<AudioDeviceInfo> outputDevices;
  final List<AudioDeviceInfo> inputDevices;
  final String gpuName;
  final List<GpuAdapterInfo> gpuAdapters;

  factory SourcesSnapshot.fromJson(Map<String, dynamic> j) => SourcesSnapshot(
        monitors: (j['monitors'] as List<dynamic>? ?? const [])
            .map((e) => MonitorInfo.fromJson(e as Map<String, dynamic>))
            .toList(),
        windows: (j['windows'] as List<dynamic>? ?? const [])
            .map((e) => WindowInfo.fromJson(e as Map<String, dynamic>))
            .toList(),
        outputDevices: (j['output_devices'] as List<dynamic>? ?? const [])
            .map((e) => AudioDeviceInfo.fromJson(e as Map<String, dynamic>))
            .toList(),
        inputDevices: (j['input_devices'] as List<dynamic>? ?? const [])
            .map((e) => AudioDeviceInfo.fromJson(e as Map<String, dynamic>))
            .toList(),
        gpuName: j['gpu_name'] as String? ?? '',
        gpuAdapters: (j['gpu_adapters'] as List<dynamic>? ?? const [])
            .map((e) => GpuAdapterInfo.fromJson(e as Map<String, dynamic>))
            .toList(),
      );
}

class TelemetrySnapshot {
  const TelemetrySnapshot({
    this.state = RecorderState.idle,
    this.elapsedMs = 0,
    this.encodedFrames = 0,
    this.droppedFrames = 0,
    this.currentFps = 0,
    this.fileSizeBytes = 0,
    this.outputPath = '',
    this.encoderLabel = '',
    this.videoWidth = 0,
    this.videoHeight = 0,
    this.systemPeak = 0,
    this.micPeak = 0,
    this.processRamMb = 0,
    this.processCpuPct = 0,
    this.diskFreeGb = 0,
    this.previewActive = false,
    this.previewWidth = 0,
    this.previewHeight = 0,
    this.lastError = '',
    this.pendingHotkey = 0,
  });

  final RecorderState state;
  final int elapsedMs;
  final int encodedFrames;
  final int droppedFrames;
  final double currentFps;
  final int fileSizeBytes;
  final String outputPath;
  final String encoderLabel;
  final int videoWidth;
  final int videoHeight;
  final double systemPeak;
  final double micPeak;
  final double processRamMb;
  final double processCpuPct;
  final double diskFreeGb;
  final bool previewActive;
  final int previewWidth;
  final int previewHeight;
  final String lastError;
  final int pendingHotkey;

  bool get isRecording => state == RecorderState.recording;
  bool get isPaused => state == RecorderState.paused;
  bool get isActive =>
      state == RecorderState.recording ||
      state == RecorderState.paused ||
      state == RecorderState.starting ||
      state == RecorderState.stopping;

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is TelemetrySnapshot &&
        other.state == state &&
        other.elapsedMs == elapsedMs &&
        other.encodedFrames == encodedFrames &&
        other.droppedFrames == droppedFrames &&
        other.currentFps == currentFps &&
        other.fileSizeBytes == fileSizeBytes &&
        other.outputPath == outputPath &&
        other.encoderLabel == encoderLabel &&
        other.videoWidth == videoWidth &&
        other.videoHeight == videoHeight &&
        other.systemPeak == systemPeak &&
        other.micPeak == micPeak &&
        other.processRamMb == processRamMb &&
        other.processCpuPct == processCpuPct &&
        other.diskFreeGb == diskFreeGb &&
        other.previewActive == previewActive &&
        other.previewWidth == previewWidth &&
        other.previewHeight == previewHeight &&
        other.lastError == lastError &&
        other.pendingHotkey == pendingHotkey;
  }

  @override
  int get hashCode => Object.hash(
        state,
        elapsedMs,
        encodedFrames,
        droppedFrames,
        currentFps,
        fileSizeBytes,
        outputPath,
        encoderLabel,
        videoWidth,
        videoHeight,
        systemPeak,
        micPeak,
        processRamMb,
        processCpuPct,
        diskFreeGb,
        previewActive,
        previewWidth,
        previewHeight,
        lastError,
        pendingHotkey,
      );

  factory TelemetrySnapshot.fromJson(Map<String, dynamic> j) =>
      TelemetrySnapshot(
        state: switch (j['state']) {
          'starting' => RecorderState.starting,
          'recording' => RecorderState.recording,
          'paused' => RecorderState.paused,
          'stopping' => RecorderState.stopping,
          'error' => RecorderState.error,
          _ => RecorderState.idle,
        },
        elapsedMs: (j['elapsed_ms'] as num?)?.toInt() ?? 0,
        encodedFrames: (j['encoded_frames'] as num?)?.toInt() ?? 0,
        droppedFrames: (j['dropped_frames'] as num?)?.toInt() ?? 0,
        currentFps: (j['current_fps'] as num?)?.toDouble() ?? 0,
        fileSizeBytes: (j['file_size_bytes'] as num?)?.toInt() ?? 0,
        outputPath: j['output_path'] as String? ?? '',
        encoderLabel: j['encoder_label'] as String? ?? '',
        videoWidth: (j['video_width'] as num?)?.toInt() ?? 0,
        videoHeight: (j['video_height'] as num?)?.toInt() ?? 0,
        systemPeak: (j['system_peak'] as num?)?.toDouble() ?? 0,
        micPeak: (j['mic_peak'] as num?)?.toDouble() ?? 0,
        processRamMb: (j['process_ram_mb'] as num?)?.toDouble() ?? 0,
        processCpuPct: (j['process_cpu_pct'] as num?)?.toDouble() ?? 0,
        diskFreeGb: (j['disk_free_gb'] as num?)?.toDouble() ?? 0,
        previewActive: j['preview_active'] as bool? ?? false,
        previewWidth: (j['preview_width'] as num?)?.toInt() ?? 0,
        previewHeight: (j['preview_height'] as num?)?.toInt() ?? 0,
        lastError: j['last_error'] as String? ?? '',
        pendingHotkey: (j['pending_hotkey'] as num?)?.toInt() ?? 0,
      );
}

class RecordingEntry {
  const RecordingEntry({
    required this.path,
    required this.filename,
    required this.extension,
    required this.sizeBytes,
    required this.modifiedEpochMs,
    required this.durationMs,
    required this.width,
    required this.height,
  });

  final String path;
  final String filename;
  final String extension;
  final int sizeBytes;
  final int modifiedEpochMs;
  final int durationMs;
  final int width;
  final int height;

  bool get isVideo => extension == 'mp4';
  bool get isAudio => extension == 'm4a' || extension == 'wav';
  bool get isImage => extension == 'png';

  factory RecordingEntry.fromJson(Map<String, dynamic> j) => RecordingEntry(
        path: j['path'] as String? ?? '',
        filename: j['filename'] as String? ?? '',
        extension: j['extension'] as String? ?? '',
        sizeBytes: (j['size_bytes'] as num?)?.toInt() ?? 0,
        modifiedEpochMs: (j['modified_epoch_ms'] as num?)?.toInt() ?? 0,
        durationMs: (j['duration_ms'] as num?)?.toInt() ?? 0,
        width: (j['width'] as num?)?.toInt() ?? 0,
        height: (j['height'] as num?)?.toInt() ?? 0,
      );
}

class RecXController extends ChangeNotifier {
  RecXController() {
    _bindings = RecXBindings.load();
    _loadInitial();
    _startPolling();
  }

  late final RecXBindings _bindings;
  Timer? _pollTimer;
  int _activeTabIndex = 0;

  RecordingConfig config = const RecordingConfig();
  SourcesSnapshot sources = const SourcesSnapshot();
  final ValueNotifier<TelemetrySnapshot> telemetryNotifier =
      ValueNotifier(const TelemetrySnapshot());
  final ValueNotifier<Md3eMotionScheme> motionSchemeNotifier =
      ValueNotifier(Md3eMotionScheme.expressive);
  TelemetrySnapshot get telemetry => telemetryNotifier.value;
  List<RecordingEntry> recordings = const [];
  int previewTextureId = -1;
  bool previewEnabled = true;
  String? toastMessage;
  int _toastCounter = 0;
  String _pendingSavedPath = '';
  bool miniMode = false;
  int countdownRemaining = 0;
  Timer? _countdownTimer;

  Md3eMotionScheme get motionScheme => Md3eMotionScheme.expressive;

  int get toastCounter => _toastCounter;

  void _loadInitial() {
    previewTextureId = _bindings.getTextureId();
    try {
      final cfgMap =
          jsonDecode(_bindings.getConfigJson()) as Map<String, dynamic>;
      config = RecordingConfig.fromJson(cfgMap);
      motionSchemeNotifier.value = motionScheme;
    } catch (e) {
      debugPrint('RecXController._loadInitial error: $e');
    }
    refreshSources(notify: false);
    refreshRecordings(notify: false);

    if (config.mode == CaptureMode.display &&
        config.targetId == 0 &&
        sources.monitors.isNotEmpty) {
      final primary = sources.monitors.firstWhere(
        (m) => m.isPrimary,
        orElse: () => sources.monitors.first,
      );
      updateConfig(config.copyWith(targetId: primary.id),
          notify: false);
    }
    notifyListeners();
  }

  void _startPolling() {
    _syncPollInterval();
  }

  int _currentPollMs = 0;
  DateTime? _miniModeHoldUntil;

  void _syncPollInterval() {
    final int targetMs = miniMode
        ? 1000
        : telemetry.isActive
            ? 80
            : 250;
    if (_currentPollMs == targetMs && _pollTimer != null) return;
    _currentPollMs = targetMs;
    _pollTimer?.cancel();
    _pollTimer = Timer.periodic(Duration(milliseconds: targetMs), (_) {
      _pollTick();
    });
  }

  void _pollTick() {
    bool shouldNotify = false;
    bool toasted = false;

    if (previewTextureId < 0) {
      final tid = _bindings.getTextureId();
      if (tid >= 0) {
        previewTextureId = tid;
        shouldNotify = true;
      }
    }

    final hold = _miniModeHoldUntil;
    if (hold == null || DateTime.now().isAfter(hold)) {
      final nativeMini = _bindings.getMiniMode();
      if (nativeMini != miniMode) {
        miniMode = nativeMini;
        shouldNotify = true;
      }
    }

    try {
      final map =
          jsonDecode(_bindings.getTelemetryJson()) as Map<String, dynamic>;
      final next = TelemetrySnapshot.fromJson(map);
      final prev = telemetry;
      final stateChanged = prev.state != next.state;
      telemetryNotifier.value = next;

      if (prev.state != RecorderState.idle &&
          prev.state != RecorderState.error &&
          next.state == RecorderState.idle) {
        refreshRecordings(notify: false);
        final saved = _pendingSavedPath.isNotEmpty
            ? _pendingSavedPath
            : next.outputPath;
        _pendingSavedPath = '';
        if (saved.isNotEmpty && next.lastError.isEmpty && !config.replayMode) {
          final name = saved.split('\\').last;
          _emitToast('Сохранено: $name');
          toasted = true;
        } else {
          shouldNotify = true;
        }
      } else if (stateChanged) {
        if (next.state == RecorderState.idle) {
          _pendingSavedPath = '';
        }
        shouldNotify = true;
      }

      if (next.lastError.isNotEmpty && next.lastError != prev.lastError) {
        _pendingSavedPath = '';
        _emitToast(next.lastError);
        toasted = true;
      }

      if (shouldNotify && !toasted) {
        notifyListeners();
      }
      _syncPollInterval();

      if (next.pendingHotkey == 1) {
        Future.microtask(toggleRecording);
      } else if (next.pendingHotkey == 2 && next.isActive) {
        Future.microtask(togglePause);
      } else if (next.pendingHotkey == 3) {
        Future.microtask(takeScreenshot);
      } else if (next.pendingHotkey == 4 && next.isActive) {
        Future.microtask(saveReplay);
      }
    } catch (_) {
      if (shouldNotify) {
        notifyListeners();
      }
      _syncPollInterval();
    }
  }

  void setActiveTab(int index) {
    if (_activeTabIndex == index) return;
    _activeTabIndex = index;
    if (index == 1) {
      refreshRecordings(notify: false);
    }
    _bindings.setPreviewEnabled(previewEnabled && index == 0);
    notifyListeners();
  }

  void togglePreviewEnabled() {
    previewEnabled = !previewEnabled;
    _bindings.setPreviewEnabled(previewEnabled && _activeTabIndex == 0);
    notifyListeners();
  }

  void refreshSources({bool notify = true}) {
    try {
      final map =
          jsonDecode(_bindings.getSourcesJson()) as Map<String, dynamic>;
      sources = SourcesSnapshot.fromJson(map);
      if (config.mode == CaptureMode.window &&
          sources.windows.isNotEmpty &&
          !sources.windows.any((w) => w.id == config.targetId)) {
        updateConfig(
          config.copyWith(targetId: sources.windows.first.id),
          notify: false,
        );
      } else if (config.mode == CaptureMode.display &&
          sources.monitors.isNotEmpty &&
          !sources.monitors.any((m) => m.id == config.targetId)) {
        final primary = sources.monitors.firstWhere(
          (m) => m.isPrimary,
          orElse: () => sources.monitors.first,
        );
        updateConfig(
          config.copyWith(targetId: primary.id),
          notify: false,
        );
      }
      if (notify) notifyListeners();
    } catch (e) {
      debugPrint('RecXController.refreshSources error: $e');
    }
  }

  void refreshRecordings({bool notify = true}) {
    try {
      final list = jsonDecode(_bindings.listRecordingsJson()) as List<dynamic>;
      recordings = list
          .map((e) => RecordingEntry.fromJson(e as Map<String, dynamic>))
          .toList();
      if (notify) notifyListeners();
    } catch (e) {
      debugPrint('RecXController.refreshRecordings error: $e');
    }
  }

  void updateConfig(RecordingConfig next, {bool notify = true}) {
    if (_bindings.setConfigJson(jsonEncode(next.toJson()))) {
      config = next;
      motionSchemeNotifier.value = motionScheme;
      if (notify) notifyListeners();
    } else {
      _emitToast('Не удалось сохранить настройки');
    }
  }

  void setMode(CaptureMode mode, {bool? replayMode}) {
    int targetId = config.targetId;
    if (config.mode != mode) {
      if (mode == CaptureMode.display) {
        if (sources.monitors.isNotEmpty) {
          targetId = sources.monitors
              .firstWhere(
                (m) => m.isPrimary,
                orElse: () => sources.monitors.first,
              )
              .id;
        } else {
          targetId = 0;
        }
      } else if (mode == CaptureMode.window) {
        refreshSources(notify: false);
        targetId = sources.windows.isNotEmpty ? sources.windows.first.id : 0;
      }
    }
    updateConfig(
      config.copyWith(
        mode: mode,
        targetId: targetId,
        replayMode: replayMode ?? config.replayMode,
      ),
    );
  }

  void toggleRecording() {
    if (_countdownTimer != null) {
      _cancelCountdown();
      return;
    }
    if (telemetry.isActive) {
      stopRecording();
    } else {
      startRecording();
    }
  }

  void _cancelCountdown() {
    _countdownTimer?.cancel();
    _countdownTimer = null;
    countdownRemaining = 0;
    notifyListeners();
  }

  void startRecording() {
    if (config.countdownSec > 0 && _countdownTimer == null) {
      countdownRemaining = config.countdownSec;
      notifyListeners();
      _countdownTimer = Timer.periodic(const Duration(seconds: 1), (t) {
        if (countdownRemaining <= 1) {
          t.cancel();
          _countdownTimer = null;
          countdownRemaining = 0;
          _startRecordingImmediate();
        } else {
          countdownRemaining--;
          notifyListeners();
        }
      });
      return;
    }
    _startRecordingImmediate();
  }

  void _startRecordingImmediate() {
    if (config.mode == CaptureMode.window && config.targetId == 0) {
      refreshSources(notify: false);
      if (sources.windows.isEmpty) {
        _emitToast('Нет доступных окон для захвата');
        return;
      }
      updateConfig(config.copyWith(targetId: sources.windows.first.id),
          notify: false);
    }
    try {
      final resp =
          jsonDecode(_bindings.startRecordingJson()) as Map<String, dynamic>;
      if (resp['ok'] == true) {
        if (config.minimizeOnRecord &&
            config.mode != CaptureMode.audioOnly &&
            !miniMode) {
          toggleMiniMode();
        }
      } else {
        _emitToast(resp['error'] as String? ?? 'Не удалось начать запись');
      }
    } catch (e) {
      _emitToast('Ошибка запуска: $e');
    }
    notifyListeners();
    _pollTick();
  }

  void togglePause() {
    if (!telemetry.isActive) return;
    _bindings.pauseRecording(!telemetry.isPaused);
    _pollTick();
  }

  void stopRecording() {
    if (telemetry.state == RecorderState.stopping ||
        telemetry.state == RecorderState.idle) {
      return;
    }
    _pendingSavedPath = _bindings.stopRecording();
    final cur = telemetry;
    telemetryNotifier.value = TelemetrySnapshot(
      state: RecorderState.stopping,
      elapsedMs: cur.elapsedMs,
      encodedFrames: cur.encodedFrames,
      droppedFrames: cur.droppedFrames,
      currentFps: cur.currentFps,
      fileSizeBytes: cur.fileSizeBytes,
      outputPath: cur.outputPath,
      encoderLabel: cur.encoderLabel,
      videoWidth: cur.videoWidth,
      videoHeight: cur.videoHeight,
      systemPeak: cur.systemPeak,
      micPeak: cur.micPeak,
      processRamMb: cur.processRamMb,
      processCpuPct: cur.processCpuPct,
      diskFreeGb: cur.diskFreeGb,
      previewActive: cur.previewActive,
      previewWidth: cur.previewWidth,
      previewHeight: cur.previewHeight,
      lastError: cur.lastError,
      pendingHotkey: cur.pendingHotkey,
    );
    notifyListeners();
    _pollTick();
  }

  String getThumbnailPath(String path) => _bindings.getThumbnailPath(path);

  bool playerOpen(String path) {
    _bindings.setPreviewEnabled(false);
    return _bindings.playerOpen(path);
  }

  bool playerTogglePause() => _bindings.playerTogglePause();
  void playerSeek(int posMs) => _bindings.playerSeek(posMs);
  bool playerSetMuted(bool muted) => _bindings.playerSetMuted(muted);
  double playerSetSpeed(double speed) => _bindings.playerSetSpeed(speed);

  void playerStepFrame() => _bindings.playerStepFrame();

  void playerSnapshotPng() {
    final dir = config.outputDir;
    if (dir.isEmpty) {
      _emitToast('Папка сохранения не выбрана');
      return;
    }
    try {
      final resp =
          jsonDecode(_bindings.playerSnapshotPngJson(dir)) as Map<String, dynamic>;
      if (resp['ok'] == true) {
        _emitToast('Кадр сохранён (PNG)');
        refreshRecordings(notify: true);
      } else {
        _emitToast(resp['error'] as String? ?? 'Не удалось сохранить кадр');
      }
    } catch (_) {
      _emitToast('Не удалось сохранить кадр');
    }
  }

  void copyFileToClipboard(String path) {
    if (_bindings.copyFileToClipboard(path)) {
      _emitToast('Файл скопирован в буфер');
    } else {
      _emitToast('Не удалось скопировать файл');
    }
  }

  void playerStop() {
    _bindings.playerStop();
    _bindings.setPreviewEnabled(previewEnabled && _activeTabIndex == 0);
  }

  Map<String, dynamic> playerState() {
    try {
      return jsonDecode(_bindings.playerStateJson()) as Map<String, dynamic>;
    } catch (_) {
      return const {};
    }
  }

  void trimRecording(RecordingEntry entry, int startMs, int endMs) {
    try {
      final resp = jsonDecode(
              _bindings.trimRecordingJson(entry.path, startMs, endMs))
          as Map<String, dynamic>;
      if (resp['ok'] == true) {
        final path = resp['path'] as String? ?? '';
        final name = path.split('\\').last;
        _emitToast('Обрезано: $name');
        refreshRecordings(notify: false);
      } else {
        _emitToast(resp['error'] as String? ?? 'Ошибка обрезки');
      }
    } catch (e) {
      debugPrint('RecXController.trimRecording error: $e');
      _emitToast('Ошибка обрезки');
    }
  }

  void saveReplay() {
    try {
      final resp =
          jsonDecode(_bindings.saveReplayJson()) as Map<String, dynamic>;
      if (resp['ok'] == true) {
        final path = resp['path'] as String? ?? '';
        final name = path.split('\\').last;
        _emitToast('Момент сохранён: $name');
        refreshRecordings(notify: false);
      } else {
        _emitToast(resp['error'] as String? ?? 'Ошибка сохранения момента');
      }
    } catch (e) {
      debugPrint('RecXController.saveReplay error: $e');
      _emitToast('Ошибка сохранения момента');
    }
  }

  void takeScreenshot() {
    try {
      final resp =
          jsonDecode(_bindings.takeScreenshotJson()) as Map<String, dynamic>;
      if (resp['ok'] == true) {
        final path = resp['path'] as String? ?? '';
        final name = path.split('\\').last;
        _emitToast('Скриншот (в буфере): $name');
        refreshRecordings(notify: false);
      } else {
        _emitToast(resp['error'] as String? ?? 'Ошибка скриншота');
      }
    } catch (e) {
      debugPrint('RecXController.takeScreenshot error: $e');
      _emitToast('Ошибка скриншота');
    }
  }

  void pickOutputFolder() {
    final chosen = _bindings.pickOutputFolder();
    if (chosen.isNotEmpty) {
      updateConfig(config.copyWith(outputDir: chosen));
      refreshRecordings();
    }
  }

  void openOutputFolder() {
    if (!_bindings.openPath(config.outputDir)) {
      _emitToast('Не удалось открыть папку');
    }
  }

  void openFile(String path) {
    if (!_bindings.openPath(path)) {
      _emitToast('Не удалось открыть файл');
    }
  }

  void revealInExplorer(String path) {
    if (!_bindings.revealInExplorer(path)) {
      _emitToast('Не удалось показать файл в проводнике');
    }
  }

  String? renameRecording(RecordingEntry entry, String newName) {
    try {
      final resp =
          jsonDecode(_bindings.renameRecordingJson(entry.path, newName))
              as Map<String, dynamic>;
      if (resp['ok'] == true) {
        final newPath = resp['path'] as String? ?? '';
        final name = newPath.isNotEmpty ? newPath.split('\\').last : newName;
        _emitToast('Переименовано: $name');
        refreshRecordings(notify: false);
        return newPath.isNotEmpty ? newPath : null;
      } else {
        _emitToast(resp['error'] as String? ?? 'Ошибка переименования');
        return null;
      }
    } catch (e) {
      debugPrint('RecXController.renameRecording error: $e');
      _emitToast('Ошибка переименования');
      return null;
    }
  }

  void deleteRecording(RecordingEntry entry) {
    if (_bindings.deleteRecording(entry.path)) {
      refreshRecordings(notify: false);
      _emitToast('Удалено: ${entry.filename}');
    } else {
      _emitToast('Не удалось удалить: ${entry.filename}');
    }
  }

  void windowMinimize() => _bindings.windowAction(1);
  void windowToggleMaximize() => _bindings.windowAction(2);
  void windowClose() => _bindings.windowAction(3);
  void windowStartDrag() => _bindings.windowAction(4);
  void toggleMiniMode() {
    miniMode = !miniMode;
    _miniModeHoldUntil = DateTime.now().add(const Duration(milliseconds: 350));
    _bindings.windowAction(miniMode ? 5 : 6);
    _syncPollInterval();
    notifyListeners();
  }
  void forceQuit() => _bindings.windowAction(7);

  void _emitToast(String msg) {
    toastMessage = msg;
    _toastCounter++;
    notifyListeners();
  }

  @override
  void dispose() {
    _countdownTimer?.cancel();
    _pollTimer?.cancel();
    _bindings.shutdown();
    telemetryNotifier.dispose();
    motionSchemeNotifier.dispose();
    super.dispose();
  }
}

String formatDurationMs(int ms) {
  final totalSec = ms ~/ 1000;
  final hours = totalSec ~/ 3600;
  final mins = (totalSec % 3600) ~/ 60;
  final secs = totalSec % 60;
  String two(int n) => n.toString().padLeft(2, '0');
  if (hours > 0) {
    return '${two(hours)}:${two(mins)}:${two(secs)}';
  }
  return '${two(mins)}:${two(secs)}';
}

String formatBytes(int bytes) {
  if (bytes < 1024) return '$bytes Б';
  if (bytes < 1024 * 1024) return '${(bytes / 1024).toStringAsFixed(1)} КБ';
  if (bytes < 1024 * 1024 * 1024) {
    return '${(bytes / (1024 * 1024)).toStringAsFixed(1)} МБ';
  }
  return '${(bytes / (1024 * 1024 * 1024)).toStringAsFixed(2)} ГБ';
}

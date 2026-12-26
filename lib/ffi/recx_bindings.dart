import 'dart:ffi' as ffi;
import 'dart:io';
import 'package:ffi/ffi.dart';

typedef _InitNative = ffi.Int32 Function();
typedef _InitDart = int Function();

typedef _VoidNative = ffi.Void Function();
typedef _VoidDart = void Function();

typedef _FreeStrNative = ffi.Void Function(ffi.Pointer<Utf8>);
typedef _FreeStrDart = void Function(ffi.Pointer<Utf8>);

typedef _GetI64Native = ffi.Int64 Function();
typedef _GetI64Dart = int Function();

typedef _GetStrNative = ffi.Pointer<Utf8> Function();
typedef _GetStrDart = ffi.Pointer<Utf8> Function();

typedef _StrToI32Native = ffi.Int32 Function(ffi.Pointer<Utf8>);
typedef _StrToI32Dart = int Function(ffi.Pointer<Utf8>);

typedef _I32ToVoidNative = ffi.Void Function(ffi.Int32);
typedef _I32ToVoidDart = void Function(int);

typedef _I32ToI32Native = ffi.Int32 Function(ffi.Int32);
typedef _I32ToI32Dart = int Function(int);

typedef _TrimNative = ffi.Pointer<Utf8> Function(
    ffi.Pointer<Utf8>, ffi.Uint64, ffi.Uint64);
typedef _TrimDart = ffi.Pointer<Utf8> Function(ffi.Pointer<Utf8>, int, int);

typedef _StrToStrNative = ffi.Pointer<Utf8> Function(ffi.Pointer<Utf8>);
typedef _StrToStrDart = ffi.Pointer<Utf8> Function(ffi.Pointer<Utf8>);

typedef _U64ToVoidNative = ffi.Void Function(ffi.Uint64);
typedef _U64ToVoidDart = void Function(int);

typedef _F32ToF32Native = ffi.Float Function(ffi.Float);
typedef _F32ToF32Dart = double Function(double);

typedef _StrStrToStrNative = ffi.Pointer<Utf8> Function(
    ffi.Pointer<Utf8>, ffi.Pointer<Utf8>);
typedef _StrStrToStrDart = ffi.Pointer<Utf8> Function(
    ffi.Pointer<Utf8>, ffi.Pointer<Utf8>);

class RecXBindings {
  RecXBindings._(this._lib) {
    _init = _lib.lookupFunction<_InitNative, _InitDart>('recx_init');
    _shutdown = _lib.lookupFunction<_VoidNative, _VoidDart>('recx_shutdown');
    _freeString =
        _lib.lookupFunction<_FreeStrNative, _FreeStrDart>('recx_free_string');
    _getTextureId = _lib
        .lookupFunction<_GetI64Native, _GetI64Dart>('recx_get_texture_id');
    _getSourcesJson = _lib
        .lookupFunction<_GetStrNative, _GetStrDart>('recx_get_sources_json');
    _getConfigJson = _lib
        .lookupFunction<_GetStrNative, _GetStrDart>('recx_get_config_json');
    _setConfigJson = _lib
        .lookupFunction<_StrToI32Native, _StrToI32Dart>('recx_set_config_json');
    _setPreviewEnabled = _lib.lookupFunction<_I32ToVoidNative, _I32ToVoidDart>(
        'recx_set_preview_enabled');
    _setWindowVisible = _lib.lookupFunction<_I32ToVoidNative, _I32ToVoidDart>(
        'recx_set_window_visible');
    _startRecording = _lib
        .lookupFunction<_GetStrNative, _GetStrDart>('recx_start_recording');
    _pauseRecording = _lib
        .lookupFunction<_I32ToI32Native, _I32ToI32Dart>('recx_pause_recording');
    _stopRecording = _lib
        .lookupFunction<_GetStrNative, _GetStrDart>('recx_stop_recording');
    _takeScreenshot = _lib
        .lookupFunction<_GetStrNative, _GetStrDart>('recx_take_screenshot');
    _saveReplay =
        _lib.lookupFunction<_GetStrNative, _GetStrDart>('recx_save_replay');
    _trimRecording =
        _lib.lookupFunction<_TrimNative, _TrimDart>('recx_trim_recording');
    _getThumbnailPath = _lib.lookupFunction<_StrToStrNative, _StrToStrDart>(
        'recx_get_thumbnail_path');
    _playerOpen =
        _lib.lookupFunction<_StrToI32Native, _StrToI32Dart>('recx_player_open');
    _playerTogglePause = _lib
        .lookupFunction<_InitNative, _InitDart>('recx_player_toggle_pause');
    _playerSeek =
        _lib.lookupFunction<_U64ToVoidNative, _U64ToVoidDart>('recx_player_seek');
    _playerStepFrame = _lib
        .lookupFunction<_VoidNative, _VoidDart>('recx_player_step_frame');
    _playerSnapshotPng = _lib.lookupFunction<_StrToStrNative, _StrToStrDart>(
        'recx_player_snapshot_png');
    _copyFileToClipboard = _lib.lookupFunction<_StrToI32Native, _StrToI32Dart>(
        'recx_copy_file_to_clipboard');
    _playerStop =
        _lib.lookupFunction<_VoidNative, _VoidDart>('recx_player_stop');
    _playerStateJson = _lib
        .lookupFunction<_GetStrNative, _GetStrDart>('recx_player_state_json');
    _playerSetMuted = _lib
        .lookupFunction<_I32ToI32Native, _I32ToI32Dart>('recx_player_set_muted');
    _playerSetSpeed = _lib
        .lookupFunction<_F32ToF32Native, _F32ToF32Dart>('recx_player_set_speed');
    _renameRecording = _lib.lookupFunction<_StrStrToStrNative,
        _StrStrToStrDart>('recx_rename_recording');
    _getTelemetryJson = _lib
        .lookupFunction<_GetStrNative, _GetStrDart>('recx_get_telemetry_json');
    _listRecordingsJson = _lib.lookupFunction<_GetStrNative, _GetStrDart>(
        'recx_list_recordings_json');
    _openPath =
        _lib.lookupFunction<_StrToI32Native, _StrToI32Dart>('recx_open_path');
    _revealInExplorer = _lib.lookupFunction<_StrToI32Native, _StrToI32Dart>(
        'recx_reveal_in_explorer');
    _deleteRecording = _lib.lookupFunction<_StrToI32Native, _StrToI32Dart>(
        'recx_delete_recording');
    _pickOutputFolder = _lib
        .lookupFunction<_GetStrNative, _GetStrDart>('recx_pick_output_folder');
    _windowAction = _lib
        .lookupFunction<_I32ToVoidNative, _I32ToVoidDart>('recx_window_action');
    _getMiniMode =
        _lib.lookupFunction<_InitNative, _InitDart>('recx_get_mini_mode');
    _setMiniMode = _lib
        .lookupFunction<_I32ToVoidNative, _I32ToVoidDart>('recx_set_mini_mode');
  }

  static RecXBindings? _instance;

  static RecXBindings load() {
    if (_instance != null) return _instance!;
    final exeDir = File(Platform.resolvedExecutable).parent.path;
    final candidates = [
      '$exeDir\\recx_engine.dll',
      'recx_engine.dll',
    ];
    ffi.DynamicLibrary? lib;
    Object? lastErr;
    for (final path in candidates) {
      try {
        lib = ffi.DynamicLibrary.open(path);
        break;
      } catch (e) {
        lastErr = e;
      }
    }
    if (lib == null) {
      throw StateError('Не удалось загрузить recx_engine.dll: $lastErr');
    }
    final bindings = RecXBindings._(lib);
    bindings._init();
    _instance = bindings;
    return bindings;
  }

  final ffi.DynamicLibrary _lib;
  late final _InitDart _init;
  late final _VoidDart _shutdown;
  late final _FreeStrDart _freeString;
  late final _GetI64Dart _getTextureId;
  late final _GetStrDart _getSourcesJson;
  late final _GetStrDart _getConfigJson;
  late final _StrToI32Dart _setConfigJson;
  late final _I32ToVoidDart _setPreviewEnabled;
  late final _I32ToVoidDart _setWindowVisible;
  late final _GetStrDart _startRecording;
  late final _I32ToI32Dart _pauseRecording;
  late final _GetStrDart _stopRecording;
  late final _GetStrDart _takeScreenshot;
  late final _GetStrDart _saveReplay;
  late final _TrimDart _trimRecording;
  late final _StrToStrDart _getThumbnailPath;
  late final _StrToI32Dart _playerOpen;
  late final _InitDart _playerTogglePause;
  late final _U64ToVoidDart _playerSeek;
  late final _VoidDart _playerStepFrame;
  late final _StrToStrDart _playerSnapshotPng;
  late final _StrToI32Dart _copyFileToClipboard;
  late final _VoidDart _playerStop;
  late final _GetStrDart _playerStateJson;
  late final _I32ToI32Dart _playerSetMuted;
  late final _F32ToF32Dart _playerSetSpeed;
  late final _StrStrToStrDart _renameRecording;
  late final _GetStrDart _getTelemetryJson;
  late final _GetStrDart _listRecordingsJson;
  late final _StrToI32Dart _openPath;
  late final _StrToI32Dart _revealInExplorer;
  late final _StrToI32Dart _deleteRecording;
  late final _GetStrDart _pickOutputFolder;
  late final _I32ToVoidDart _windowAction;
  late final _InitDart _getMiniMode;
  late final _I32ToVoidDart _setMiniMode;

  String _takeString(ffi.Pointer<Utf8> ptr) {
    if (ptr == ffi.nullptr) return '';
    try {
      return ptr.toDartString();
    } finally {
      _freeString(ptr);
    }
  }

  int _passString(String s, _StrToI32Dart fn) {
    final ptr = s.toNativeUtf8();
    try {
      return fn(ptr);
    } finally {
      malloc.free(ptr);
    }
  }

  void shutdown() {
    _shutdown();
    _instance = null;
  }
  int getTextureId() => _getTextureId();
  String getSourcesJson() => _takeString(_getSourcesJson());
  String getConfigJson() => _takeString(_getConfigJson());
  bool setConfigJson(String json) => _passString(json, _setConfigJson) != 0;
  void setPreviewEnabled(bool enabled) => _setPreviewEnabled(enabled ? 1 : 0);
  void setWindowVisible(bool visible) => _setWindowVisible(visible ? 1 : 0);
  String startRecordingJson() => _takeString(_startRecording());
  bool pauseRecording(bool paused) => _pauseRecording(paused ? 1 : 0) != 0;
  String stopRecording() => _takeString(_stopRecording());
  String takeScreenshotJson() => _takeString(_takeScreenshot());
  String saveReplayJson() => _takeString(_saveReplay());
  String trimRecordingJson(String path, int startMs, int endMs) {
    final ptr = path.toNativeUtf8();
    try {
      return _takeString(_trimRecording(ptr, startMs, endMs));
    } finally {
      malloc.free(ptr);
    }
  }

  String getThumbnailPath(String path) {
    final ptr = path.toNativeUtf8();
    try {
      return _takeString(_getThumbnailPath(ptr));
    } finally {
      malloc.free(ptr);
    }
  }

  bool playerOpen(String path) => _passString(path, _playerOpen) != 0;
  bool playerTogglePause() => _playerTogglePause() != 0;
  void playerSeek(int posMs) => _playerSeek(posMs);
  void playerStepFrame() => _playerStepFrame();
  String playerSnapshotPngJson(String outDir) {
    final ptr = outDir.toNativeUtf8();
    try {
      return _takeString(_playerSnapshotPng(ptr));
    } finally {
      malloc.free(ptr);
    }
  }
  bool copyFileToClipboard(String path) =>
      _passString(path, _copyFileToClipboard) != 0;
  void playerStop() => _playerStop();
  String playerStateJson() => _takeString(_playerStateJson());
  bool playerSetMuted(bool muted) => _playerSetMuted(muted ? 1 : 0) != 0;
  double playerSetSpeed(double speed) => _playerSetSpeed(speed);
  String renameRecordingJson(String path, String newName) {
    final pathPtr = path.toNativeUtf8();
    final namePtr = newName.toNativeUtf8();
    try {
      return _takeString(_renameRecording(pathPtr, namePtr));
    } finally {
      malloc.free(pathPtr);
      malloc.free(namePtr);
    }
  }
  String getTelemetryJson() => _takeString(_getTelemetryJson());
  String listRecordingsJson() => _takeString(_listRecordingsJson());
  bool openPath(String path) => _passString(path, _openPath) != 0;
  bool revealInExplorer(String path) =>
      _passString(path, _revealInExplorer) != 0;
  bool deleteRecording(String path) =>
      _passString(path, _deleteRecording) != 0;
  String pickOutputFolder() => _takeString(_pickOutputFolder());
  void windowAction(int action) => _windowAction(action);
  bool getMiniMode() => _getMiniMode() != 0;
  void setMiniMode(bool enabled) => _setMiniMode(enabled ? 1 : 0);
}

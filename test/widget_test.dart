import 'package:flutter_test/flutter_test.dart';
import 'package:recx/ffi/recx_controller.dart';
import 'package:recx/theme/md3e_tokens.dart';

void main() {
  test('MD3E optical nested corner radius calculation', () {
    expect(Md3eRadius.nested(28, 12), 16);
    expect(Md3eRadius.nested(48, 14), 34);
    expect(Md3eRadius.nested(8, 16), 0);
  });

  test('Duration and byte formatters', () {
    expect(formatDurationMs(0), '00:00');
    expect(formatDurationMs(65000), '01:05');
    expect(formatDurationMs(3661000), '01:01:01');
    expect(formatBytes(1024 * 1024 * 12), '12.0 МБ');
  });

  test('RecordingConfig JSON round-trip preserves all fields', () {
    const cfg = RecordingConfig(
      mode: CaptureMode.window,
      targetId: 42,
      fps: 120,
      bitrateKbps: 12000,
      codec: VideoCodec.av1,
      resolution: ResolutionPreset.p1440,
      micNoiseSuppression: false,
      minimizeOnRecord: true,
      hotkeyRecordVk: 0x70,
      hotkeyPauseVk: 0x71,
      hotkeyShotVk: 0x72,
      separateAudioTracks: true,
      regionX: 100,
      regionY: 200,
      regionW: 800,
      regionH: 600,
    );
    final restored = RecordingConfig.fromJson(cfg.toJson());
    expect(restored.mode, CaptureMode.window);
    expect(restored.targetId, 42);
    expect(restored.fps, 120);
    expect(restored.bitrateKbps, 12000);
    expect(restored.codec, VideoCodec.av1);
    expect(restored.resolution, ResolutionPreset.p1440);
    expect(restored.micNoiseSuppression, false);
    expect(restored.minimizeOnRecord, true);
    expect(restored.hotkeyRecordVk, 0x70);
    expect(restored.hotkeyPauseVk, 0x71);
    expect(restored.hotkeyShotVk, 0x72);
    expect(restored.separateAudioTracks, true);
    expect(restored.regionX, 100);
    expect(restored.regionY, 200);
    expect(restored.regionW, 800);
    expect(restored.regionH, 600);
  });
}

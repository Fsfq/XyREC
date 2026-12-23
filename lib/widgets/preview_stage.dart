import 'dart:math' as math;
import 'package:flutter/material.dart';
import '../ffi/recx_controller.dart';
import '../theme/md3e_tokens.dart';

class PreviewStage extends StatelessWidget {
  const PreviewStage({
    super.key,
    required this.controller,
  });

  final RecXController controller;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final cfg = controller.config;

    return ValueListenableBuilder<TelemetrySnapshot>(
      valueListenable: controller.telemetryNotifier,
      builder: (context, tel, _) {
        final bool isAudioMode = cfg.mode == CaptureMode.audioOnly;
        final bool isEcoPaused =
            tel.isActive && cfg.ecoPreviewDuringRecord && !isAudioMode;
        final bool hasTexture = controller.previewTextureId >= 0 &&
            tel.previewActive &&
            tel.previewWidth > 0 &&
            tel.previewHeight > 0 &&
            !isAudioMode &&
            !isEcoPaused &&
            controller.previewEnabled;

        return Container(
          decoration: BoxDecoration(
            color: cs.surface,
            borderRadius: BorderRadius.circular(Md3eRadius.medium),
            border: Border.all(
              color: tel.isRecording ? cs.error : cs.outlineVariant,
              width: 1,
            ),
          ),
          clipBehavior: Clip.antiAlias,
          child: AnimatedSwitcher(
            duration: const Duration(milliseconds: 200),
            switchInCurve: Curves.easeOutCubic,
            switchOutCurve: Curves.easeInCubic,
            child: KeyedSubtree(
              key: ValueKey(
                  '${cfg.mode}_${isEcoPaused}_${controller.previewEnabled}_$hasTexture'),
              child: isAudioMode
                  ? _AudioWaveformStage(
                      systemPeak: tel.systemPeak,
                      micPeak: tel.micPeak,
                      isRecording: tel.isRecording,
                      elapsedMs: tel.elapsedMs,
                      formatLabel: cfg.audioOnlyFormat == AudioOnlyFormat.wav
                          ? 'WAV 48 кГц 16-bit'
                          : 'M4A AAC ${cfg.audioBitrateKbps} кбит/с',
                    )
                  : isEcoPaused
                      ? _EcoRecordingStage(telemetry: tel, config: cfg)
                      : !controller.previewEnabled
                          ? _PreviewOffStage(
                              onEnable: controller.togglePreviewEnabled,
                            )
                          : hasTexture
                              ? Center(
                                  child: AspectRatio(
                                    aspectRatio:
                                        tel.previewWidth / tel.previewHeight,
                                    child: Texture(
                                      textureId: controller.previewTextureId,
                                      filterQuality: controller.config.previewQuality ==
                                              PreviewQuality.exact
                                          ? FilterQuality.high
                                          : FilterQuality.medium,
                                    ),
                                  ),
                                )
                              : _ConnectingStage(mode: cfg.mode),
            ),
          ),
        );
      },
    );
  }
}

class _EcoRecordingStage extends StatelessWidget {
  const _EcoRecordingStage({
    required this.telemetry,
    required this.config,
  });

  final TelemetrySnapshot telemetry;
  final RecordingConfig config;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final resText = telemetry.videoWidth > 0
        ? '${telemetry.videoWidth}×${telemetry.videoHeight}'
        : '—';
    final fpsText = telemetry.currentFps > 0
        ? '${telemetry.currentFps.toStringAsFixed(0)} FPS'
        : '${config.fps} FPS';

    return Center(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            formatDurationMs(telemetry.elapsedMs),
            style: Md3eTypography.emphasizedDisplaySmall(context).copyWith(
              fontSize: 48,
              color: telemetry.isRecording ? cs.error : cs.onSurface,
              fontFeatures: Md3eTypography.tabular,
            ),
          ),
          const SizedBox(height: 10),
          Text(
            '$resText  $fpsText  ${formatBytes(telemetry.fileSizeBytes)}  дропы: ${telemetry.droppedFrames}',
            style: Theme.of(context).textTheme.bodyMedium?.copyWith(
                  color: cs.onSurfaceVariant,
                  fontFeatures: Md3eTypography.tabular,
                ),
          ),
          const SizedBox(height: 6),
          Text(
            'Превью приостановлено на время записи',
            style: Theme.of(context)
                .textTheme
                .bodySmall
                ?.copyWith(color: cs.onSurfaceVariant),
          ),
        ],
      ),
    );
  }
}

class _PreviewOffStage extends StatelessWidget {
  const _PreviewOffStage({required this.onEnable});
  final VoidCallback onEnable;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Center(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            'Превью отключено',
            style: Theme.of(context)
                .textTheme
                .titleSmall
                ?.copyWith(color: cs.onSurfaceVariant),
          ),
          const SizedBox(height: 12),
          FilledButton(
            onPressed: onEnable,
            child: const Text('Включить'),
          ),
        ],
      ),
    );
  }
}

class _ConnectingStage extends StatelessWidget {
  const _ConnectingStage({required this.mode});
  final CaptureMode mode;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Center(
      child: Text(
        mode == CaptureMode.window ? 'Ожидание кадра окна' : 'Ожидание кадра',
        style: Theme.of(context)
            .textTheme
            .bodyMedium
            ?.copyWith(color: cs.onSurfaceVariant),
      ),
    );
  }
}

class _AudioWaveformStage extends StatefulWidget {
  const _AudioWaveformStage({
    required this.systemPeak,
    required this.micPeak,
    required this.isRecording,
    required this.elapsedMs,
    required this.formatLabel,
  });

  final double systemPeak;
  final double micPeak;
  final bool isRecording;
  final int elapsedMs;
  final String formatLabel;

  @override
  State<_AudioWaveformStage> createState() => _AudioWaveformStageState();
}

class _AudioWaveformStageState extends State<_AudioWaveformStage> {
  final List<double> _history = List<double>.filled(48, 0.02, growable: true);

  @override
  void didUpdateWidget(_AudioWaveformStage oldWidget) {
    super.didUpdateWidget(oldWidget);
    final level = math.max(widget.systemPeak, widget.micPeak).clamp(0.02, 1.0);
    _history.removeAt(0);
    _history.add(level);
  }

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(
              formatDurationMs(widget.elapsedMs),
              style: Md3eTypography.emphasizedDisplaySmall(context).copyWith(
                fontSize: 44,
                color: widget.isRecording ? cs.error : cs.onSurface,
                fontFeatures: Md3eTypography.tabular,
              ),
            ),
            const SizedBox(height: 6),
            Text(
              widget.formatLabel,
              style: Theme.of(context)
                  .textTheme
                  .bodySmall
                  ?.copyWith(color: cs.onSurfaceVariant),
            ),
            const SizedBox(height: 28),
            SizedBox(
              height: 76,
              width: 440,
              child: CustomPaint(
                painter: _WaveformCurvePainter(
                  values: _history,
                  primary: widget.isRecording ? cs.error : cs.primary,
                  secondary: cs.onSurfaceVariant,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _WaveformCurvePainter extends CustomPainter {
  const _WaveformCurvePainter({
    required this.values,
    required this.primary,
    required this.secondary,
  });

  final List<double> values;
  final Color primary;
  final Color secondary;

  @override
  void paint(Canvas canvas, Size size) {
    final n = values.length;
    if (n < 2) return;

    final cy = size.height / 2;
    final stepX = size.width / (n - 1);

    final topPath = Path();
    final bottomPath = Path();
    for (int i = 0; i < n; i++) {
      final x = i * stepX;
      final amp = values[i].clamp(0.02, 1.0) * (size.height * 0.44);
      final yTop = cy - amp;
      final yBot = cy + amp;
      if (i == 0) {
        topPath.moveTo(x, yTop);
        bottomPath.moveTo(x, yBot);
      } else {
        final prevX = (i - 1) * stepX;
        final midX = (prevX + x) / 2;
        final prevAmp = values[i - 1].clamp(0.02, 1.0) * (size.height * 0.44);
        topPath.cubicTo(midX, cy - prevAmp, midX, yTop, x, yTop);
        bottomPath.cubicTo(midX, cy + prevAmp, midX, yBot, x, yBot);
      }
    }

    canvas.drawPath(
      topPath,
      Paint()
        ..color = primary
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2.0
        ..strokeCap = StrokeCap.round
        ..isAntiAlias = true,
    );
    canvas.drawPath(
      bottomPath,
      Paint()
        ..color = secondary.withValues(alpha: 0.35)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.5
        ..strokeCap = StrokeCap.round
        ..isAntiAlias = true,
    );
  }

  @override
  bool shouldRepaint(_WaveformCurvePainter old) => true;
}

import 'dart:math' as math;
import 'package:flutter/material.dart';
import '../ffi/recx_controller.dart';
import '../theme/md3e_tokens.dart';

class PreviewStage extends StatefulWidget {
  const PreviewStage({
    super.key,
    required this.controller,
  });

  final RecXController controller;

  @override
  State<PreviewStage> createState() => _PreviewStageState();
}

class _PreviewStageState extends State<PreviewStage> {
  late bool _isRecording;
  late bool _isActive;
  late bool _previewActive;
  late int _previewWidth;
  late int _previewHeight;

  void _onController() {
    if (mounted) setState(() {});
  }

  @override
  void initState() {
    super.initState();
    _syncFromTelemetry(widget.controller.telemetry);
    widget.controller.telemetryNotifier.addListener(_onTelemetry);
    widget.controller.addListener(_onController);
  }

  @override
  void didUpdateWidget(PreviewStage oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller.telemetryNotifier.removeListener(_onTelemetry);
      oldWidget.controller.removeListener(_onController);
      _syncFromTelemetry(widget.controller.telemetry);
      widget.controller.telemetryNotifier.addListener(_onTelemetry);
      widget.controller.addListener(_onController);
    }
  }

  @override
  void dispose() {
    widget.controller.telemetryNotifier.removeListener(_onTelemetry);
    widget.controller.removeListener(_onController);
    super.dispose();
  }

  void _syncFromTelemetry(TelemetrySnapshot tel) {
    _isRecording = tel.isRecording;
    _isActive = tel.isActive;
    _previewActive = tel.previewActive;
    _previewWidth = tel.previewWidth;
    _previewHeight = tel.previewHeight;
  }

  void _onTelemetry() {
    if (!mounted) return;
    final tel = widget.controller.telemetry;
    if (tel.isRecording != _isRecording ||
        tel.isActive != _isActive ||
        tel.previewActive != _previewActive ||
        tel.previewWidth != _previewWidth ||
        tel.previewHeight != _previewHeight) {
      setState(() => _syncFromTelemetry(tel));
    }
  }

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final controller = widget.controller;
    final cfg = controller.config;

    final bool isAudioMode = cfg.mode == CaptureMode.audioOnly;
    final bool isEcoPaused =
        _isActive && cfg.ecoPreviewDuringRecord && !isAudioMode;
    final bool hasTexture = controller.previewTextureId >= 0 &&
        _previewActive &&
        _previewWidth > 0 &&
        _previewHeight > 0 &&
        !isAudioMode &&
        !isEcoPaused &&
        controller.previewEnabled;

    return Container(
      decoration: BoxDecoration(
        color: cs.surface,
        borderRadius: BorderRadius.circular(Md3eRadius.medium),
        border: Border.all(
          color: _isRecording ? cs.error : cs.outlineVariant,
          width: 1,
        ),
      ),
      clipBehavior: Clip.hardEdge,
      child: AnimatedSwitcher(
        duration: const Duration(milliseconds: 200),
        switchInCurve: Curves.easeOutCubic,
        switchOutCurve: Curves.easeInCubic,
        child: KeyedSubtree(
          key: ValueKey((
            cfg.mode,
            isEcoPaused,
            controller.previewEnabled,
            hasTexture,
            controller.previewTextureId,
          )),
          child: isAudioMode
              ? _AudioWaveformStage(
                  controller: controller,
                  formatLabel: cfg.audioOnlyFormat == AudioOnlyFormat.wav
                      ? 'WAV 48 кГц 16-bit'
                      : 'M4A AAC ${cfg.audioBitrateKbps} кбит/с',
                )
              : isEcoPaused
                  ? _EcoRecordingStage(
                      controller: controller,
                      config: cfg,
                    )
                  : !controller.previewEnabled
                      ? _PreviewOffStage(
                          onEnable: controller.togglePreviewEnabled,
                        )
                      : hasTexture
                          ? Center(
                              child: AspectRatio(
                                aspectRatio: _previewWidth / _previewHeight,
                                child: Texture(
                                  textureId: controller.previewTextureId,
                                  filterQuality:
                                      cfg.previewQuality == PreviewQuality.exact
                                          ? FilterQuality.medium
                                          : FilterQuality.low,
                                ),
                              ),
                            )
                          : _ConnectingStage(mode: cfg.mode),
        ),
      ),
    );
  }
}

class _EcoRecordingStage extends StatelessWidget {
  const _EcoRecordingStage({
    required this.controller,
    required this.config,
  });

  final RecXController controller;
  final RecordingConfig config;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return ValueListenableBuilder<TelemetrySnapshot>(
      valueListenable: controller.telemetryNotifier,
      builder: (context, telemetry, _) {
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
      },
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
    required this.controller,
    required this.formatLabel,
  });

  final RecXController controller;
  final String formatLabel;

  @override
  State<_AudioWaveformStage> createState() => _AudioWaveformStageState();
}

class _AudioWaveformStageState extends State<_AudioWaveformStage> {
  static const int _capacity = 48;
  final List<double> _history = List<double>.filled(_capacity, 0.02);
  int _head = 0;
  int _version = 0;
  double _lastLevel = 0.02;
  int _lastElapsedMs = 0;
  bool _lastRecording = false;

  @override
  void initState() {
    super.initState();
    _sample(widget.controller.telemetry, force: true);
    widget.controller.telemetryNotifier.addListener(_onTelemetry);
  }

  @override
  void didUpdateWidget(_AudioWaveformStage oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller.telemetryNotifier.removeListener(_onTelemetry);
      _history.fillRange(0, _history.length, 0.0);
      _head = 0;
      _lastLevel = 0.0;
      _version++;
      _sample(widget.controller.telemetry, force: true);
      widget.controller.telemetryNotifier.addListener(_onTelemetry);
    }
  }

  @override
  void dispose() {
    widget.controller.telemetryNotifier.removeListener(_onTelemetry);
    super.dispose();
  }

  void _onTelemetry() {
    if (!mounted) return;
    if (_sample(widget.controller.telemetry)) {
      setState(() {});
    }
  }

  bool _sample(TelemetrySnapshot tel, {bool force = false}) {
    final level = math.max(tel.systemPeak, tel.micPeak).clamp(0.02, 1.0);
    final changed = force ||
        (level - _lastLevel).abs() > 1e-4 ||
        tel.elapsedMs != _lastElapsedMs ||
        tel.isRecording != _lastRecording;
    if (changed) {
      _lastLevel = level;
      _lastElapsedMs = tel.elapsedMs;
      _lastRecording = tel.isRecording;
      _history[_head] = level;
      _head = (_head + 1) % _capacity;
      _version++;
    }
    return changed;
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
              formatDurationMs(_lastElapsedMs),
              style: Md3eTypography.emphasizedDisplaySmall(context).copyWith(
                fontSize: 44,
                color: _lastRecording ? cs.error : cs.onSurface,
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
            ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 440),
              child: SizedBox(
                height: 76,
                width: double.infinity,
              child: RepaintBoundary(
                child: CustomPaint(
                  painter: _WaveformCurvePainter(
                    values: _history,
                    head: _head,
                    version: _version,
                    primary: _lastRecording ? cs.error : cs.primary,
                    secondary: cs.onSurfaceVariant,
                  ),
                ),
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
    required this.head,
    required this.version,
    required this.primary,
    required this.secondary,
  });

  final List<double> values;
  final int head;
  final int version;
  final Color primary;
  final Color secondary;

  static final Paint _topPaint = Paint()
    ..style = PaintingStyle.stroke
    ..strokeWidth = 2.0
    ..strokeCap = StrokeCap.round
    ..isAntiAlias = true;
  static final Paint _bottomPaint = Paint()
    ..style = PaintingStyle.stroke
    ..strokeWidth = 1.5
    ..strokeCap = StrokeCap.round
    ..isAntiAlias = true;

  static final Path _topPath = Path();
  static final Path _bottomPath = Path();

  @override
  void paint(Canvas canvas, Size size) {
    final n = values.length;
    if (n < 2) return;

    final cy = size.height / 2;
    final stepX = size.width / (n - 1);
    final halfH = size.height * 0.44;

    _topPath.reset();
    _bottomPath.reset();
    double prevAmp = 0;
    for (int i = 0; i < n; i++) {
      final idx = (head + i) % n;
      final x = i * stepX;
      final amp = values[idx].clamp(0.02, 1.0) * halfH;
      final yTop = cy - amp;
      final yBot = cy + amp;
      if (i == 0) {
        _topPath.moveTo(x, yTop);
        _bottomPath.moveTo(x, yBot);
      } else {
        final prevX = (i - 1) * stepX;
        final midX = (prevX + x) / 2;
        _topPath.cubicTo(midX, cy - prevAmp, midX, yTop, x, yTop);
        _bottomPath.cubicTo(midX, cy + prevAmp, midX, yBot, x, yBot);
      }
      prevAmp = amp;
    }

    _topPaint.color = primary;
    _bottomPaint.color = secondary.withValues(alpha: 0.35);
    canvas.drawPath(_topPath, _topPaint);
    canvas.drawPath(_bottomPath, _bottomPaint);
  }

  @override
  bool shouldRepaint(_WaveformCurvePainter old) =>
      old.version != version ||
      old.primary != primary ||
      old.secondary != secondary;
}

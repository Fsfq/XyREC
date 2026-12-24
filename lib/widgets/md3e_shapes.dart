import 'dart:ui' show lerpDouble;
import 'package:flutter/material.dart';
import 'package:flutter/physics.dart';
import '../ffi/recx_controller.dart';
import '../theme/md3e_tokens.dart';
import 'spring_motion.dart';

class Md3eHeroRecordButton extends StatefulWidget {
  const Md3eHeroRecordButton({
    super.key,
    required this.state,
    required this.audioEnergy,
    required this.onPressed,
  });

  final RecorderState state;
  final double audioEnergy;
  final VoidCallback onPressed;

  @override
  State<Md3eHeroRecordButton> createState() => _Md3eHeroRecordButtonState();
}

class _Md3eHeroRecordButtonState extends State<Md3eHeroRecordButton>
    with SingleTickerProviderStateMixin {
  late final AnimationController _anim;
  bool _hovered = false;
  bool _pressed = false;
  bool _initialized = false;

  double _fromScale = 1.0, _toScale = 1.0;
  double _fromWidth = 172.0, _toWidth = 172.0;
  double _fromRadius = 24.0, _toRadius = 24.0;
  Color _fromBg = Colors.transparent, _toBg = Colors.transparent;

  @override
  void initState() {
    super.initState();
    _anim = AnimationController.unbounded(vsync: this, value: 1.0);
  }

  @override
  void dispose() {
    _anim.dispose();
    super.dispose();
  }

  void _syncTargets({
    required double scale,
    required double width,
    required double radius,
    required Color bg,
  }) {
    if (!_initialized) {
      _initialized = true;
      _fromScale = _toScale = scale;
      _fromWidth = _toWidth = width;
      _fromRadius = _toRadius = radius;
      _fromBg = _toBg = bg;
      return;
    }
    if (scale == _toScale &&
        width == _toWidth &&
        radius == _toRadius &&
        bg == _toBg) {
      return;
    }
    final t = _anim.value.clamp(0.0, 1.0);
    _fromScale = lerpDouble(_fromScale, _toScale, t) ?? _toScale;
    _fromWidth = lerpDouble(_fromWidth, _toWidth, t) ?? _toWidth;
    _fromRadius = lerpDouble(_fromRadius, _toRadius, t) ?? _toRadius;
    _fromBg = Color.lerp(_fromBg, _toBg, t) ?? _toBg;
    _toScale = scale;
    _toWidth = width;
    _toRadius = radius;
    _toBg = bg;

    final spring = resolveSpring(context, SpringRole.fastSpatial);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _anim.value = 0.0;
      _anim.animateWith(SpringSimulation(spring, 0.0, 1.0, 0.0));
    });
  }

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final isRecording = widget.state == RecorderState.recording;
    final isPaused = widget.state == RecorderState.paused;
    final isBusy = widget.state == RecorderState.starting ||
        widget.state == RecorderState.stopping;
    final isActive = isRecording || isPaused;

    final double targetRadius = _pressed
        ? Md3eRadius.medium
        : isActive
            ? Md3eRadius.large
            : 24.0;

    final double targetWidth = isActive ? 152.0 : 172.0;
    final double targetScale = _pressed
        ? 0.95
        : _hovered
            ? 1.02
            : 1.0;

    final Color bgColor = isRecording
        ? cs.error
        : isPaused
            ? cs.surfaceContainerHighest
            : cs.primary;
    final Color fgColor = isRecording
        ? cs.onError
        : isPaused
            ? cs.onSurface
            : cs.onPrimary;

    _syncTargets(
      scale: targetScale,
      width: targetWidth,
      radius: targetRadius,
      bg: bgColor,
    );

    final String label = switch (widget.state) {
      RecorderState.recording => 'Стоп',
      RecorderState.paused => 'Завершить',
      RecorderState.starting => 'Старт...',
      RecorderState.stopping => 'Сохранение...',
      _ => 'Начать запись',
    };

    final Widget staticContent = Row(
      mainAxisAlignment: MainAxisAlignment.center,
      mainAxisSize: MainAxisSize.min,
      children: [
        if (isBusy)
          SizedBox(
            width: 15,
            height: 15,
            child: CircularProgressIndicator(
              strokeWidth: 2,
              color: fgColor,
            ),
          )
        else
          Icon(
            isActive
                ? Icons.stop_rounded
                : Icons.fiber_manual_record_rounded,
            size: 17,
            color: fgColor,
          ),
        const SizedBox(width: 6),
        Flexible(
          child: Text(
            label,
            maxLines: 1,
            overflow: TextOverflow.fade,
            softWrap: false,
            style: Md3eTypography.emphasizedLabelLarge(context).copyWith(
              color: fgColor,
              fontSize: 14,
            ),
          ),
        ),
      ],
    );

    final Border? border = isActive
        ? null
        : Border.all(
            color: cs.onSurface.withValues(alpha: 0.14),
            width: 1,
          );

    return Tooltip(
      message: isActive ? 'Остановить запись (F9)' : 'Начать запись (F9)',
      child: MouseRegion(
        cursor: isBusy ? SystemMouseCursors.wait : SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() {
          _hovered = false;
          _pressed = false;
        }),
        child: GestureDetector(
          onTapDown: isBusy ? null : (_) => setState(() => _pressed = true),
          onTapUp: isBusy
              ? null
              : (_) {
                  setState(() => _pressed = false);
                  widget.onPressed();
                },
          onTapCancel: () => setState(() => _pressed = false),
          child: AnimatedBuilder(
            animation: _anim,
            child: staticContent,
            builder: (ctx, content) {
              final rawT = _anim.value;
              final clampedT = rawT.clamp(0.0, 1.0);
              final scale = lerpDouble(_fromScale, _toScale, rawT) ?? _toScale;
              final width = lerpDouble(_fromWidth, _toWidth, rawT) ?? _toWidth;
              final radius =
                  lerpDouble(_fromRadius, _toRadius, rawT) ?? _toRadius;
              final animatedBg =
                  Color.lerp(_fromBg, _toBg, clampedT) ?? _toBg;

              return Transform.scale(
                scale: scale,
                child: Container(
                  height: 46,
                  width: width.clamp(136.0, 190.0),
                  decoration: BoxDecoration(
                    color: animatedBg,
                    borderRadius:
                        BorderRadius.circular(radius.clamp(8.0, 36.0)),
                    border: border,
                  ),
                  padding: const EdgeInsets.only(left: 12, right: 17),
                  child: content,
                ),
              );
            },
          ),
        ),
      ),
    );
  }
}

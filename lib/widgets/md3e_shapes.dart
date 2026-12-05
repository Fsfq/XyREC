import 'package:flutter/material.dart';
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

class _Md3eHeroRecordButtonState extends State<Md3eHeroRecordButton> {
  bool _hovered = false;
  bool _pressed = false;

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

    final String label = switch (widget.state) {
      RecorderState.recording => 'Стоп',
      RecorderState.paused => 'Завершить',
      RecorderState.starting => 'Старт...',
      RecorderState.stopping => 'Сохранение...',
      _ => 'Начать запись',
    };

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
          child: SpringValue(
            target: targetScale,
            role: SpringRole.fastSpatial,
            builder: (ctx, scale, _) {
              return Transform.scale(
                scale: scale,
                child: SpringValue(
                  target: targetWidth,
                  role: SpringRole.defaultSpatial,
                  builder: (ctx, width, _) {
                    return SpringValue(
                      target: targetRadius,
                      role: SpringRole.fastSpatial,
                      builder: (ctx, radius, _) {
                        return SpringColor(
                          color: bgColor,
                          role: SpringRole.fastEffects,
                          builder: (ctx, animatedBg, _) {
                            final clampedR = radius.clamp(8.0, 36.0);
                            return Container(
                              height: 46,
                              width: width.clamp(136.0, 190.0),
                              decoration: BoxDecoration(
                                color: animatedBg,
                                borderRadius: BorderRadius.circular(clampedR),
                                border: isActive
                                    ? null
                                    : Border.all(
                                        color: cs.onSurface
                                            .withValues(alpha: 0.14),
                                        width: 1,
                                      ),
                              ),
                              padding:
                                  const EdgeInsets.only(left: 12, right: 17),
                              child: Row(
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
                                      style: Md3eTypography
                                              .emphasizedLabelLarge(context)
                                          .copyWith(
                                        color: fgColor,
                                        fontSize: 14,
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                            );
                          },
                        );
                      },
                    );
                  },
                ),
              );
            },
          ),
        ),
      ),
    );
  }
}

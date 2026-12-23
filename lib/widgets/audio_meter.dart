import 'package:flutter/material.dart';
import '../theme/md3e_tokens.dart';
import 'md3e_slider.dart';
import 'spring_motion.dart';

class AudioMixerChannel extends StatelessWidget {
  const AudioMixerChannel({
    super.key,
    required this.title,
    required this.subtitle,
    required this.icon,
    required this.mutedIcon,
    required this.enabled,
    required this.volume,
    required this.peak,
    required this.onToggleEnabled,
    required this.onVolumeChanged,
    this.canToggle = true,
  });

  final String title;
  final String subtitle;
  final IconData icon;
  final IconData mutedIcon;
  final bool enabled;
  final double volume;
  final double peak;
  final VoidCallback onToggleEnabled;
  final ValueChanged<double> onVolumeChanged;
  final bool canToggle;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final activePeak = enabled ? peak.clamp(0.0, 1.0) : 0.0;
    final pct = (volume * 100).round();

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            ExpressivePressable(
              enabled: canToggle,
              onTap: onToggleEnabled,
              tooltip: enabled ? 'Выключить' : 'Включить',
              pressedScale: 0.92,
              hoverScale: 1.02,
              builder: (ctx, hovered, pressed) {
                final bg = enabled
                    ? cs.primary
                    : cs.surfaceContainerHigh;
                final fg = enabled ? cs.onPrimary : cs.onSurfaceVariant;
                return SpringColor(
                  color: bg,
                  role: SpringRole.fastEffects,
                  builder: (ctx, animBg, _) {
                    return Container(
                      width: 32,
                      height: 32,
                      decoration: BoxDecoration(
                        color: animBg,
                        borderRadius: BorderRadius.circular(Md3eRadius.small),
                      ),
                      child: Icon(
                        enabled ? icon : mutedIcon,
                        size: 16,
                        color: fg,
                      ),
                    );
                  },
                );
              },
            ),
            const SizedBox(width: 10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: Theme.of(context).textTheme.titleSmall?.copyWith(
                          color: cs.onSurface,
                          fontWeight: FontWeight.w600,
                        ),
                  ),
                  Text(
                    subtitle,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: Theme.of(context).textTheme.bodySmall?.copyWith(
                          color: cs.onSurfaceVariant,
                          fontSize: 11,
                        ),
                  ),
                ],
              ),
            ),
            Text(
              '$pct%',
              style: Theme.of(context).textTheme.labelMedium?.copyWith(
                    color: enabled ? cs.onSurface : cs.onSurfaceVariant,
                    fontFeatures: Md3eTypography.tabular,
                  ),
            ),
          ],
        ),
        const SizedBox(height: 8),
        RepaintBoundary(
          child: SpringValue(
            target: activePeak,
            role: SpringRole.fastSpatial,
            builder: (ctx, level, _) {
              return ClipRRect(
                borderRadius: BorderRadius.circular(2),
                child: SizedBox(
                  height: 4,
                  width: double.infinity,
                  child: CustomPaint(
                    painter: _LevelMeterPainter(
                      level: level.clamp(0.0, 1.0),
                      trackColor: cs.surfaceContainerHighest,
                      fillColor: level > 0.90 ? cs.error : cs.primary,
                    ),
                  ),
                ),
              );
            },
          ),
        ),
        const SizedBox(height: 2),
        Md3eSlider(
          value: volume.clamp(0.0, 2.0),
          min: 0.0,
          max: 2.0,
          trackHeight: 6.0,
          handleHeight: 22.0,
          onChanged: enabled ? onVolumeChanged : null,
        ),
      ],
    );
  }
}

class _LevelMeterPainter extends CustomPainter {
  const _LevelMeterPainter({
    required this.level,
    required this.trackColor,
    required this.fillColor,
  });

  final double level;
  final Color trackColor;
  final Color fillColor;

  static final Paint _trackPaint = Paint();
  static final Paint _fillPaint = Paint();

  @override
  void paint(Canvas canvas, Size size) {
    _trackPaint.color = trackColor;
    canvas.drawRect(Offset.zero & size, _trackPaint);
    if (level <= 0.004) return;
    _fillPaint.color = fillColor;
    canvas.drawRect(
      Rect.fromLTWH(0, 0, size.width * level, size.height),
      _fillPaint,
    );
  }

  @override
  bool shouldRepaint(_LevelMeterPainter old) =>
      (old.level - level).abs() > 0.004 ||
      old.fillColor != fillColor ||
      old.trackColor != trackColor;
}

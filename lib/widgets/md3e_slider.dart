import 'package:flutter/material.dart';
import 'spring_motion.dart';

class Md3eSlider extends StatefulWidget {
  const Md3eSlider({
    super.key,
    required this.value,
    required this.min,
    required this.max,
    required this.onChanged,
    this.divisions,
    this.trackHeight = 8.0,
    this.handleHeight = 26.0,
  });

  final double value;
  final double min;
  final double max;
  final ValueChanged<double>? onChanged;
  final int? divisions;
  final double trackHeight;
  final double handleHeight;

  @override
  State<Md3eSlider> createState() => _Md3eSliderState();
}

class _Md3eSliderState extends State<Md3eSlider> {
  bool _dragging = false;
  bool _tapped = false;
  bool _hovered = false;

  void _handleUpdate(double localX, double width) {
    final cb = widget.onChanged;
    if (cb == null || width <= 0) return;
    const pad = 6.0;
    final usable = (width - pad * 2).clamp(1.0, double.infinity);
    double t = ((localX - pad) / usable).clamp(0.0, 1.0);
    if (widget.divisions != null && widget.divisions! > 0) {
      t = (t * widget.divisions!).round() / widget.divisions!;
    }
    final next = widget.min + t * (widget.max - widget.min);
    cb(next.clamp(widget.min, widget.max));
  }

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final enabled = widget.onChanged != null;
    final range = (widget.max - widget.min).abs();
    final ratio =
        range > 1e-6 ? ((widget.value - widget.min) / range).clamp(0.0, 1.0) : 0.0;

    final targetHandleWidth = (_dragging || _tapped) ? 2.5 : (_hovered ? 4.5 : 4.0);
    final activeColor = enabled ? cs.primary : cs.onSurfaceVariant.withValues(alpha: 0.35);
    final inactiveColor = cs.surfaceContainerHighest;

    return Opacity(
      opacity: enabled ? 1.0 : 0.45,
      child: MouseRegion(
        cursor: enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: LayoutBuilder(
          builder: (ctx, constraints) {
            final width = constraints.maxWidth;
            return GestureDetector(
              behavior: HitTestBehavior.opaque,
              onHorizontalDragStart: enabled
                  ? (d) {
                      setState(() => _dragging = true);
                      _handleUpdate(d.localPosition.dx, width);
                    }
                  : null,
              onHorizontalDragUpdate: enabled
                  ? (d) => _handleUpdate(d.localPosition.dx, width)
                  : null,
              onHorizontalDragEnd:
                  enabled ? (_) => setState(() => _dragging = false) : null,
              onHorizontalDragCancel:
                  enabled ? () => setState(() => _dragging = false) : null,
              onTapDown: enabled
                  ? (d) {
                      setState(() => _tapped = true);
                      _handleUpdate(d.localPosition.dx, width);
                    }
                  : null,
              onTapUp: enabled ? (_) => setState(() => _tapped = false) : null,
              onTapCancel: enabled ? () => setState(() => _tapped = false) : null,
              child: SizedBox(
                height: widget.handleHeight + 8,
                width: double.infinity,
                child: SpringValue(
                  target: targetHandleWidth,
                  role: SpringRole.fastSpatial,
                  builder: (ctx, handleW, _) {
                    return CustomPaint(
                      painter: _Md3eSliderPainter(
                        ratio: ratio,
                        trackHeight: widget.trackHeight,
                        handleHeight: widget.handleHeight,
                        handleWidth: handleW.clamp(2.0, 6.0),
                        activeColor: activeColor,
                        inactiveColor: inactiveColor,
                      ),
                    );
                  },
                ),
              ),
            );
          },
        ),
      ),
    );
  }
}

class _Md3eSliderPainter extends CustomPainter {
  const _Md3eSliderPainter({
    required this.ratio,
    required this.trackHeight,
    required this.handleHeight,
    required this.handleWidth,
    required this.activeColor,
    required this.inactiveColor,
  });

  final double ratio;
  final double trackHeight;
  final double handleHeight;
  final double handleWidth;
  final Color activeColor;
  final Color inactiveColor;

  static final Paint _activePaint = Paint();
  static final Paint _inactivePaint = Paint();

  @override
  void paint(Canvas canvas, Size size) {
    const pad = 6.0;
    const gap = 4.0;
    final cy = size.height / 2;
    final usable = (size.width - pad * 2).clamp(1.0, double.infinity);
    final handleX = pad + usable * ratio;
    final halfHandle = handleWidth / 2;
    final trackTop = cy - trackHeight / 2;
    final trackRadius = Radius.circular(trackHeight / 2);
    const innerRadius = Radius.circular(2.0);

    _activePaint.color = activeColor;
    _inactivePaint.color = inactiveColor;

    final activeEnd = handleX - halfHandle - gap;
    if (activeEnd > pad) {
      canvas.drawRRect(
        RRect.fromRectAndCorners(
          Rect.fromLTWH(pad, trackTop, activeEnd - pad, trackHeight),
          topLeft: trackRadius,
          bottomLeft: trackRadius,
          topRight: innerRadius,
          bottomRight: innerRadius,
        ),
        _activePaint,
      );
    }

    final inactiveStart = handleX + halfHandle + gap;
    final rightEdge = size.width - pad;
    if (rightEdge > inactiveStart) {
      canvas.drawRRect(
        RRect.fromRectAndCorners(
          Rect.fromLTWH(inactiveStart, trackTop, rightEdge - inactiveStart, trackHeight),
          topLeft: innerRadius,
          bottomLeft: innerRadius,
          topRight: trackRadius,
          bottomRight: trackRadius,
        ),
        _inactivePaint,
      );
    }

    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromCenter(
          center: Offset(handleX, cy),
          width: handleWidth,
          height: handleHeight,
        ),
        Radius.circular(handleWidth / 2),
      ),
      _activePaint,
    );
  }

  @override
  bool shouldRepaint(_Md3eSliderPainter old) =>
      (old.ratio - ratio).abs() > 0.0005 ||
      (old.handleWidth - handleWidth).abs() > 0.02 ||
      old.trackHeight != trackHeight ||
      old.handleHeight != handleHeight ||
      old.activeColor != activeColor ||
      old.inactiveColor != inactiveColor;
}
